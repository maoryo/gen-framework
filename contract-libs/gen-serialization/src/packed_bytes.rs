//! Packed byte encoder/decoder for Gen Zero Elision Encoding (`GenZee`).
//!
//!
//! `GenZee` raw run codec format:
//! - `0x00 [additional_zero_word_count]` encodes a zero run
//! - `0xFF [additional_raw_word_count] [raw logical words...]` encodes a raw run
//! - run lengths are expressed in 8-byte logical words, not in exact byte counts
//! - the final logical word in the payload may therefore be partial on the
//!   wire-format boundary: the run header still counts it as one logical word,
//!   but only the prefix that fits in the original payload length is logically
//!   part of the decoded output
//!
//! `GenZee` length-prefixed wire format:
//! - `[original_len_in_bytes: u32 LE][packed_payload_bytes]`
//! - `original_len_in_bytes` tells the decoder the exact logical payload size,
//!   so it can detect when the final logical word is partial and clamp that
//!   word to the remaining output bytes
//!
//! `GenZee` encoder strategy:
//! - partition the input into 8-byte logical words plus an optional tail word (remainder)
//! - treat 4 logical words / 32 bytes as the encoder's scanning unit
//! - there are two encoder modes:
//!   - zero-run mode emits `ZERO_RUN_TAG` for contiguous all-zero groups
//!   - raw-run mode emits `RAW_RUN_TAG` for everything else
//! - zero-run mode has a single entry condition: the next group must be zero
//! - that same condition is used both:
//!   - at the start of a loop iteration, for the current group boundary
//!   - after each raw-mode jump, for the next probed group
//! - once the encoder enters zero-run mode, it extends the run one group at a
//!   time for as long as each following group is also entirely zero
//! - when the encoder is in raw-run mode, it emits the current group as raw and
//!   then grows the run in coarse jumps of `RAW_RUN_SCAN_STRIDE_IN_GROUPS`
//!   groups
//! - after each raw-mode jump, it probes the next group; if that group is zero,
//!   the raw run ends immediately before it
//! - when such a probe hits, the encoder switches back to zero-run mode using
//!   that already-proven zero group as the start of the next zero run, then
//!   extends that zero run contiguously beyond it
//! - if the probe never hits, keep growing the raw run until the input or the
//!   maximum encodable run length is reached
//!
//! This intentionally favors throughput and clear control flow over finding every
//! possible zero run in sparse mixed inputs.

#[cfg(not(feature = "std"))]
extern crate alloc;

#[cfg(not(feature = "std"))]
use alloc::vec::Vec;
use borsh::io::{Error, ErrorKind, Read, Write};
use core::fmt;
use zerocopy::byteorder::{LittleEndian, U32};
use zerocopy::{FromBytes as _, IntoBytes as _};
use zerocopy_derive::{FromBytes, Immutable, IntoBytes, KnownLayout, Unaligned};

// Logical run unit used by the wire format for both raw and zero runs.
const PACKED_WORD_SIZE_IN_BYTES: usize = 8;
// Wire tag that marks a zero-filled run.
const ZERO_RUN_TAG: u8 = 0x00;
// Wire tag that marks a raw byte run.
const RAW_RUN_TAG: u8 = 0xFF;
// Second header byte stores "run length minus one", so this is its max value.
const MAX_ADDITIONAL_RUN_WORD_COUNT: usize = u8::MAX as usize;
// Largest logical-word run that fits in one 2-byte run header.
const MAX_RUN_WORD_COUNT: usize = MAX_ADDITIONAL_RUN_WORD_COUNT + 1;
// Largest group-count run that fits in one 2-byte run header.
const MAX_RUN_GROUP_COUNT: usize = MAX_RUN_WORD_COUNT / WORD_GROUP_SIZE_IN_WORDS;
// Encoder scan unit size, in logical words, for zero detection and raw-mode jumps.
const WORD_GROUP_SIZE_IN_WORDS: usize = 4;
// Encoder scan unit size, in bytes, for zero detection and raw-mode jumps.
const WORD_GROUP_SIZE_IN_BYTES: usize = PACKED_WORD_SIZE_IN_BYTES * WORD_GROUP_SIZE_IN_WORDS;
// Number of groups raw mode skips forward before checking for a future zero window.
const RAW_RUN_SCAN_STRIDE_IN_GROUPS: usize = 8;
// Raw mode needs room for one coarse jump plus one probe group.
const MIN_REMAINING_GROUP_COUNT_FOR_NEXT_PROBE: usize = RAW_RUN_SCAN_STRIDE_IN_GROUPS + 1;
// Canonical all-zero word used for tail padding checks.
const ZERO_WORD: [u8; PACKED_WORD_SIZE_IN_BYTES] = [0u8; PACKED_WORD_SIZE_IN_BYTES];
// Canonical all-zero group used for zero-run extension checks.
const ZERO_WORD_GROUP: [u8; WORD_GROUP_SIZE_IN_BYTES] = [0u8; WORD_GROUP_SIZE_IN_BYTES];
// Size of the `PackedVmBytes` length prefix that stores the original payload length.
const PACKED_BYTES_LENGTH_HEADER_SIZE_IN_BYTES: usize = size_of::<PackedBytesWireHeader>();
// Size of the 2-byte run header `[tag, additional_run_word_count]`.
const PACKED_RUN_HEADER_SIZE_IN_BYTES: usize = 2;
// Policy cap on the *logical* (unpacked) length a single packed payload may
// declare on the wire. The decoder allocates `vec![0; original_len_in_bytes]`
// up front in `read_packed_words_to_vec`, so without a cap a malicious `u32`
// length header (up to ~4 GiB) could force a huge allocation before any
// higher-level validation runs — a decompression-bomb. 4 MiB is far above any
// legitimate payload: the binding consumer is `PackedVmBytes`, used for the GVM
// `DataSnapshot.data` writable region (`.data`/`.bss` plus a fixed 64 KiB stack
// + 64 KiB heap, no dynamic heap growth), which is well under 1 MiB in practice
// (~128 KiB observed) — while keeping the worst-case allocation small.
const MAX_ALLOCATABLE_OUTPUT_LEN_IN_BYTES: usize = 4 * 1024 * 1024; // 4 MiB

pub type PackedBytesResult<T> = Result<T, PackedBytesError>;

/// Errors raised while encoding or decoding packed byte payloads.
#[derive(Debug)]
pub enum PackedBytesError {
    Io(Error),
    BytesLengthExceedsBorshVecLimit,
    BytesLengthDoesNotFitInUsize,
    WireHeaderDecode,
    TailWordContainsNonZeroPadding,
    RawRunWordIndexOverflow,
    OutputStartOffsetExceededOutputLength,
    RunOutputLengthOverflow,
    RunHeaderRequiresAtLeastOneWord,
    RunWordCountExceedsWireHeaderRange,
    GroupCountToWordCountOverflow,
    GroupCursorIndexExceededGroupCount,
    GroupCursorIndexOverflow,
    GroupCursorAdvancedPastLastGroup,
    RawRunProbeGroupIndexExceededGroupCount,
    ZeroRunStartGroupExceededGroupCount,
    ZeroRunNextGroupIndexOverflow,
    ZeroRunGroupCountOverflow,
    RawRunStartGroupExceededGroupCount,
    RawRunGroupCountUnderflow,
    RawRunGroupCountOverflow,
    RawRunProbeGroupIndexOverflow,
    RawRunStartWordExceededFullWordCount,
    RawRunExceedsAvailableInput,
    ZeroRunWordCountOverflow,
    RawRunWordCountUnderflow,
    WrittenRawWordCountOverflow,
    TrailingRawRunWordCountUnderflow,
    TrailingRawRunExceededPartialTrailingGroup,
    WireLengthDoesNotMatchDestinationSliceLength,
    RunWordIndexExceededOutputLength,
    RunExceedsOutputLength,
    RunTagInvalid,
    DecodeWordIndexOverflow,
    OutputWordEndOffsetOverflow,
    InputWordCountOverflow,
    OutputWordStartsPastOutputLength,
    LastPartialOutputWordLengthWasNotPartial,
    PayloadLengthOverflow,
    WordStartOffsetOverflow,
    OutputLengthExceedsMaxPayload,
    InvalidData,
}

impl PackedBytesError {
    const fn as_message(&self) -> &'static str {
        match self {
            Self::Io(_) => "Packed bytes I/O error",
            Self::BytesLengthExceedsBorshVecLimit => {
                "Packed bytes length exceeds borsh Vec<u8> limit"
            }
            Self::BytesLengthDoesNotFitInUsize => "Packed bytes length does not fit into usize",
            Self::WireHeaderDecode => "Failed to decode packed bytes wire header",
            Self::TailWordContainsNonZeroPadding => {
                "Packed tail wire word contains non-zero padding beyond the logical payload length"
            }
            Self::RawRunWordIndexOverflow => "Packed raw run word index overflowed",
            Self::OutputStartOffsetExceededOutputLength => {
                "Packed output start offset exceeded output length"
            }
            Self::RunOutputLengthOverflow => "Packed run output length overflowed",
            Self::RunHeaderRequiresAtLeastOneWord => "Packed run header requires at least one word",
            Self::RunWordCountExceedsWireHeaderRange => {
                "Packed run word count exceeds wire header range"
            }
            Self::GroupCountToWordCountOverflow => "Packed group count to word count overflowed",
            Self::GroupCursorIndexExceededGroupCount => {
                "Packed group cursor index exceeded group count"
            }
            Self::GroupCursorIndexOverflow => "Packed group cursor index overflowed",
            Self::GroupCursorAdvancedPastLastGroup => {
                "Packed group cursor advanced past the last group"
            }
            Self::RawRunProbeGroupIndexExceededGroupCount => {
                "Packed raw run probe group index exceeded group count"
            }
            Self::ZeroRunStartGroupExceededGroupCount => {
                "Packed zero run start group exceeded group count"
            }
            Self::ZeroRunNextGroupIndexOverflow => "Packed zero run next group index overflowed",
            Self::ZeroRunGroupCountOverflow => "Packed zero run group count overflowed",
            Self::RawRunStartGroupExceededGroupCount => {
                "Packed raw run start group exceeded group count"
            }
            Self::RawRunGroupCountUnderflow => "Packed raw run group count underflowed",
            Self::RawRunGroupCountOverflow => "Packed raw run group count overflowed",
            Self::RawRunProbeGroupIndexOverflow => "Packed raw run probe group index overflowed",
            Self::RawRunStartWordExceededFullWordCount => {
                "Packed raw run start word exceeded full word count"
            }
            Self::RawRunExceedsAvailableInput => "Packed raw run exceeds the available input",
            Self::ZeroRunWordCountOverflow => "Packed zero run word count overflowed",
            Self::RawRunWordCountUnderflow => "Packed raw run word count underflowed",
            Self::WrittenRawWordCountOverflow => "Packed written raw word count overflowed",
            Self::TrailingRawRunWordCountUnderflow => {
                "Packed trailing raw run word count underflowed"
            }
            Self::TrailingRawRunExceededPartialTrailingGroup => {
                "Packed trailing raw run exceeded the partial trailing group"
            }
            Self::WireLengthDoesNotMatchDestinationSliceLength => {
                "Packed bytes wire length does not match destination slice length"
            }
            Self::RunWordIndexExceededOutputLength => {
                "Packed run word index exceeded output length"
            }
            Self::RunExceedsOutputLength => "Packed run exceeds output length",
            Self::RunTagInvalid => "Packed run tag is invalid",
            Self::DecodeWordIndexOverflow => "Packed decode word index overflowed",
            Self::OutputWordEndOffsetOverflow => "Packed output word end offset overflowed",
            Self::InputWordCountOverflow => "Packed input word count overflowed",
            Self::OutputWordStartsPastOutputLength => {
                "Packed output word starts past the output length"
            }
            Self::LastPartialOutputWordLengthWasNotPartial => {
                "Packed last partial output word length was not partial"
            }
            Self::PayloadLengthOverflow => "Packed payload length overflowed",
            Self::WordStartOffsetOverflow => "Packed word start offset overflowed",
            Self::OutputLengthExceedsMaxPayload => {
                "Packed output length exceeds the maximum allowed payload size"
            }
            Self::InvalidData => "Packed bytes data is invalid",
        }
    }
}

impl fmt::Display for PackedBytesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => error.fmt(f),
            _ => f.write_str(self.as_message()),
        }
    }
}

impl From<Error> for PackedBytesError {
    fn from(error: Error) -> Self {
        Self::Io(error)
    }
}

impl From<PackedBytesError> for Error {
    fn from(error: PackedBytesError) -> Self {
        match error {
            PackedBytesError::Io(io_error) => io_error,
            other => Error::new(ErrorKind::InvalidData, other.as_message()),
        }
    }
}

#[derive(Clone, Copy, Debug, FromBytes, IntoBytes, KnownLayout, Immutable, Unaligned)]
#[repr(C, packed)]
struct PackedBytesWireHeader {
    original_len_in_bytes: U32<LittleEndian>,
}

impl PackedBytesWireHeader {
    fn new(original_len_in_bytes: usize) -> PackedBytesResult<Self> {
        let original_len_as_u32 = u32::try_from(original_len_in_bytes)
            .map_err(|_overflow| PackedBytesError::BytesLengthExceedsBorshVecLimit)?;
        Ok(Self {
            original_len_in_bytes: U32::new(original_len_as_u32),
        })
    }

    fn original_len_in_bytes(&self) -> usize {
        self.original_len_in_bytes.get() as usize
    }

    fn read_from_reader<R: Read>(reader: &mut R) -> PackedBytesResult<Self> {
        let mut wire_header_bytes = [0u8; PACKED_BYTES_LENGTH_HEADER_SIZE_IN_BYTES];
        reader.read_exact(&mut wire_header_bytes)?;
        let wire_header = PackedBytesWireHeader::ref_from_bytes(&wire_header_bytes)
            .map_err(|_| PackedBytesError::WireHeaderDecode)?;
        Ok(*wire_header)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(transparent)]
struct PackedWord([u8; PACKED_WORD_SIZE_IN_BYTES]);

impl PackedWord {
    const ZERO: Self = Self(ZERO_WORD);

    #[inline(always)]
    fn from_tail_bytes(tail: &[u8]) -> Self {
        let mut logical_word = Self::ZERO;
        logical_word.0[..tail.len()].copy_from_slice(tail);
        logical_word
    }

    #[inline(always)]
    fn read_from_reader<R: Read>(reader: &mut R) -> PackedBytesResult<Self> {
        let mut wire_word = Self::ZERO;
        reader.read_exact(&mut wire_word.0)?;
        Ok(wire_word)
    }

    #[inline(always)]
    fn as_bytes(&self) -> &[u8; PACKED_WORD_SIZE_IN_BYTES] {
        &self.0
    }

    #[inline(always)]
    fn payload_bytes(
        &self,
        output_len_in_bytes: usize,
        start_offset_in_bytes: usize,
    ) -> PackedBytesResult<&[u8]> {
        // Use the remaining logical output space to determine how many bytes of
        // the final wire word belong to the decoded payload.
        let tail_payload_len_in_bytes =
            tail_payload_len_in_bytes(output_len_in_bytes, start_offset_in_bytes)?;
        // The remaining bytes must still be zero padding from serialization.
        if self.0[tail_payload_len_in_bytes..] != Self::ZERO.0[tail_payload_len_in_bytes..] {
            return Err(PackedBytesError::TailWordContainsNonZeroPadding);
        }

        Ok(&self.0[..tail_payload_len_in_bytes])
    }

    #[inline(always)]
    fn byte_range(
        start_word_index: usize,
        word_count: WordCount,
    ) -> PackedBytesResult<core::ops::Range<usize>> {
        let start_offset_in_bytes = word_start_offset_in_bytes(start_word_index)?;
        let end_word_index = start_word_index
            .checked_add(word_count.as_usize())
            .ok_or(PackedBytesError::RawRunWordIndexOverflow)?;
        let end_offset_in_bytes = word_start_offset_in_bytes(end_word_index)?;
        Ok(start_offset_in_bytes..end_offset_in_bytes)
    }

    #[inline(always)]
    fn output_layout(
        total_output_len_in_bytes: usize,
        start_offset_in_bytes: usize,
        run_word_count: RunWordCount,
    ) -> PackedBytesResult<RunOutputLayout> {
        let available_output_len_in_bytes = total_output_len_in_bytes
            .checked_sub(start_offset_in_bytes)
            .ok_or(PackedBytesError::OutputStartOffsetExceededOutputLength)?;
        let requested_output_len_in_bytes =
            run_word_count.to_byte_len(PackedBytesError::RunOutputLengthOverflow)?;
        let run_output_len_in_bytes =
            available_output_len_in_bytes.min(requested_output_len_in_bytes);

        // Count only the whole-word portion of this run's decoded output so the
        // caller can bulk-handle full words and leave any final partial tail word
        // for the dedicated tail path.
        let full_output_word_count =
            WordCount::new(run_output_len_in_bytes / PACKED_WORD_SIZE_IN_BYTES);

        Ok(RunOutputLayout {
            output_len_in_bytes: run_output_len_in_bytes,
            full_output_word_count,
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
#[repr(transparent)]
struct WordCount(usize);

impl WordCount {
    const ZERO: Self = Self(0);

    #[inline(always)]
    const fn new(value: usize) -> Self {
        Self(value)
    }

    #[inline(always)]
    fn as_usize(self) -> usize {
        self.0
    }

    #[inline(always)]
    fn from_len_in_bytes_rounded_up(len_in_bytes: usize) -> PackedBytesResult<Self> {
        // Round up from bytes to 8-byte words so any non-empty trailing partial
        // word still counts as one final tail word.
        let rounded_up_len_in_bytes = len_in_bytes
            .checked_add(PACKED_WORD_SIZE_IN_BYTES - 1)
            .ok_or(PackedBytesError::PayloadLengthOverflow)?;
        Ok(Self::new(
            rounded_up_len_in_bytes / PACKED_WORD_SIZE_IN_BYTES,
        ))
    }

    #[inline(always)]
    fn checked_add(self, rhs: Self, overflow_error: PackedBytesError) -> PackedBytesResult<Self> {
        self.0.checked_add(rhs.0).map(Self).ok_or(overflow_error)
    }

    #[inline(always)]
    fn checked_sub(self, rhs: Self, underflow_error: PackedBytesError) -> PackedBytesResult<Self> {
        self.0.checked_sub(rhs.0).map(Self).ok_or(underflow_error)
    }

    #[inline(always)]
    fn to_byte_len(self, overflow_error: PackedBytesError) -> PackedBytesResult<usize> {
        self.0
            .checked_mul(PACKED_WORD_SIZE_IN_BYTES)
            .ok_or(overflow_error)
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
#[repr(transparent)]
struct RunWordCount(u8);

impl RunWordCount {
    #[inline(always)]
    fn new(word_count: WordCount) -> PackedBytesResult<Self> {
        let additional_word_count = word_count
            .as_usize()
            .checked_sub(1)
            .ok_or(PackedBytesError::RunHeaderRequiresAtLeastOneWord)?;
        let encoded_additional_word_count = u8::try_from(additional_word_count)
            .map_err(|_| PackedBytesError::RunWordCountExceedsWireHeaderRange)?;
        Ok(Self(encoded_additional_word_count))
    }

    #[inline(always)]
    const fn from_encoded_additional_word_count(encoded_additional_word_count: u8) -> Self {
        Self(encoded_additional_word_count)
    }

    #[inline(always)]
    const fn encoded_additional_word_count(self) -> u8 {
        self.0
    }

    #[inline(always)]
    fn to_word_count(self) -> WordCount {
        WordCount::new(usize::from(self.0) + 1)
    }

    #[inline(always)]
    fn to_byte_len(self, overflow_error: PackedBytesError) -> PackedBytesResult<usize> {
        self.to_word_count().to_byte_len(overflow_error)
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
#[repr(transparent)]
struct GroupCount(usize);

impl GroupCount {
    const ZERO: Self = Self(0);

    #[inline(always)]
    const fn new(value: usize) -> Self {
        Self(value)
    }

    #[inline(always)]
    fn as_usize(self) -> usize {
        self.0
    }

    #[inline(always)]
    fn to_word_count(self) -> PackedBytesResult<WordCount> {
        self.0
            .checked_mul(PackedWordGroup::WORD_COUNT)
            .map(WordCount::new)
            .ok_or(PackedBytesError::GroupCountToWordCountOverflow)
    }

    #[inline(always)]
    fn to_run_word_count(self) -> PackedBytesResult<RunWordCount> {
        RunWordCount::new(self.to_word_count()?)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(transparent)]
struct PackedWordGroup([u8; WORD_GROUP_SIZE_IN_BYTES]);

impl PackedWordGroup {
    const ZERO: Self = Self(ZERO_WORD_GROUP);
    const WORD_COUNT: usize = WORD_GROUP_SIZE_IN_WORDS;

    #[inline(always)]
    fn as_bytes(&self) -> &[u8; WORD_GROUP_SIZE_IN_BYTES] {
        &self.0
    }

    #[inline(always)]
    fn is_zero_bytes(bytes: &[u8; WORD_GROUP_SIZE_IN_BYTES]) -> bool {
        bytes == Self::ZERO.as_bytes()
    }
}

#[derive(Clone, Copy)]
struct PackedWordGroupView<'a>(&'a [u8; WORD_GROUP_SIZE_IN_BYTES]);

impl PackedWordGroupView<'_> {
    #[inline(always)]
    fn is_zero(self) -> bool {
        PackedWordGroup::is_zero_bytes(self.0)
    }
}

#[derive(Clone)]
struct PackedWordGroupIter<'a> {
    groups: core::slice::Iter<'a, [u8; WORD_GROUP_SIZE_IN_BYTES]>,
}

impl<'a> Iterator for PackedWordGroupIter<'a> {
    type Item = PackedWordGroupView<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        self.groups.next().map(PackedWordGroupView)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.groups.size_hint()
    }
}

impl ExactSizeIterator for PackedWordGroupIter<'_> {}

struct PackedWordGroupCursor<'a> {
    groups: PackedWordGroups<'a>,
    current_group_index: usize,
}

impl<'a> PackedWordGroupCursor<'a> {
    #[inline(always)]
    fn new(groups: PackedWordGroups<'a>) -> Self {
        Self {
            groups,
            current_group_index: 0,
        }
    }

    #[inline(always)]
    fn is_at_end(&self) -> bool {
        self.current_group_index == self.groups.len().as_usize()
    }

    #[inline(always)]
    fn remaining_group_count(&self) -> PackedBytesResult<GroupCount> {
        self.groups
            .len()
            .as_usize()
            .checked_sub(self.current_group_index)
            .map(GroupCount::new)
            .ok_or(PackedBytesError::GroupCursorIndexExceededGroupCount)
    }

    #[inline(always)]
    fn consumes_remaining_groups(&self, group_count: GroupCount) -> PackedBytesResult<bool> {
        Ok(group_count == self.remaining_group_count()?)
    }

    #[inline(always)]
    fn count_zero_run(&self, first_group_is_known_zero: bool) -> PackedBytesResult<GroupCount> {
        self.groups
            .count_zero_run_from(self.current_group_index, first_group_is_known_zero)
    }

    #[inline(always)]
    fn scan_raw_run(&self) -> PackedBytesResult<RawRunScan> {
        self.groups.scan_raw_run_from(self.current_group_index)
    }

    #[inline(always)]
    fn advance(&mut self, group_count: GroupCount) -> PackedBytesResult<()> {
        self.current_group_index = self
            .current_group_index
            .checked_add(group_count.as_usize())
            .ok_or(PackedBytesError::GroupCursorIndexOverflow)?;
        if self.current_group_index > self.groups.len().as_usize() {
            return Err(PackedBytesError::GroupCursorAdvancedPastLastGroup);
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
struct PackedWordGroups<'a> {
    groups: &'a [[u8; WORD_GROUP_SIZE_IN_BYTES]],
}

impl<'a> PackedWordGroups<'a> {
    #[inline(always)]
    fn len(self) -> GroupCount {
        GroupCount::new(self.iter().len())
    }

    #[inline(always)]
    fn cursor(self) -> PackedWordGroupCursor<'a> {
        PackedWordGroupCursor::new(self)
    }

    #[inline(always)]
    fn iter(self) -> PackedWordGroupIter<'a> {
        PackedWordGroupIter {
            groups: self.groups.iter(),
        }
    }

    #[inline(always)]
    fn iter_from(self, start_group_index: usize) -> PackedWordGroupIter<'a> {
        let clamped_start_index = start_group_index.min(self.len().as_usize());
        PackedWordGroupIter {
            groups: self.groups[clamped_start_index..].iter(),
        }
    }

    #[inline(always)]
    fn get_view(
        self,
        group_index: usize,
        missing_group_error: PackedBytesError,
    ) -> PackedBytesResult<PackedWordGroupView<'a>> {
        self.groups
            .get(group_index)
            .map(PackedWordGroupView)
            .ok_or(missing_group_error)
    }

    #[inline(always)]
    fn count_zero_run_from(
        self,
        start_group_index: usize,
        first_group_is_known_zero: bool,
    ) -> PackedBytesResult<GroupCount> {
        let remaining_group_count = self
            .len()
            .as_usize()
            .checked_sub(start_group_index)
            .ok_or(PackedBytesError::ZeroRunStartGroupExceededGroupCount)?;
        let max_zero_run_group_count = remaining_group_count.min(MAX_RUN_GROUP_COUNT);
        if max_zero_run_group_count == 0 {
            return Ok(GroupCount::ZERO);
        }

        // When raw mode already proved the first probed group is zero, start
        // extending from the following group instead of re-reading that one.
        let mut groups = if first_group_is_known_zero {
            let next_group_index = start_group_index
                .checked_add(1)
                .ok_or(PackedBytesError::ZeroRunNextGroupIndexOverflow)?;
            self.iter_from(next_group_index)
        } else {
            let mut groups = self.iter_from(start_group_index);
            let Some(first_group) = groups.next() else {
                return Ok(GroupCount::ZERO);
            };
            if !first_group.is_zero() {
                return Ok(GroupCount::ZERO);
            }
            groups
        };

        let mut zero_run_group_count = 1usize;
        while zero_run_group_count < max_zero_run_group_count {
            let Some(group) = groups.next() else {
                break;
            };
            if !group.is_zero() {
                break;
            }
            zero_run_group_count = zero_run_group_count
                .checked_add(1)
                .ok_or(PackedBytesError::ZeroRunGroupCountOverflow)?;
        }

        Ok(GroupCount::new(zero_run_group_count))
    }

    #[inline(always)]
    fn scan_raw_run_from(self, start_group_index: usize) -> PackedBytesResult<RawRunScan> {
        debug_assert!(start_group_index <= self.len().as_usize());
        let initial_remaining_group_count = self
            .len()
            .as_usize()
            .checked_sub(start_group_index)
            .ok_or(PackedBytesError::RawRunStartGroupExceededGroupCount)?;
        let max_raw_run_group_count = initial_remaining_group_count.min(MAX_RUN_GROUP_COUNT);
        if max_raw_run_group_count == 0 {
            return Ok(RawRunScan {
                raw_run_group_count: GroupCount::ZERO,
                next_group_is_known_zero: false,
            });
        }

        // We only enter raw mode after zero-run detection already rejected the
        // current group, so the first group here is known raw.
        let mut raw_run_group_count = 1usize;
        while raw_run_group_count < max_raw_run_group_count {
            let groups_left_in_run = max_raw_run_group_count
                .checked_sub(raw_run_group_count)
                .ok_or(PackedBytesError::RawRunGroupCountUnderflow)?;
            // Without room for one coarse jump plus one future probe group,
            // consume the rest of the groups as raw.
            if groups_left_in_run < MIN_REMAINING_GROUP_COUNT_FOR_NEXT_PROBE {
                return Ok(RawRunScan {
                    raw_run_group_count: GroupCount::new(max_raw_run_group_count),
                    next_group_is_known_zero: false,
                });
            }

            // Jump forward in coarse steps while the path still looks raw-heavy.
            raw_run_group_count = raw_run_group_count
                .checked_add(RAW_RUN_SCAN_STRIDE_IN_GROUPS)
                .ok_or(PackedBytesError::RawRunGroupCountOverflow)?;
            let next_probe_group_index = start_group_index
                .checked_add(raw_run_group_count)
                .ok_or(PackedBytesError::RawRunProbeGroupIndexOverflow)?;
            if self
                .get_view(
                    next_probe_group_index,
                    PackedBytesError::RawRunProbeGroupIndexExceededGroupCount,
                )?
                .is_zero()
            {
                return Ok(RawRunScan {
                    raw_run_group_count: GroupCount::new(raw_run_group_count),
                    next_group_is_known_zero: true,
                });
            }
        }

        Ok(RawRunScan {
            raw_run_group_count: GroupCount::new(max_raw_run_group_count.min(raw_run_group_count)),
            next_group_is_known_zero: false,
        })
    }
}

#[derive(Clone, Copy)]
struct PackedWords<'a> {
    words: &'a [[u8; PACKED_WORD_SIZE_IN_BYTES]],
    word_bytes: &'a [u8],
    groups: PackedWordGroups<'a>,
}

impl<'a> PackedWords<'a> {
    #[inline(always)]
    fn len(self) -> WordCount {
        WordCount::new(self.iter().len())
    }

    #[inline(always)]
    fn iter(self) -> core::slice::Iter<'a, [u8; PACKED_WORD_SIZE_IN_BYTES]> {
        self.words.iter()
    }

    #[inline(always)]
    fn groups(self) -> PackedWordGroups<'a> {
        self.groups
    }

    #[inline(always)]
    fn available_word_count_from(self, start_word_index: usize) -> PackedBytesResult<WordCount> {
        self.len().checked_sub(
            WordCount::new(start_word_index),
            PackedBytesError::RawRunStartWordExceededFullWordCount,
        )
    }

    #[inline(always)]
    fn byte_range(
        self,
        start_word_index: usize,
        full_word_count: WordCount,
    ) -> PackedBytesResult<core::ops::Range<usize>> {
        PackedWord::byte_range(start_word_index, full_word_count)
    }
}

#[derive(Clone, Copy)]
struct PackedInput<'a> {
    words: PackedWords<'a>,
    tail: &'a [u8],
}

impl<'a> PackedInput<'a> {
    #[inline(always)]
    fn new(input: &'a [u8]) -> Self {
        let (full_words, tail) = input.as_chunks::<PACKED_WORD_SIZE_IN_BYTES>();
        let full_word_bytes = full_words.as_flattened();
        let (full_word_groups, _remaining_group_bytes) =
            full_word_bytes.as_chunks::<WORD_GROUP_SIZE_IN_BYTES>();
        Self {
            words: PackedWords {
                words: full_words,
                word_bytes: full_word_bytes,
                groups: PackedWordGroups {
                    groups: full_word_groups,
                },
            },
            tail,
        }
    }

    #[inline(always)]
    fn words(self) -> PackedWords<'a> {
        self.words
    }

    #[inline(always)]
    fn total_word_count(self) -> PackedBytesResult<WordCount> {
        self.words.len().checked_add(
            WordCount::new(usize::from(!self.tail.is_empty())),
            PackedBytesError::InputWordCountOverflow,
        )
    }

    #[inline(always)]
    fn write_raw_run<W: Write>(
        self,
        writer: &mut W,
        start_word_index: usize,
        raw_run_word_count: RunWordCount,
    ) -> PackedBytesResult<()> {
        let run_word_count = raw_run_word_count.to_word_count();
        let available_full_word_count = self.words.available_word_count_from(start_word_index)?;
        let full_word_count = run_word_count.min(available_full_word_count);
        if full_word_count > WordCount::ZERO {
            let full_word_range_in_bytes =
                self.words.byte_range(start_word_index, full_word_count)?;
            writer.write_all(&self.words.word_bytes[full_word_range_in_bytes])?;
        }

        if full_word_count == run_word_count {
            return Ok(());
        }
        // Reaching here means the raw run extends into the optional tail word,
        // which is written as one zero-padded logical word on the wire.
        if self.tail.is_empty() {
            return Err(PackedBytesError::RawRunExceedsAvailableInput);
        }

        let tail_word = PackedWord::from_tail_bytes(self.tail);
        writer.write_all(tail_word.as_bytes())?;
        Ok(())
    }
}

// --- Raw packed-run public API -------------------------------------------------

/// Writes `input` to `writer` using the packed run format described above.
///
/// The function streams directly to the provided writer in one pass over the
/// input slice and does not allocate a second full payload buffer.
///
/// # Arguments
///
/// * `writer` - Destination writer that receives the packed bytes
/// * `input` - Unpacked payload bytes to compress
///
/// # Errors
///
/// Returns an error if writing to `writer` fails.
#[cfg_attr(debug_assertions, inline(always))]
pub(crate) fn write_packed_words<W: Write>(writer: &mut W, input: &[u8]) -> PackedBytesResult<()> {
    let packed_input = PackedInput::new(input);
    // calculate all the words that we will need to write, including the tail as a packed word (if exists)
    let total_word_count = packed_input.total_word_count()?;
    if total_word_count == WordCount::ZERO {
        return Ok(());
    }

    let mut word_group_cursor = packed_input.words().groups().cursor();
    let mut written_word_count = WordCount::ZERO;
    // Carry a successful future zero-group probe across the loop boundary so
    // the same group is not compared again on the raw -> zero transition.
    let mut next_group_is_known_zero = false;
    while !word_group_cursor.is_at_end() {
        let zero_run_group_count = word_group_cursor.count_zero_run(next_group_is_known_zero)?;
        next_group_is_known_zero = false;
        if zero_run_group_count != GroupCount::ZERO {
            let zero_run_word_count = zero_run_group_count.to_run_word_count()?;
            // Zero runs only emit a header; the decoded bytes are implied zeros.
            write_run_header(writer, ZERO_RUN_TAG, zero_run_word_count)?;
            word_group_cursor.advance(zero_run_group_count)?;
            written_word_count = written_word_count.checked_add(
                zero_run_word_count.to_word_count(),
                PackedBytesError::ZeroRunWordCountOverflow,
            )?;
            // Very long zero regions are split into adjacent runs, so continue
            // scanning from the next group boundary.
            continue;
        }

        // Raw mode uses a coarse jump plus a future zero-group probe.
        let raw_run_scan = word_group_cursor.scan_raw_run()?;
        let grouped_raw_run_word_count = raw_run_scan.raw_run_group_count.to_run_word_count()?;
        // If the raw scan reaches the last full group, absorb the optional tail
        // word into the same record as long as the combined run still fits in
        // one wire header.
        let raw_run_word_count =
            if word_group_cursor.consumes_remaining_groups(raw_run_scan.raw_run_group_count)? {
                // we consumed all the groups, check if we can fit the tail in the same group
                let remaining_raw_run_word_count = total_word_count.checked_sub(
                    written_word_count,
                    PackedBytesError::RawRunWordCountUnderflow,
                )?;
                if remaining_raw_run_word_count <= WordCount::new(MAX_RUN_WORD_COUNT) {
                    RunWordCount::new(remaining_raw_run_word_count)?
                } else {
                    grouped_raw_run_word_count
                }
            } else {
                grouped_raw_run_word_count
            };

        write_run_header(writer, RAW_RUN_TAG, raw_run_word_count)?;
        packed_input.write_raw_run(writer, written_word_count.as_usize(), raw_run_word_count)?;
        word_group_cursor.advance(raw_run_scan.raw_run_group_count)?;
        written_word_count = written_word_count.checked_add(
            raw_run_word_count.to_word_count(),
            PackedBytesError::WrittenRawWordCountOverflow,
        )?;
        // If the raw scan already proved the next group is zero, carry that
        // state into the next loop iteration instead of probing the same group
        // again before extending the zero run.
        next_group_is_known_zero = raw_run_scan.next_group_is_known_zero;
    }

    if written_word_count < total_word_count {
        let trailing_word_count = total_word_count.checked_sub(
            written_word_count,
            PackedBytesError::TrailingRawRunWordCountUnderflow,
        )?;
        // The group scanner only sees complete 32-byte groups, so the trailing
        // raw write can only contain the leftover 1..=3 full words that did not
        // form a complete group, optionally plus the tail word.
        if trailing_word_count > WordCount::new(WORD_GROUP_SIZE_IN_WORDS) {
            return Err(PackedBytesError::TrailingRawRunExceededPartialTrailingGroup);
        }

        let trailing_run_word_count = RunWordCount::new(trailing_word_count)?;
        write_run_header(writer, RAW_RUN_TAG, trailing_run_word_count)?;
        packed_input.write_raw_run(
            writer,
            written_word_count.as_usize(),
            trailing_run_word_count,
        )?;
    }

    Ok(())
}

/// Reads packed runs from `reader` and expands them into `output`.
///
/// The caller supplies the exact unpacked destination buffer. This function
/// consumes exactly the packed bytes needed to fill `output`.
///
/// # Arguments
///
/// * `reader` - Source reader providing packed bytes
/// * `output` - Destination buffer for the unpacked payload
///
/// # Errors
///
/// Returns an error if:
/// - reading from `reader` fails
/// - the packed stream is truncated
/// - the packed stream expands beyond `output`
/// - the packed stream contains an unknown run tag
/// - the packed stream sets non-zero bytes outside the logical payload length
#[cfg_attr(debug_assertions, inline(always))]
pub(crate) fn read_packed_words_into<R: Read>(
    reader: &mut R,
    output: &mut [u8],
) -> PackedBytesResult<()> {
    // Round up to the nearest 8-byte word because the packed stream always
    // counts runs in logical words, even when the decoded payload ends mid-word.
    let total_word_count = WordCount::from_len_in_bytes_rounded_up(output.len())?;
    let mut decoded_word_count = WordCount::ZERO;

    while decoded_word_count < total_word_count {
        let (tag, run_word_count) = read_run_header(reader)?;
        let run_word_count_in_words = run_word_count.to_word_count();
        let remaining_word_count = total_word_count.checked_sub(
            decoded_word_count,
            PackedBytesError::RunWordIndexExceededOutputLength,
        )?;
        if run_word_count_in_words > remaining_word_count {
            return Err(PackedBytesError::RunExceedsOutputLength);
        }
        match tag {
            ZERO_RUN_TAG => {
                write_zero_run_into_slice(output, decoded_word_count.as_usize(), run_word_count)?
            }
            RAW_RUN_TAG => read_raw_run_into_slice(
                reader,
                output,
                decoded_word_count.as_usize(),
                run_word_count,
            )?,
            _ => return Err(PackedBytesError::RunTagInvalid),
        }
        decoded_word_count = decoded_word_count.checked_add(
            run_word_count_in_words,
            PackedBytesError::DecodeWordIndexOverflow,
        )?;
    }

    Ok(())
}

/// Reads packed runs from `reader` and expands them into a newly allocated
/// `Vec<u8>`.
///
/// This path allocates the final output once, zero-fills it, and then reuses
/// the slice decoder so raw runs go through bulk reads and zero runs go
/// through slice filling.
///
/// # Arguments
///
/// * `reader` - Source reader providing packed bytes
/// * `output_len_in_bytes` - Exact logical unpacked output length
///
/// # Errors
///
/// Returns an error if:
/// - reading from `reader` fails
/// - the packed stream is truncated
/// - the packed stream expands beyond `output_len_in_bytes`
/// - the packed stream contains an unknown run tag
/// - the packed stream sets non-zero bytes outside the logical payload length
#[cfg_attr(debug_assertions, inline(always))]
pub(crate) fn read_packed_words_to_vec<R: Read>(
    reader: &mut R,
    output_len_in_bytes: usize,
) -> PackedBytesResult<Vec<u8>> {
    ensure_output_len_is_allocatable(output_len_in_bytes)?;
    let mut output = alloc::vec![0; output_len_in_bytes];
    read_packed_words_into(reader, &mut output)?;
    Ok(output)
}

// --- Length-prefixed public API ------------------------------------------------

/// Packs a payload using Gen Zero Elision Encoding (`GenZee`).
///
/// This is the high-level public `GenZee` entry point. It writes the unpacked
/// payload length first and then streams the encoded `GenZee` runs.
///
/// # Arguments
///
/// * `writer` - Destination writer for the length-prefixed `GenZee` payload
/// * `payload` - Logical unpacked payload bytes
///
/// # Errors
///
/// Returns an error if the payload length does not fit into the 32-bit wire
/// header or writing the encoded payload fails.
#[cfg_attr(debug_assertions, inline(always))]
pub fn genzee_pack<W: Write>(writer: &mut W, payload: &[u8]) -> PackedBytesResult<()> {
    write_len_prefixed_packed_bytes(writer, payload)
}

/// Reads a `GenZee` payload into a newly allocated vector.
///
/// This is the high-level public `GenZee` decode entry point. It reads the
/// length-prefixed wire format and returns the unpacked payload bytes.
///
/// # Arguments
///
/// * `reader` - Source reader providing a length-prefixed `GenZee` payload
///
/// # Returns
///
/// Returns the unpacked payload bytes.
///
/// # Errors
///
/// Returns an error if the wire header is invalid or the `GenZee` payload is
/// malformed.
#[cfg_attr(debug_assertions, inline(always))]
pub fn genzee_unpack<R: Read>(reader: &mut R) -> PackedBytesResult<Vec<u8>> {
    read_len_prefixed_packed_bytes_to_vec(reader)
}

/// Reads a `GenZee` payload directly into the provided output slice.
///
/// This is the high-level public `GenZee` decode entry point for callers that
/// already own the destination buffer. The wire header must advertise exactly
/// `output.len()` bytes.
///
/// # Arguments
///
/// * `reader` - Source reader providing a length-prefixed `GenZee` payload
/// * `output` - Destination slice for the unpacked payload
///
/// # Errors
///
/// Returns an error if the wire header length does not match `output.len()` or
/// if the `GenZee` payload is malformed.
#[cfg_attr(debug_assertions, inline(always))]
pub fn genzee_unpack_into<R: Read>(reader: &mut R, output: &mut [u8]) -> PackedBytesResult<()> {
    read_len_prefixed_packed_bytes_into(reader, output)
}

/// Writes a packed byte payload prefixed by its original unpacked length.
///
/// This is the length-prefixed `GenZee` / `PackedVmBytes` wire format entry
/// point used by Borsh-facing callers. It writes the logical length first, then
/// streams the packed runs.
///
/// # Arguments
///
/// * `writer` - Destination Borsh writer
/// * `payload` - Logical unpacked payload bytes
///
/// # Errors
///
/// Returns an error if the payload length does not fit into the 32-bit wire
/// header or writing the packed payload fails.
#[cfg_attr(debug_assertions, inline(always))]
pub(crate) fn write_len_prefixed_packed_bytes<W: Write>(
    writer: &mut W,
    payload: &[u8],
) -> PackedBytesResult<()> {
    let wire_header = PackedBytesWireHeader::new(payload.len())?;
    writer.write_all(wire_header.as_bytes())?;
    write_packed_words(writer, payload)
}

/// Reads a length-prefixed `GenZee` payload into the provided output slice.
///
/// # Arguments
///
/// * `reader` - Source Borsh reader
/// * `output` - Destination slice that must exactly match the advertised length
///
/// # Errors
///
/// Returns an error if the wire header length does not match `output.len()` or
/// if the packed payload is malformed.
#[cfg_attr(debug_assertions, inline(always))]
pub(crate) fn read_len_prefixed_packed_bytes_into<R: Read>(
    reader: &mut R,
    output: &mut [u8],
) -> PackedBytesResult<()> {
    let original_len_in_bytes =
        PackedBytesWireHeader::read_from_reader(reader)?.original_len_in_bytes();
    if original_len_in_bytes != output.len() {
        return Err(PackedBytesError::WireLengthDoesNotMatchDestinationSliceLength);
    }

    read_packed_words_into(reader, output)
}

/// Reads a length-prefixed `GenZee` payload into a newly allocated vector.
///
/// This owned decode path allocates the final output once and then uses the
/// slice decoder so raw runs go through bulk reads and zero runs go through
/// slice filling.
///
/// # Arguments
///
/// * `reader` - Source Borsh reader
///
/// # Returns
///
/// Returns the unpacked payload bytes.
///
/// # Errors
///
/// Returns an error if the wire header is invalid or the `GenZee` payload is
/// malformed.
#[cfg_attr(debug_assertions, inline(always))]
pub(crate) fn read_len_prefixed_packed_bytes_to_vec<R: Read>(
    reader: &mut R,
) -> PackedBytesResult<Vec<u8>> {
    let original_len_in_bytes =
        PackedBytesWireHeader::read_from_reader(reader)?.original_len_in_bytes();
    read_packed_words_to_vec(reader, original_len_in_bytes)
}

struct RawRunScan {
    raw_run_group_count: GroupCount,
    next_group_is_known_zero: bool,
}

// --- Encode/decode helpers -----------------------------------------------------

#[cfg_attr(debug_assertions, inline(always))]
fn write_run_header<W: Write>(
    writer: &mut W,
    tag: u8,
    run_word_count: RunWordCount,
) -> PackedBytesResult<()> {
    let encoded = [tag, run_word_count.encoded_additional_word_count()];
    writer.write_all(&encoded)?;
    Ok(())
}

#[cfg_attr(debug_assertions, inline(always))]
/// Reads a raw run whose wire length is expressed in logical words.
///
/// `run_word_count` counts 8-byte logical words exactly as they appear in the
/// packed stream. The final logical word may still decode into fewer than 8
/// output bytes when the destination slice ends mid-word. The exact logical
/// output length is known from the outer wire header, so this helper bulk-reads
/// all full logical words that fit and then, when needed, reads one final
/// logical word and writes only the prefix that belongs in `output`.
fn read_raw_run_into_slice<R: Read>(
    reader: &mut R,
    output: &mut [u8],
    start_word_index: usize,
    run_word_count: RunWordCount,
) -> PackedBytesResult<()> {
    let start_offset_in_bytes = word_start_offset_in_bytes(start_word_index)?;
    let run_output_layout =
        PackedWord::output_layout(output.len(), start_offset_in_bytes, run_word_count)?;
    let full_output_range_in_bytes =
        PackedWord::byte_range(start_word_index, run_output_layout.full_output_word_count)?;

    if run_output_layout.full_output_word_count > WordCount::ZERO {
        reader.read_exact(&mut output[full_output_range_in_bytes.clone()])?;
    }
    if run_output_layout.full_output_word_count == run_word_count.to_word_count() {
        return Ok(());
    }

    // One full wire word remains. This only happens when the raw run reaches
    // the payload tail, so the wire still stores a full zero-padded word while
    // the output only needs the final partial-word prefix.
    let last_partial_output_start_offset_in_bytes = full_output_range_in_bytes.end;
    let wire_word = PackedWord::read_from_reader(reader)?;
    let tail_payload_bytes =
        wire_word.payload_bytes(output.len(), last_partial_output_start_offset_in_bytes)?;
    let end_offset_in_bytes = last_partial_output_start_offset_in_bytes
        .checked_add(tail_payload_bytes.len())
        .ok_or(PackedBytesError::OutputWordEndOffsetOverflow)?;
    output[last_partial_output_start_offset_in_bytes..end_offset_in_bytes]
        .copy_from_slice(tail_payload_bytes);
    Ok(())
}

#[cfg_attr(debug_assertions, inline(always))]
fn write_zero_run_into_slice(
    output: &mut [u8],
    start_word_index: usize,
    run_word_count: RunWordCount,
) -> PackedBytesResult<()> {
    let start_offset_in_bytes = word_start_offset_in_bytes(start_word_index)?;
    let run_output_layout =
        PackedWord::output_layout(output.len(), start_offset_in_bytes, run_word_count)?;
    let end_offset_in_bytes = start_offset_in_bytes
        .checked_add(run_output_layout.output_len_in_bytes)
        .ok_or(PackedBytesError::OutputWordEndOffsetOverflow)?;
    output[start_offset_in_bytes..end_offset_in_bytes].fill(0);
    Ok(())
}

#[cfg_attr(debug_assertions, inline(always))]
fn read_run_header<R: Read>(reader: &mut R) -> PackedBytesResult<(u8, RunWordCount)> {
    let mut encoded = [0u8; PACKED_RUN_HEADER_SIZE_IN_BYTES];
    reader.read_exact(&mut encoded)?;
    let tag = encoded[0];
    Ok((
        tag,
        RunWordCount::from_encoded_additional_word_count(encoded[1]),
    ))
}

struct RunOutputLayout {
    output_len_in_bytes: usize,
    full_output_word_count: WordCount,
}

#[cfg_attr(debug_assertions, inline(always))]
/// Returns the byte length of the final partial payload word.
///
/// This helper is only valid for the tail path, so it rejects zero-length and
/// full-word lengths instead of silently clamping them.
fn tail_payload_len_in_bytes(
    output_len_in_bytes: usize,
    start_offset_in_bytes: usize,
) -> PackedBytesResult<usize> {
    let remaining_output_len_in_bytes = output_len_in_bytes
        .checked_sub(start_offset_in_bytes)
        .ok_or(PackedBytesError::OutputWordStartsPastOutputLength)?;
    if remaining_output_len_in_bytes == 0
        || remaining_output_len_in_bytes >= PACKED_WORD_SIZE_IN_BYTES
    {
        Err(PackedBytesError::LastPartialOutputWordLengthWasNotPartial)
    } else {
        Ok(remaining_output_len_in_bytes)
    }
}

#[cfg_attr(debug_assertions, inline(always))]
fn word_start_offset_in_bytes(word_index: usize) -> PackedBytesResult<usize> {
    word_index
        .checked_mul(PACKED_WORD_SIZE_IN_BYTES)
        .ok_or(PackedBytesError::WordStartOffsetOverflow)
}

#[cfg_attr(debug_assertions, inline(always))]
fn ensure_output_len_is_allocatable(output_len_in_bytes: usize) -> PackedBytesResult<()> {
    if output_len_in_bytes > MAX_ALLOCATABLE_OUTPUT_LEN_IN_BYTES {
        return Err(PackedBytesError::OutputLengthExceedsMaxPayload);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{
        MAX_ALLOCATABLE_OUTPUT_LEN_IN_BYTES, MAX_RUN_WORD_COUNT, PACKED_WORD_SIZE_IN_BYTES,
        PackedBytesError, PackedWord, RAW_RUN_SCAN_STRIDE_IN_GROUPS, RAW_RUN_TAG,
        WORD_GROUP_SIZE_IN_BYTES, WORD_GROUP_SIZE_IN_WORDS, ZERO_RUN_TAG, genzee_pack,
        genzee_unpack, genzee_unpack_into, read_len_prefixed_packed_bytes_into,
        read_len_prefixed_packed_bytes_to_vec, read_packed_words_into, read_packed_words_to_vec,
        write_len_prefixed_packed_bytes, write_packed_words,
    };
    use alloc::vec::Vec as TestVec;
    use rstest::{fixture, rstest};

    #[cfg(not(feature = "std"))]
    extern crate alloc;

    fn roundtrip(input: &[u8]) -> TestVec<u8> {
        let mut packed = TestVec::new();
        write_packed_words(&mut packed, input).expect("packed write should succeed");
        let mut unpacked = alloc::vec![0u8; input.len()];
        let mut slice_reader = packed.as_slice();
        read_packed_words_into(&mut slice_reader, &mut unpacked)
            .expect("packed read should succeed");
        assert!(
            slice_reader.is_empty(),
            "packed slice reader should be fully consumed"
        );
        let mut vec_reader = packed.as_slice();
        let unpacked_to_vec = read_packed_words_to_vec(&mut vec_reader, input.len())
            .expect("packed vec read should succeed");
        assert!(
            vec_reader.is_empty(),
            "packed vec reader should be fully consumed"
        );
        assert_eq!(unpacked_to_vec, input);
        unpacked
    }

    #[fixture]
    fn raw_run_boundary_input(
        #[default(254usize)] word_count: usize,
        #[default(0usize)] extra_byte_count: usize,
        #[default(0x01u8)] fill_byte: u8,
    ) -> TestVec<u8> {
        let input_len_in_bytes = word_count
            .checked_mul(PACKED_WORD_SIZE_IN_BYTES)
            .and_then(|full_word_len_in_bytes| full_word_len_in_bytes.checked_add(extra_byte_count))
            .expect("raw boundary fixture length should fit into usize");
        alloc::vec![fill_byte; input_len_in_bytes]
    }

    #[derive(Clone, Copy, Debug)]
    enum ProbeBoundaryCase {
        WithoutProbeRoom,
        BeforeFirstProbe,
        AtFirstProbe,
    }

    fn word_group_input(group_fill_bytes: &[u8]) -> TestVec<u8> {
        let input_capacity_in_bytes = group_fill_bytes
            .len()
            .checked_mul(WORD_GROUP_SIZE_IN_BYTES)
            .expect("test input capacity should fit into usize");
        let mut input = TestVec::with_capacity(input_capacity_in_bytes);
        for &fill_byte in group_fill_bytes {
            input.extend_from_slice(&alloc::vec![fill_byte; WORD_GROUP_SIZE_IN_BYTES]);
        }
        input
    }

    #[fixture]
    fn probe_boundary_input(
        #[default(ProbeBoundaryCase::WithoutProbeRoom)] case: ProbeBoundaryCase,
        #[default(0usize)] extra_byte_count: usize,
    ) -> TestVec<u8> {
        let group_fill_bytes = match case {
            ProbeBoundaryCase::WithoutProbeRoom => {
                let mut group_fill_bytes = alloc::vec![0x01u8; RAW_RUN_SCAN_STRIDE_IN_GROUPS];
                group_fill_bytes.push(0x00);
                group_fill_bytes
            }
            ProbeBoundaryCase::BeforeFirstProbe => {
                let mut group_fill_bytes = alloc::vec![0x01u8; RAW_RUN_SCAN_STRIDE_IN_GROUPS];
                group_fill_bytes.push(0x00);
                group_fill_bytes.push(0x01);
                group_fill_bytes
            }
            ProbeBoundaryCase::AtFirstProbe => {
                let mut group_fill_bytes = alloc::vec![0x01u8; RAW_RUN_SCAN_STRIDE_IN_GROUPS + 1];
                group_fill_bytes.push(0x00);
                group_fill_bytes
            }
        };
        let mut input = word_group_input(&group_fill_bytes);
        input.extend_from_slice(&alloc::vec![0x01u8; extra_byte_count]);
        input
    }

    fn expected_raw_run_payload(input: &[u8]) -> TestVec<u8> {
        let full_word_len_in_bytes =
            input.len() / PACKED_WORD_SIZE_IN_BYTES * PACKED_WORD_SIZE_IN_BYTES;
        let mut payload = input[..full_word_len_in_bytes].to_vec();
        if full_word_len_in_bytes < input.len() {
            let tail_word = PackedWord::from_tail_bytes(&input[full_word_len_in_bytes..]);
            payload.extend_from_slice(tail_word.as_bytes());
        }
        payload
    }

    #[test]
    fn len_prefixed_packed_bytes_roundtrip_into_vec_and_slice() {
        let payload = alloc::vec![
            0u8, 0, 0, 0, 1, 2, 3, 4, 0, 0, 0, 0, 5, 6, 7, 8, 0, 0, 0, 0, 9, 10, 11, 12,
        ];
        let mut encoded = TestVec::new();
        write_len_prefixed_packed_bytes(&mut encoded, &payload)
            .expect("length-prefixed packed bytes should serialize");

        let mut vec_reader = encoded.as_slice();
        let decoded_to_vec = read_len_prefixed_packed_bytes_to_vec(&mut vec_reader)
            .expect("length-prefixed packed bytes should decode to vec");
        assert!(vec_reader.is_empty(), "vec reader should be fully consumed");
        assert_eq!(decoded_to_vec, payload);

        let mut slice_reader = encoded.as_slice();
        let mut decoded_to_slice = alloc::vec![0u8; payload.len()];
        read_len_prefixed_packed_bytes_into(&mut slice_reader, &mut decoded_to_slice)
            .expect("length-prefixed packed bytes should decode into slice");
        assert!(
            slice_reader.is_empty(),
            "slice reader should be fully consumed"
        );
        assert_eq!(decoded_to_slice, payload);
    }

    #[test]
    fn genzee_pack_unpack_roundtrip() {
        let payload = alloc::vec![
            0u8, 0, 0, 0, 1, 2, 3, 4, 0, 0, 0, 0, 5, 6, 7, 8, 0, 0, 0, 0, 9, 10, 11, 12,
        ];
        let mut encoded = TestVec::new();
        genzee_pack(&mut encoded, &payload).expect("GenZee pack should serialize");

        let mut reader = encoded.as_slice();
        let decoded = genzee_unpack(&mut reader).expect("GenZee unpack should decode");

        assert!(reader.is_empty(), "GenZee reader should be fully consumed");
        assert_eq!(decoded, payload);

        let mut slice_reader = encoded.as_slice();
        let mut decoded_to_slice = alloc::vec![0u8; payload.len()];
        genzee_unpack_into(&mut slice_reader, &mut decoded_to_slice)
            .expect("GenZee unpack into slice should decode");
        assert!(
            slice_reader.is_empty(),
            "GenZee slice reader should be fully consumed"
        );
        assert_eq!(decoded_to_slice, payload);
    }

    #[test]
    fn len_prefixed_packed_bytes_rejects_wrong_destination_length() {
        let payload = alloc::vec![1u8, 2, 3, 4];
        let mut encoded = TestVec::new();
        write_len_prefixed_packed_bytes(&mut encoded, &payload)
            .expect("length-prefixed packed bytes should serialize");

        let mut reader = encoded.as_slice();
        let mut wrong_output = [0u8; 3];
        let result = read_len_prefixed_packed_bytes_into(&mut reader, &mut wrong_output);
        assert!(
            matches!(
                result,
                Err(PackedBytesError::WireLengthDoesNotMatchDestinationSliceLength)
            ),
            "wrong destination length should fail with a dedicated error"
        );
    }

    #[test]
    fn packed_words_roundtrip_empty() {
        assert_eq!(roundtrip(&[]), TestVec::<u8>::new());
    }

    #[test]
    fn packed_words_roundtrip_zero_words() {
        let input = alloc::vec![0u8; 32];
        let mut packed = TestVec::new();
        write_packed_words(&mut packed, &input).expect("packed write should succeed");
        assert_eq!(packed, alloc::vec![ZERO_RUN_TAG, 0x03]);
        assert_eq!(roundtrip(&input), input);
    }

    #[test]
    fn packed_words_roundtrip_dense_words() {
        let input: TestVec<u8> = (1u8..=32u8).collect();
        let mut packed = TestVec::new();
        write_packed_words(&mut packed, &input).expect("packed write should succeed");
        assert_eq!(packed[0], RAW_RUN_TAG);
        assert_eq!(packed[1], 0x03);
        assert_eq!(&packed[2..], input.as_slice());
        assert_eq!(roundtrip(&input), input);
    }

    #[test]
    fn packed_words_single_zero_word_stays_raw() {
        let input = alloc::vec![0u8; 8];
        let mut packed = TestVec::new();
        write_packed_words(&mut packed, &input).expect("packed write should succeed");
        assert_eq!(
            packed,
            alloc::vec![RAW_RUN_TAG, 0x00, 0, 0, 0, 0, 0, 0, 0, 0]
        );
        assert_eq!(roundtrip(&input), input);
    }

    #[test]
    fn packed_words_roundtrip_with_intertwined_zeros() {
        let input = alloc::vec![
            1, 0, 2, 0, 3, 0, 4, 0, 0, 5, 0, 6, 0, 7, 0, 8, 0, 0, 0, 9, 10, 0, 0, 11,
        ];
        assert_eq!(roundtrip(&input), input);
    }

    #[test]
    fn packed_words_roundtrip_partial_final_word() {
        let input = alloc::vec![9u8, 8, 0, 7, 0, 6, 0];
        assert_eq!(roundtrip(&input), input);
    }

    #[test]
    fn packed_words_full_groups_with_partial_tail_roundtrip_once() {
        let input: TestVec<u8> = (1u8..=39u8).collect();
        let mut packed = TestVec::new();
        write_packed_words(&mut packed, &input).expect("packed write should succeed");
        assert_eq!(packed[0], RAW_RUN_TAG);
        assert_eq!(packed[1], 0x04);
        assert_eq!(packed.len(), 42);
        assert_eq!(roundtrip(&input), input);
    }

    #[test]
    fn packed_words_max_raw_run_with_tail_emits_second_raw_record() {
        let first_raw_run_len_in_bytes = MAX_RUN_WORD_COUNT * PACKED_WORD_SIZE_IN_BYTES;
        let tail_byte = 0xCD;
        let mut input = alloc::vec![0xAB; first_raw_run_len_in_bytes];
        input.push(tail_byte);

        let mut packed = TestVec::new();
        write_packed_words(&mut packed, &input).expect("packed write should succeed");

        let second_run_header_index = 2 + first_raw_run_len_in_bytes;
        let expected_tail_word = PackedWord::from_tail_bytes(&[tail_byte]);

        assert_eq!(packed[0], RAW_RUN_TAG);
        assert_eq!(packed[1], u8::MAX);
        assert_eq!(
            &packed[2..second_run_header_index],
            &input[..first_raw_run_len_in_bytes]
        );
        assert_eq!(packed[second_run_header_index], RAW_RUN_TAG);
        assert_eq!(packed[second_run_header_index + 1], 0x00);
        assert_eq!(
            &packed[second_run_header_index + 2..],
            expected_tail_word.as_bytes()
        );
        assert_eq!(roundtrip(&input), input);
    }

    #[rstest]
    #[case(254, 0)]
    #[case(254, 1)]
    #[case(255, 0)]
    #[case(255, 1)]
    #[case(256, 0)]
    #[case(256, 1)]
    #[case(257, 0)]
    #[case(257, 1)]
    #[case(258, 0)]
    #[case(258, 1)]
    fn packed_words_raw_run_boundary_matrix_roundtrips(
        #[case] word_count: usize,
        #[case] extra_byte_count: usize,
        #[values(0x01u8, 0x00u8)] fill_byte: u8,
        #[with(word_count, extra_byte_count, fill_byte)] raw_run_boundary_input: TestVec<u8>,
    ) {
        assert_eq!(
            roundtrip(&raw_run_boundary_input),
            raw_run_boundary_input,
            "roundtrip should succeed for fill byte {fill_byte:#04x}, {word_count} words, and {extra_byte_count} extra bytes"
        );
    }

    #[rstest]
    #[case(ProbeBoundaryCase::WithoutProbeRoom, 0)]
    #[case(ProbeBoundaryCase::WithoutProbeRoom, 1)]
    #[case(ProbeBoundaryCase::BeforeFirstProbe, 0)]
    #[case(ProbeBoundaryCase::BeforeFirstProbe, 1)]
    fn packed_words_probe_boundary_stays_raw(
        #[case] case: ProbeBoundaryCase,
        #[case] extra_byte_count: usize,
        #[with(case, extra_byte_count)] probe_boundary_input: TestVec<u8>,
    ) {
        let mut packed = TestVec::new();
        write_packed_words(&mut packed, &probe_boundary_input)
            .expect("packed write should succeed");

        let expected_raw_word_count = probe_boundary_input
            .len()
            .checked_add(PACKED_WORD_SIZE_IN_BYTES - 1)
            .expect("probe boundary input length should fit into usize")
            / PACKED_WORD_SIZE_IN_BYTES;
        let expected_raw_payload = expected_raw_run_payload(&probe_boundary_input);

        assert_eq!(packed[0], RAW_RUN_TAG);
        assert_eq!(
            packed[1],
            u8::try_from(expected_raw_word_count - 1).unwrap()
        );
        assert_eq!(&packed[2..], expected_raw_payload.as_slice());
        assert_eq!(
            roundtrip(&probe_boundary_input),
            probe_boundary_input,
            "roundtrip should stay raw for {case:?} with {extra_byte_count} extra bytes"
        );
    }

    #[rstest]
    #[case(0)]
    #[case(1)]
    fn packed_words_zero_group_at_first_probe_starts_zero_run(
        #[case] extra_byte_count: usize,
        #[with(ProbeBoundaryCase::AtFirstProbe, extra_byte_count)] probe_boundary_input: TestVec<
            u8,
        >,
    ) {
        let mut packed = TestVec::new();
        write_packed_words(&mut packed, &probe_boundary_input)
            .expect("packed write should succeed");

        let first_raw_run_word_count =
            (RAW_RUN_SCAN_STRIDE_IN_GROUPS + 1) * WORD_GROUP_SIZE_IN_WORDS;
        let first_raw_run_len_in_bytes = first_raw_run_word_count * PACKED_WORD_SIZE_IN_BYTES;
        let second_run_header_index = 2 + first_raw_run_len_in_bytes;

        assert_eq!(packed[0], RAW_RUN_TAG);
        assert_eq!(
            packed[1],
            u8::try_from(first_raw_run_word_count - 1).unwrap()
        );
        assert_eq!(
            &packed[2..second_run_header_index],
            &probe_boundary_input[..first_raw_run_len_in_bytes]
        );
        assert_eq!(packed[second_run_header_index], ZERO_RUN_TAG);
        assert_eq!(
            packed[second_run_header_index + 1],
            u8::try_from(WORD_GROUP_SIZE_IN_WORDS - 1).unwrap()
        );

        if extra_byte_count == 0 {
            assert_eq!(packed.len(), second_run_header_index + 2);
        } else {
            let third_run_header_index = second_run_header_index + 2;
            let tail_start_in_bytes = first_raw_run_len_in_bytes + WORD_GROUP_SIZE_IN_BYTES;
            let expected_tail_word =
                PackedWord::from_tail_bytes(&probe_boundary_input[tail_start_in_bytes..]);
            assert_eq!(packed[third_run_header_index], RAW_RUN_TAG);
            assert_eq!(packed[third_run_header_index + 1], 0x00);
            assert_eq!(
                &packed[third_run_header_index + 2..],
                expected_tail_word.as_bytes()
            );
        }

        assert_eq!(
            roundtrip(&probe_boundary_input),
            probe_boundary_input,
            "roundtrip should start a zero run at the first probe with {extra_byte_count} extra bytes"
        );
    }

    #[test]
    fn packed_words_skipped_zero_group_stays_raw() {
        let mut input = alloc::vec![0u8; 96];
        input[..32].fill(0x11);
        input[64..].fill(0x22);

        let mut packed = TestVec::new();
        write_packed_words(&mut packed, &input).expect("packed write should succeed");

        assert_eq!(packed[0], RAW_RUN_TAG);
        assert_eq!(packed[1], 0x0b);
        assert_eq!(&packed[2..], input.as_slice());
        assert_eq!(roundtrip(&input), input);
    }

    #[test]
    fn packed_words_rejects_truncated_run_header() {
        let mut output = alloc::vec![0u8; 8];
        let mut reader = [ZERO_RUN_TAG].as_slice();
        let result = read_packed_words_into(&mut reader, &mut output);
        assert!(result.is_err(), "truncated run header should fail");
    }

    #[test]
    fn packed_words_rejects_unknown_run_tag() {
        let mut output = alloc::vec![0u8; 8];
        let mut reader = [0x7F, 0x00].as_slice();
        let result = read_packed_words_into(&mut reader, &mut output);
        assert!(
            matches!(result, Err(PackedBytesError::RunTagInvalid)),
            "unknown run tag should fail with a dedicated error"
        );
    }

    #[test]
    fn packed_words_rejects_raw_run_that_exceeds_output() {
        let mut encoded = alloc::vec![RAW_RUN_TAG, 0x01];
        encoded.extend_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8]);
        encoded.extend_from_slice(&[9, 10, 11, 12, 13, 14, 15, 16]);
        let mut output = alloc::vec![0u8; 8];
        let mut reader = encoded.as_slice();
        let result = read_packed_words_into(&mut reader, &mut output);
        assert!(result.is_err(), "raw run should not exceed output length");
    }

    #[test]
    fn packed_words_rejects_non_zero_padding_in_partial_raw_word() {
        let mut encoded = alloc::vec![RAW_RUN_TAG, 0x00];
        encoded.extend_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8]);
        let mut output = alloc::vec![0u8; 7];
        let mut reader = encoded.as_slice();
        let result = read_packed_words_into(&mut reader, &mut output);
        assert!(
            matches!(
                result,
                Err(PackedBytesError::TailWordContainsNonZeroPadding)
            ),
            "raw word padding should fail with a dedicated error"
        );
    }

    #[test]
    fn packed_words_to_vec_rejects_output_len_over_cap() {
        // One byte past the policy cap must be rejected before any allocation.
        let output_len_in_bytes = MAX_ALLOCATABLE_OUTPUT_LEN_IN_BYTES.saturating_add(1);
        let mut reader = [].as_slice();
        let result = read_packed_words_to_vec(&mut reader, output_len_in_bytes);
        assert!(
            matches!(result, Err(PackedBytesError::OutputLengthExceedsMaxPayload)),
            "decode length past the cap should fail with a dedicated error"
        );
    }
}
