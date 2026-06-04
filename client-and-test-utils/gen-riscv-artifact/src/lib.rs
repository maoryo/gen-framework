//! RISC-V code artifact types and ABI extraction.
//!
//! This crate provides [`RiscvCodeArtifact`] and related types for representing
//! RISC-V contract binaries with embedded ABI metadata.

use borsh::io::{
    Error as BorshIoError, ErrorKind as BorshIoErrorKind, Read as BorshRead, Write as BorshWrite,
};
use borsh::{BorshDeserialize, BorshSerialize};
use bytes::Bytes;
use gen_contract_metadata::abi::Abi;
use gen_contract_metadata::abi::abi_v1::{ABI_HEADER_SIZE, ABI_MAGIC, ABI_VERSION, AbiContract};
use gen_contract_metadata::entry_point_configuration::EntryPointConfiguration;
use gen_digest::HashDigest;
use gen_serialization::GenSafeSerialize;
use object::{Object, ObjectSection};
use sha2::{Digest as _, Sha256};
use std::{collections::BTreeMap, sync::Arc};
use thiserror::Error;
use zerocopy::FromBytes as _;
use zerocopy::byteorder::{LittleEndian, U32};
use zerocopy_derive::{FromBytes, Immutable, IntoBytes, KnownLayout, Unaligned};

const FRAME_HEADER_SIZE_IN_BYTES: usize = size_of::<ArtifactWireHeader>();
const FRAME_DESERIALIZE_INITIAL_CAPACITY_IN_BYTES: usize = 1_024;

/// Entry-point name → [`EntryPointConfiguration`] mapping shape used
/// by [`RiscvCodeArtifact`] and its consumers. `BTreeMap` so the
/// ordering used by [`RiscvCodeArtifact::compute_digest`] (sorted by
/// name) is the natural iteration order — see the digest sort at
/// `compute_digest`'s call sites.
pub type EntryPointMap = BTreeMap<String, EntryPointConfiguration>;

const ABI_SECTION_NAME: &str = ".gen.abi";

/// Reads the raw embedded ABI JSON bytes from a RISC-V ELF binary
/// without parsing them into a strongly-typed [`Abi`].
///
/// Parses the ELF, locates the `.gen.abi` rodata section, and validates
/// the section header (magic + version + JSON length). Returns the
/// canonical bytes the contract author shipped — useful when the caller
/// needs to hash or store the JSON verbatim, since a parse / re-serialize
/// round-trip is at the mercy of serde's struct field ordering rather
/// than the bytes embedded in the artifact.
pub fn read_abi_json_bytes_from_riscv(payload: &[u8]) -> Result<Vec<u8>, String> {
    let obj = object::File::parse(payload).map_err(|e| {
        format!("Failed to parse RISC-V ELF binary (section '{ABI_SECTION_NAME}'): {e}")
    })?;

    match obj.architecture() {
        object::Architecture::Riscv32 | object::Architecture::Riscv64 => {}
        other => {
            return Err(format!(
                "Expected RISC-V binary for section '{ABI_SECTION_NAME}', found {other:?}"
            ));
        }
    }

    let section = obj
        .section_by_name(ABI_SECTION_NAME)
        .ok_or_else(|| format!("Section '{ABI_SECTION_NAME}' not found in RISC-V binary"))?;

    let section_data = section
        .data()
        .map_err(|e| format!("Failed to read section data for '{ABI_SECTION_NAME}': {e}"))?;

    if section_data.len() < ABI_HEADER_SIZE {
        return Err(format!(
            "Section '{ABI_SECTION_NAME}' too short: {} bytes (minimum {ABI_HEADER_SIZE} bytes for header)",
            section_data.len()
        ));
    }

    const FIELD_SIZE: usize = size_of::<u64>();
    let read_u64 = |bytes: &[u8], field_name: &str| -> Result<u64, String> {
        Ok(u64::from_le_bytes(bytes.try_into().map_err(|_| {
            format!("Failed to read {field_name} from header in section '{ABI_SECTION_NAME}'")
        })?))
    };

    let magic = read_u64(&section_data[0..FIELD_SIZE], "magic number")?;
    let version = read_u64(&section_data[FIELD_SIZE..FIELD_SIZE * 2], "version")?;
    let json_len = read_u64(
        &section_data[FIELD_SIZE * 2..ABI_HEADER_SIZE],
        "JSON length",
    )?;

    if magic != ABI_MAGIC {
        return Err(format!(
            "Invalid magic number in section '{ABI_SECTION_NAME}': got 0x{magic:016x}, expected 0x{ABI_MAGIC:016x}"
        ));
    }

    match version {
        v if v == ABI_VERSION => {}
        v if v > ABI_VERSION => {
            return Err(format!(
                "Unsupported ABI version in section '{ABI_SECTION_NAME}': binary uses version {v}, but this reader only supports up to version {ABI_VERSION}. Please update your tools."
            ));
        }
        v => {
            return Err(format!(
                "Invalid ABI version in section '{ABI_SECTION_NAME}': got version {v}, expected version {ABI_VERSION}"
            ));
        }
    }

    if json_len == 0 {
        return Err(format!(
            "JSON length cannot be zero in section '{ABI_SECTION_NAME}'"
        ));
    }

    let json_len_usize: usize = usize::try_from(json_len).map_err(|_| {
        format!("JSON length {json_len} does not fit in usize for section '{ABI_SECTION_NAME}'")
    })?;
    let available = section_data.len().saturating_sub(ABI_HEADER_SIZE);
    if json_len_usize > available {
        return Err(format!(
            "JSON length {json_len_usize} exceeds available data {available} bytes in section '{ABI_SECTION_NAME}'"
        ));
    }

    let json_end = ABI_HEADER_SIZE
        .checked_add(json_len_usize)
        .ok_or_else(|| format!("JSON end offset overflow in section '{ABI_SECTION_NAME}'"))?;
    if json_end > section_data.len() {
        return Err(format!(
            "Section '{ABI_SECTION_NAME}' too short to contain complete JSON data"
        ));
    }

    Ok(section_data[ABI_HEADER_SIZE..json_end].to_vec())
}

/// Reads embedded ABI data from a RISC-V ELF binary payload as a
/// strongly-typed [`Abi`]. Thin wrapper over
/// [`read_abi_json_bytes_from_riscv`] that decodes the canonical JSON
/// bytes into [`AbiContract`].
pub fn read_abi_json_from_riscv(payload: &[u8]) -> Result<Abi, String> {
    let json_bytes = read_abi_json_bytes_from_riscv(payload)?;
    let json_str = core::str::from_utf8(&json_bytes)
        .map_err(|e| format!("Invalid UTF-8 in JSON data for section '{ABI_SECTION_NAME}': {e}"))?;
    let abi_contract: AbiContract = serde_json::from_str(json_str).map_err(|e| {
        format!("Failed to deserialize ABI v1 from section '{ABI_SECTION_NAME}': {e}")
    })?;
    Ok(Abi::V1(abi_contract))
}

/// Error type for framed RISC-V artifact encoding/decoding operations.
#[derive(Debug, Error)]
pub enum RiscvCodeArtifactError {
    /// Failed to read contract bytes from disk.
    #[error("Failed to read contract file at {path}: {source}")]
    ContractFileRead {
        /// Path used for reading the contract binary.
        path: String,
        /// Underlying filesystem error.
        #[source]
        source: std::io::Error,
    },
    /// In-memory payload layout and written size did not match.
    #[error(
        "Frame payload size mismatch: expected {expected_size_in_bytes}, got {actual_size_in_bytes}"
    )]
    FramePayloadSizeMismatch {
        /// Expected payload length in bytes.
        expected_size_in_bytes: usize,
        /// Actual payload length in bytes.
        actual_size_in_bytes: usize,
    },
    /// Failed to decode fixed-size frame header.
    #[error("Failed to decode frame header")]
    FrameHeaderDecode,
    /// Header ELF length could not be represented as `usize`.
    #[error("ELF length does not fit in usize")]
    ElfLengthDoesNotFitInUsize {
        /// Conversion failure from u32 to usize.
        #[source]
        source: std::num::TryFromIntError,
    },
    /// Header payload length could not be represented as `usize`.
    #[error("Payload length does not fit in usize")]
    PayloadLengthDoesNotFitInUsize {
        /// Conversion failure from u32 to usize.
        #[source]
        source: std::num::TryFromIntError,
    },
    /// Header-declared ELF length does not fit in the frame payload.
    #[error("ELF length out of bounds")]
    ElfLengthOutOfBounds,
    /// Metadata start index computation failed due to underflow.
    #[error("Failed to compute metadata start offset")]
    MetadataStartOffsetOverflow,
    /// Failed to deserialize artifact name from metadata.
    #[error("Failed to deserialize artifact name: {source}")]
    ArtifactNameDeserialize {
        /// Underlying borsh decode error.
        #[source]
        source: borsh::io::Error,
    },
    /// Failed to deserialize entry-points metadata.
    #[error("Failed to deserialize entry points: {source}")]
    EntryPointsDeserialize {
        /// Underlying borsh decode error.
        #[source]
        source: borsh::io::Error,
    },
    /// Extra metadata bytes remained after successful decode.
    #[error("Trailing bytes after metadata decode: {trailing_bytes_count}")]
    TrailingMetadataBytes {
        /// Number of extra bytes after decoding expected metadata.
        trailing_bytes_count: usize,
    },
    /// Failed to serialize artifact name into metadata.
    #[error("Failed to serialize artifact name: {source}")]
    ArtifactNameSerialize {
        /// Underlying borsh encode error.
        #[source]
        source: borsh::io::Error,
    },
    /// Failed to serialize entry-points metadata.
    #[error("Failed to serialize entry points: {source}")]
    EntryPointsSerialize {
        /// Underlying borsh encode error.
        #[source]
        source: borsh::io::Error,
    },
    /// Failed to deserialize optional precomputed digest metadata.
    #[error("Failed to deserialize digest: {source}")]
    DigestDeserialize {
        /// Underlying borsh decode error.
        #[source]
        source: borsh::io::Error,
    },
    /// Failed to serialize optional precomputed digest metadata.
    #[error("Failed to serialize digest: {source}")]
    DigestSerialize {
        /// Underlying borsh encode error.
        #[source]
        source: borsh::io::Error,
    },
    /// ELF bytes length is too large to encode in wire header.
    #[error("ELF length exceeds u32: {elf_len_in_bytes}")]
    ElfLengthExceedsU32 {
        /// Original ELF byte length.
        elf_len_in_bytes: usize,
        /// Conversion failure from usize to u32.
        #[source]
        source: std::num::TryFromIntError,
    },
    /// Total payload bytes length is too large to encode in wire header.
    #[error("Payload length exceeds u32: {payload_size_in_bytes}")]
    PayloadLengthExceedsU32 {
        /// Original payload byte length.
        payload_size_in_bytes: usize,
        /// Conversion failure from usize to u32.
        #[source]
        source: std::num::TryFromIntError,
    },
    /// Overflow while adding payload size components.
    #[error("Overflow while {context}: {left_size_in_bytes} + {right_size_in_bytes}")]
    SizeAdditionOverflow {
        /// Textual context for the failed addition.
        context: String,
        /// Left operand in bytes.
        left_size_in_bytes: usize,
        /// Right operand in bytes.
        right_size_in_bytes: usize,
    },
}

/// Error type for ABI extraction from RISC-V code artifacts
#[derive(Debug, Error)]
pub enum AbiExtractionError {
    /// Failed to read and parse ABI section from the contract binary
    #[error("Failed to read ABI from contract bytes: {0}")]
    AbiReadError(String),
    /// No entry points found in the ABI methods
    #[error("No entry points found in ABI methods")]
    NoEntryPointsFound,
    /// Failed to build framed artifact from extracted ABI metadata.
    #[error(transparent)]
    ArtifactBuild(#[from] RiscvCodeArtifactError),
}

/// Typed 256-bit digest for a [`RiscvCodeArtifact`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, BorshSerialize, BorshDeserialize)]
pub struct RiscvCodeArtifactDigest([u8; 32]);

// Locked at 32 bytes (full SHA-256) - narrower digests admit feasible
// (~2^64) birthday collisions on the consensus-relevant code-cache key.
static_assertions::const_assert_eq!(size_of::<RiscvCodeArtifactDigest>(), 32);

impl RiscvCodeArtifactDigest {
    pub fn new(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    pub fn into_inner(self) -> [u8; 32] {
        self.0
    }
}

impl AsRef<[u8]> for RiscvCodeArtifactDigest {
    fn as_ref(&self) -> &[u8] {
        self.0.as_ref()
    }
}

impl From<[u8; 32]> for RiscvCodeArtifactDigest {
    fn from(bytes: [u8; 32]) -> Self {
        Self::new(bytes)
    }
}

impl From<RiscvCodeArtifactDigest> for [u8; 32] {
    fn from(digest: RiscvCodeArtifactDigest) -> Self {
        digest.into_inner()
    }
}

#[derive(Clone, Copy, Debug, FromBytes, IntoBytes, KnownLayout, Immutable, Unaligned)]
#[repr(C, packed)]
struct ArtifactWireHeader {
    payload_size_in_bytes: U32<LittleEndian>,
    elf_len_in_bytes: U32<LittleEndian>,
}

#[derive(FromBytes, IntoBytes, KnownLayout, Immutable, Unaligned)]
#[repr(C, packed)]
struct ArtifactWirePrefix {
    header: ArtifactWireHeader,
    elf_bytes: [u8],
}

/// RISC-V artifact optimized for value-handle custom wire encoding.
///
/// `frame` stores the canonical payload layout:
/// `[payload_size_in_bytes: u32 LE][elf_len_in_bytes: u32 LE][elf_bytes][metadata_tail]`
/// where `metadata_tail = borsh(name) || borsh(entry_points) || borsh(digest)`.
///
/// `elf_bytes` is a shifted zero-copy view inside `frame` and points to the ELF bytes segment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RiscvCodeArtifact {
    frame: Bytes,
    /// Shifted view into `frame` for ELF bytes.
    elf_bytes: Bytes,
    /// Contract or artifact name.
    name: Arc<String>,
    /// Entry-point metadata.
    entry_points: Arc<BTreeMap<String, EntryPointConfiguration>>,
    /// Optional transpilation digest (server-computed).
    digest: Option<RiscvCodeArtifactDigest>,
}

// we serialize the frame directly, as it carries the inner metadata and elf bytes.
impl BorshSerialize for RiscvCodeArtifact {
    fn serialize<W: BorshWrite>(&self, writer: &mut W) -> borsh::io::Result<()> {
        serialize_wire_payload_into_writer(self, writer)
    }
}

// we deserialize the frame directly then reconstruct the other fields from it.
impl BorshDeserialize for RiscvCodeArtifact {
    fn deserialize_reader<R: BorshRead>(reader: &mut R) -> borsh::io::Result<Self> {
        deserialize_wire_payload_from_reader(reader)
    }
}

impl GenSafeSerialize for RiscvCodeArtifact {}

impl RiscvCodeArtifact {
    /// Computes a deterministic 256-bit digest from ELF bytes and entry-point metadata.
    ///
    /// This is a pure function and does not mutate the artifact.
    /// Use [`Self::populate_digest`] to write the computed value back into the artifact.
    pub fn compute_digest(
        bytes: &[u8],
        entry_points: &BTreeMap<String, EntryPointConfiguration>,
    ) -> RiscvCodeArtifactDigest {
        let mut hasher = Sha256::new();
        hasher.update((bytes.len() as u64).to_le_bytes());
        hasher.update(bytes);
        let mut sorted_entry_points: Vec<(&String, &EntryPointConfiguration)> =
            entry_points.iter().collect();
        sorted_entry_points.sort_unstable_by_key(|(name, _)| name.as_str());
        hasher.update((sorted_entry_points.len() as u64).to_le_bytes());
        for (name, config) in sorted_entry_points {
            let name_bytes = name.as_bytes();
            hasher.update((name_bytes.len() as u64).to_le_bytes());
            hasher.update(name_bytes);
            config.hash_digest(&mut hasher);
        }
        RiscvCodeArtifactDigest::new(hasher.finalize().into())
    }

    pub fn digest(&self) -> Option<RiscvCodeArtifactDigest> {
        self.digest
    }

    /// Computes and stores digest in the artifact metadata/frame.
    ///
    /// Use this before serialization in any path that persists or sends artifacts.
    pub fn populate_digest(&mut self) -> Result<RiscvCodeArtifactDigest, RiscvCodeArtifactError> {
        let digest = Self::compute_digest(self.elf_bytes.as_ref(), self.entry_points.as_ref());
        self.rebuild_with_digest(Some(digest))?;
        Ok(digest)
    }

    /// Validates existing digest; if missing, computes and stores it.
    ///
    /// Returns `Ok(true)` for valid existing digest or successful population.
    /// Returns `Ok(false)` only when a digest is present but mismatched.
    pub fn validate_or_populate_digest(&mut self) -> Result<bool, RiscvCodeArtifactError> {
        let computed_digest =
            Self::compute_digest(self.elf_bytes.as_ref(), self.entry_points.as_ref());
        match self.digest {
            Some(existing_digest) => Ok(existing_digest == computed_digest),
            None => {
                self.rebuild_with_digest(Some(computed_digest))?;
                Ok(true)
            }
        }
    }

    fn rebuild_with_digest(
        &mut self,
        digest: Option<RiscvCodeArtifactDigest>,
    ) -> Result<(), RiscvCodeArtifactError> {
        let updated = Self::from_elf_and_metadata_with_digest(
            self.name().to_string(),
            self.elf_bytes.clone(),
            self.entry_points().clone(),
            digest,
        )?;
        *self = updated;
        Ok(())
    }

    /// Creates a new code artifact with multiple entry points by reading from a file path.
    ///
    /// Available only for tests and test helpers (`cfg(any(test, feature = "test-utils"))`).
    ///
    /// # Errors
    ///
    /// Returns an error if the file cannot be read or if frame construction fails.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn new_with_multiple_entry_points<I>(
        name: String,
        path: &str,
        entry_points: I,
    ) -> Result<Self, RiscvCodeArtifactError>
    where
        I: IntoIterator<Item = (String, EntryPointConfiguration)>,
    {
        #[expect(clippy::disallowed_methods)]
        let bytes =
            std::fs::read(path).map_err(|source| RiscvCodeArtifactError::ContractFileRead {
                path: path.to_owned(),
                source,
            })?;
        Self::from_bytes(name, bytes, entry_points)
    }

    /// Creates a new code artifact directly from bytes.
    ///
    /// # Errors
    ///
    /// Returns an error if frame construction fails.
    pub fn from_bytes<I>(
        name: String,
        bytes: Vec<u8>,
        entry_points: I,
    ) -> Result<Self, RiscvCodeArtifactError>
    where
        I: IntoIterator<Item = (String, EntryPointConfiguration)>,
    {
        let resolved_entry_points: BTreeMap<String, EntryPointConfiguration> =
            entry_points.into_iter().collect();
        Self::from_elf_and_metadata(name, Bytes::from(bytes), resolved_entry_points)
    }

    /// Creates a new code artifact from bytes and extracts entry points from the ABI section.
    /// Entry points will have their access modifiers populated from the ABI.
    pub fn new_with_abi(bytes: Vec<u8>) -> Result<Self, AbiExtractionError> {
        let abi = read_abi_json_from_riscv(&bytes).map_err(AbiExtractionError::AbiReadError)?;
        let entry_points: BTreeMap<String, EntryPointConfiguration> = abi
            .entry_points_with_access_modifiers()
            .into_iter()
            .collect();
        if entry_points.is_empty() {
            return Err(AbiExtractionError::NoEntryPointsFound);
        }

        Self::from_elf_and_metadata(abi.contract_name(), Bytes::from(bytes), entry_points)
            .map_err(AbiExtractionError::from)
    }

    /// Creates a framed artifact from ELF bytes and owned metadata.
    /// Prefer this constructor when ELF is already available as `Bytes`;
    /// use `from_bytes` as the convenience wrapper for `Vec<u8>`.
    ///
    /// # Errors
    ///
    /// Returns an error if metadata serialization fails or payload size computations overflow.
    pub fn from_elf_and_metadata(
        name: String,
        elf_bytes: Bytes,
        entry_points: BTreeMap<String, EntryPointConfiguration>,
    ) -> Result<Self, RiscvCodeArtifactError> {
        Self::from_elf_and_metadata_with_digest(name, elf_bytes, entry_points, None)
    }

    fn from_elf_and_metadata_with_digest(
        name: String,
        elf_bytes: Bytes,
        entry_points: BTreeMap<String, EntryPointConfiguration>,
        digest: Option<RiscvCodeArtifactDigest>,
    ) -> Result<Self, RiscvCodeArtifactError> {
        let metadata_bytes =
            serialize_metadata_into_growable_buffer(&name, &entry_points, &digest)?;
        let payload_layout = calculate_wire_payload_layout(elf_bytes.len(), metadata_bytes.len())?;
        let payload_size_in_bytes_as_u32 = u32::try_from(payload_layout.payload_size_in_bytes)
            .map_err(|source| RiscvCodeArtifactError::PayloadLengthExceedsU32 {
                payload_size_in_bytes: payload_layout.payload_size_in_bytes,
                source,
            })?;
        // Build the frame with an extensible buffer; final size is computed from payload layout.
        let mut frame_bytes = Vec::with_capacity(payload_layout.payload_size_in_bytes);
        // layout is [payload_size_in_bytes_as_u32: u32 LE][elf_len_in_bytes_as_u32: u32 LE][elf_bytes][metadata_tail]
        // where metadata_tail = borsh(name) || borsh(entry_points)
        frame_bytes.extend_from_slice(&payload_size_in_bytes_as_u32.to_le_bytes());
        frame_bytes.extend_from_slice(&payload_layout.elf_len_in_bytes_as_u32.to_le_bytes());
        frame_bytes.extend_from_slice(elf_bytes.as_ref());
        frame_bytes.extend_from_slice(&metadata_bytes);
        if frame_bytes.len() != payload_layout.payload_size_in_bytes {
            return Err(RiscvCodeArtifactError::FramePayloadSizeMismatch {
                expected_size_in_bytes: payload_layout.payload_size_in_bytes,
                actual_size_in_bytes: frame_bytes.len(),
            });
        }

        let frame = Bytes::from(frame_bytes);
        let elf_bytes_view =
            frame.slice(FRAME_HEADER_SIZE_IN_BYTES..payload_layout.elf_end_offset_in_bytes);
        let name_arc = Arc::new(name);
        let entry_points_arc = Arc::new(entry_points);
        Ok(Self {
            frame,
            elf_bytes: elf_bytes_view,
            name: name_arc,
            entry_points: entry_points_arc,
            digest,
        })
    }

    /// Decodes an artifact from an owned frame buffer.
    ///
    /// # Errors
    ///
    /// Returns an error when frame boundaries are invalid or metadata decoding fails.
    ///
    /// This method performs eager materialization: metadata is fully validated and
    /// deserialized before returning.
    pub fn from_frame_bytes(frame: Bytes) -> Result<Self, RiscvCodeArtifactError> {
        decode_wire_payload_from_frame(frame)
    }

    /// Decodes an artifact from an owned frame vector.
    ///
    /// # Errors
    ///
    /// Returns an error when frame boundaries are invalid or metadata decoding fails.
    ///
    /// This method performs eager materialization: metadata is fully validated and
    /// deserialized before returning.
    pub fn from_frame_vec(frame: Vec<u8>) -> Result<Self, RiscvCodeArtifactError> {
        Self::from_frame_bytes(Bytes::from(frame))
    }

    /// Returns the ELF bytes view.
    pub fn elf_bytes(&self) -> &Bytes {
        &self.elf_bytes
    }

    /// Returns the artifact name.
    pub fn name(&self) -> &str {
        self.name.as_str()
    }

    /// Returns read-only access to entry-point metadata.
    pub fn entry_points(&self) -> &BTreeMap<String, EntryPointConfiguration> {
        self.entry_points.as_ref()
    }

    /// Returns the exact custom wire payload size in bytes.
    pub fn wire_payload_size(&self) -> Result<usize, RiscvCodeArtifactError> {
        Ok(self.frame.len())
    }

    /// Serializes the custom wire payload into a caller-provided buffer.
    ///
    /// # Errors
    ///
    /// Returns an error if the destination buffer is smaller than the payload.
    pub fn wire_serialize_payload_into(
        &self,
        dst: &mut [u8],
    ) -> Result<usize, RiscvCodeArtifactError> {
        let payload_size_in_bytes = self.frame.len();
        if dst.len() < payload_size_in_bytes {
            return Err(RiscvCodeArtifactError::FramePayloadSizeMismatch {
                expected_size_in_bytes: payload_size_in_bytes,
                actual_size_in_bytes: dst.len(),
            });
        }
        dst[..payload_size_in_bytes].copy_from_slice(self.frame.as_ref());
        Ok(payload_size_in_bytes)
    }

    /// Allocates and serializes the custom wire payload.
    pub fn wire_allocate_and_serialize_payload(&self) -> Result<Bytes, RiscvCodeArtifactError> {
        Ok(self.frame.clone())
    }

    /// Decodes from a custom wire payload slice.
    ///
    /// # Errors
    ///
    /// Returns an error when payload boundaries are invalid or metadata decoding fails.
    pub fn wire_deserialize_payload_from_slice(src: &[u8]) -> Result<Self, RiscvCodeArtifactError> {
        // We intentionally decode eagerly here: malformed metadata fails at deserialize-time.
        Self::from_frame_bytes(Bytes::copy_from_slice(src))
    }

    /// Decodes from an owned custom wire payload vector.
    ///
    /// # Errors
    ///
    /// Returns an error when payload boundaries are invalid or metadata decoding fails.
    pub fn wire_deserialize_payload_from_vec(src: Vec<u8>) -> Result<Self, RiscvCodeArtifactError> {
        // We intentionally decode eagerly here: malformed metadata fails at deserialize-time.
        Self::from_frame_vec(src)
    }
}

impl HashDigest for RiscvCodeArtifact {
    fn hash_digest<D: digest::Digest>(&self, state: &mut D) {
        state.update(self.frame.as_ref());
    }
}

fn decode_wire_payload_from_frame(
    frame: Bytes,
) -> Result<RiscvCodeArtifact, RiscvCodeArtifactError> {
    let (wire_header, _) = ArtifactWireHeader::ref_from_prefix(frame.as_ref())
        .map_err(|_| RiscvCodeArtifactError::FrameHeaderDecode)?;

    let payload_size_in_bytes = usize::try_from(wire_header.payload_size_in_bytes.get())
        .map_err(|source| RiscvCodeArtifactError::PayloadLengthDoesNotFitInUsize { source })?;
    if frame.len() != payload_size_in_bytes {
        return Err(RiscvCodeArtifactError::FramePayloadSizeMismatch {
            expected_size_in_bytes: payload_size_in_bytes,
            actual_size_in_bytes: frame.len(),
        });
    }
    let elf_len_in_bytes = usize::try_from(wire_header.elf_len_in_bytes.get())
        .map_err(|source| RiscvCodeArtifactError::ElfLengthDoesNotFitInUsize { source })?;

    let (_, mut metadata_tail) =
        ArtifactWirePrefix::ref_from_prefix_with_elems(frame.as_ref(), elf_len_in_bytes)
            .map_err(|_| RiscvCodeArtifactError::ElfLengthOutOfBounds)?;

    let metadata_start_offset = frame
        .len()
        .checked_sub(metadata_tail.len())
        .ok_or(RiscvCodeArtifactError::MetadataStartOffsetOverflow)?;
    let bytes = frame.slice(FRAME_HEADER_SIZE_IN_BYTES..metadata_start_offset);
    let name = String::deserialize_reader(&mut metadata_tail)
        .map_err(|source| RiscvCodeArtifactError::ArtifactNameDeserialize { source })?;
    let entry_points =
        BTreeMap::<String, EntryPointConfiguration>::deserialize_reader(&mut metadata_tail)
            .map_err(|source| RiscvCodeArtifactError::EntryPointsDeserialize { source })?;
    let digest = if metadata_tail.is_empty() {
        None
    } else {
        Option::<RiscvCodeArtifactDigest>::deserialize_reader(&mut metadata_tail)
            .map_err(|source| RiscvCodeArtifactError::DigestDeserialize { source })?
    };

    if !metadata_tail.is_empty() {
        return Err(RiscvCodeArtifactError::TrailingMetadataBytes {
            trailing_bytes_count: metadata_tail.len(),
        });
    }

    Ok(RiscvCodeArtifact {
        frame,
        elf_bytes: bytes,
        name: Arc::new(name),
        entry_points: Arc::new(entry_points),
        digest,
    })
}

fn invalid_borsh_data_error(message: impl Into<String>) -> BorshIoError {
    BorshIoError::new(BorshIoErrorKind::InvalidData, message.into())
}

fn serialize_wire_payload_into_writer<W: BorshWrite>(
    artifact: &RiscvCodeArtifact,
    writer: &mut W,
) -> borsh::io::Result<()> {
    writer.write_all(artifact.frame.as_ref())
}

fn deserialize_wire_payload_from_reader<R: BorshRead>(
    reader: &mut R,
) -> borsh::io::Result<RiscvCodeArtifact> {
    let mut frame_bytes = Vec::with_capacity(FRAME_DESERIALIZE_INITIAL_CAPACITY_IN_BYTES);
    {
        let mut header_reader = reader.take(FRAME_HEADER_SIZE_IN_BYTES as u64);
        header_reader
            .read_to_end(&mut frame_bytes)
            .map_err(|source| {
                invalid_borsh_data_error(format!(
                    "Failed to read framed RISC-V artifact header bytes: {source}"
                ))
            })?;
    }
    let (wire_header, _) =
        ArtifactWireHeader::ref_from_prefix(frame_bytes.as_slice()).map_err(|_| {
            invalid_borsh_data_error("Failed to decode framed RISC-V artifact header bytes")
        })?;
    let payload_size_in_bytes =
        usize::try_from(wire_header.payload_size_in_bytes.get()).map_err(|source| {
            invalid_borsh_data_error(format!(
                "Payload length from framed RISC-V artifact header does not fit usize: {source}"
            ))
        })?;
    let payload_bytes_to_read = payload_size_in_bytes.saturating_sub(frame_bytes.len());
    {
        let mut payload_reader = reader.take(payload_bytes_to_read as u64);
        payload_reader
            .read_to_end(&mut frame_bytes)
            .map_err(|source| {
                invalid_borsh_data_error(format!(
                    "Failed to read framed RISC-V artifact payload bytes: {source}"
                ))
            })?;
    }
    decode_wire_payload_from_frame(Bytes::from(frame_bytes)).map_err(|error| {
        invalid_borsh_data_error(format!(
            "Failed to decode framed RISC-V artifact from wire frame: {error}"
        ))
    })
}

fn serialize_metadata_into_growable_buffer(
    name: &str,
    entry_points: &BTreeMap<String, EntryPointConfiguration>,
    digest: &Option<RiscvCodeArtifactDigest>,
) -> Result<Vec<u8>, RiscvCodeArtifactError> {
    let mut metadata_bytes = Vec::new();
    name.serialize(&mut metadata_bytes)
        .map_err(|source| RiscvCodeArtifactError::ArtifactNameSerialize { source })?;
    entry_points
        .serialize(&mut metadata_bytes)
        .map_err(|source| RiscvCodeArtifactError::EntryPointsSerialize { source })?;
    digest
        .serialize(&mut metadata_bytes)
        .map_err(|source| RiscvCodeArtifactError::DigestSerialize { source })?;
    Ok(metadata_bytes)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct WirePayloadLayout {
    elf_len_in_bytes_as_u32: u32,
    elf_end_offset_in_bytes: usize,
    payload_size_in_bytes: usize,
}

fn calculate_wire_payload_layout(
    elf_len_in_bytes: usize,
    metadata_len_in_bytes: usize,
) -> Result<WirePayloadLayout, RiscvCodeArtifactError> {
    let elf_len_in_bytes_as_u32 = u32::try_from(elf_len_in_bytes).map_err(|source| {
        RiscvCodeArtifactError::ElfLengthExceedsU32 {
            elf_len_in_bytes,
            source,
        }
    })?;
    let elf_end_offset_in_bytes = checked_add_size(
        FRAME_HEADER_SIZE_IN_BYTES,
        elf_len_in_bytes,
        "adding ELF bytes length to frame header",
    )?;
    let payload_size_in_bytes = checked_add_size(
        elf_end_offset_in_bytes,
        metadata_len_in_bytes,
        "adding metadata size to payload size",
    )?;
    Ok(WirePayloadLayout {
        elf_len_in_bytes_as_u32,
        elf_end_offset_in_bytes,
        payload_size_in_bytes,
    })
}

fn checked_add_size(
    left_size_in_bytes: usize,
    right_size_in_bytes: usize,
    context: &str,
) -> Result<usize, RiscvCodeArtifactError> {
    left_size_in_bytes
        .checked_add(right_size_in_bytes)
        .ok_or_else(|| RiscvCodeArtifactError::SizeAdditionOverflow {
            context: context.to_owned(),
            left_size_in_bytes,
            right_size_in_bytes,
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use gen_contract_metadata::abi::abi_v1::GasLimit;
    use gen_contract_metadata::access_modifiers::AccessModifier;
    use gen_contract_metadata::entry_point_configuration::GasConfiguration;

    #[derive(Debug, Clone, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
    struct ArtifactBundle {
        artifacts: Vec<RiscvCodeArtifact>,
        marker: u32,
    }

    fn sample_entry_points() -> BTreeMap<String, EntryPointConfiguration> {
        let mut entry_points = BTreeMap::new();
        entry_points.insert(
            "mint".to_string(),
            EntryPointConfiguration::builder()
                .access_modifier(AccessModifier::Public)
                .gas_config(GasConfiguration::new(
                    Some(GasLimit::new(10)),
                    Some(GasLimit::new(100)),
                ))
                .is_async(false)
                .build(),
        );
        entry_points.insert(
            "balance_of".to_string(),
            EntryPointConfiguration::builder()
                .access_modifier(AccessModifier::View)
                .gas_config(GasConfiguration::new(None, None))
                .is_async(false)
                .build(),
        );
        entry_points
    }

    fn sample_artifact() -> RiscvCodeArtifact {
        let bytes = Bytes::from(vec![1, 2, 3, 4, 5, 6, 7, 8]);
        RiscvCodeArtifact::from_elf_and_metadata("token".to_string(), bytes, sample_entry_points())
            .expect("sample artifact should build")
    }

    fn serialize_payload(artifact: &RiscvCodeArtifact) -> Vec<u8> {
        let expected_size = artifact
            .wire_payload_size()
            .expect("wire payload size should compute");
        let mut payload = vec![0u8; expected_size];
        let written_size = artifact
            .wire_serialize_payload_into(&mut payload)
            .expect("wire payload serialization should succeed");
        assert_eq!(written_size, expected_size);
        payload
    }

    fn increment_elf_len_header_by_one(payload: &mut [u8]) {
        let elf_len_field_start = size_of::<u32>();
        let elf_len_field_end = elf_len_field_start
            .checked_add(size_of::<u32>())
            .expect("elf length field end should not overflow");
        let elf_len_field_range = elf_len_field_start..elf_len_field_end;
        let current_elf_len_in_bytes = u32::from_le_bytes(
            payload[elf_len_field_range.clone()]
                .try_into()
                .expect("payload has complete ELF length field"),
        );
        let incremented_elf_len_in_bytes = current_elf_len_in_bytes
            .checked_add(1)
            .expect("elf length + 1 should fit into u32");
        payload[elf_len_field_range].copy_from_slice(&incremented_elf_len_in_bytes.to_le_bytes());
    }

    fn set_payload_len_in_header(payload: &mut [u8], declared_payload_len_in_bytes: u32) {
        payload[0..size_of::<u32>()].copy_from_slice(&declared_payload_len_in_bytes.to_le_bytes());
    }

    #[test]
    fn wire_roundtrip_keeps_fields() {
        let artifact = sample_artifact();
        let mut payload = vec![0u8; artifact.wire_payload_size().expect("size")];
        let written_size = artifact
            .wire_serialize_payload_into(&mut payload)
            .expect("serialize");
        assert_eq!(written_size, payload.len());

        let decoded =
            RiscvCodeArtifact::wire_deserialize_payload_from_slice(&payload).expect("deserialize");
        assert_eq!(decoded.name(), artifact.name());
        assert_eq!(decoded.elf_bytes(), artifact.elf_bytes());
        assert_eq!(decoded.entry_points(), artifact.entry_points());
    }

    #[test]
    fn from_bytes_roundtrip_via_frame_bytes_keeps_name_entry_points_and_elf() {
        let expected_name = "roundtrip_contract".to_string();
        let expected_elf_bytes = vec![9, 7, 5, 3, 1, 0];
        let expected_entry_points = sample_entry_points();

        let artifact = RiscvCodeArtifact::from_bytes(
            expected_name.clone(),
            expected_elf_bytes.clone(),
            expected_entry_points.clone(),
        )
        .expect("artifact from bytes should build");
        let frame_bytes = artifact
            .wire_allocate_and_serialize_payload()
            .expect("frame serialization should succeed");

        let decoded_from_frame_bytes = RiscvCodeArtifact::from_frame_bytes(frame_bytes.clone())
            .expect("decode from frame bytes should succeed");
        assert_eq!(decoded_from_frame_bytes.name(), expected_name);
        assert_eq!(
            decoded_from_frame_bytes.entry_points(),
            &expected_entry_points
        );
        assert_eq!(
            decoded_from_frame_bytes.elf_bytes().as_ref(),
            expected_elf_bytes.as_slice()
        );

        let decoded_from_frame_vec = RiscvCodeArtifact::from_frame_vec(frame_bytes.to_vec())
            .expect("decode from frame vec should succeed");
        assert_eq!(decoded_from_frame_vec.name(), expected_name);
        assert_eq!(
            decoded_from_frame_vec.entry_points(),
            &expected_entry_points
        );
        assert_eq!(
            decoded_from_frame_vec.elf_bytes().as_ref(),
            expected_elf_bytes.as_slice()
        );
    }

    #[test]
    fn wire_rejects_elf_len_oob() {
        let artifact = sample_artifact();
        let mut payload = serialize_payload(&artifact);
        let declared_len = u32::try_from(payload.len())
            .expect("payload length fits u32")
            .checked_add(1)
            .expect("payload length + 1 fits u32");
        let elf_len_field_start = size_of::<u32>();
        let elf_len_field_end = elf_len_field_start
            .checked_add(size_of::<u32>())
            .expect("elf length field end should not overflow");
        payload[elf_len_field_start..elf_len_field_end]
            .copy_from_slice(&declared_len.to_le_bytes());

        let decode_result = RiscvCodeArtifact::wire_deserialize_payload_from_slice(&payload);
        assert!(decode_result.is_err());
    }

    #[test]
    fn wire_rejects_payload_len_header_smaller_than_actual_payload() {
        let artifact = sample_artifact();
        let mut payload = serialize_payload(&artifact);
        let declared_payload_len_in_bytes = u32::try_from(payload.len())
            .expect("payload length fits u32")
            .saturating_sub(1);
        set_payload_len_in_header(&mut payload, declared_payload_len_in_bytes);

        let decode_result = RiscvCodeArtifact::wire_deserialize_payload_from_slice(&payload);
        assert!(decode_result.is_err());
    }

    #[test]
    fn wire_rejects_payload_len_header_larger_than_actual_payload() {
        let artifact = sample_artifact();
        let mut payload = serialize_payload(&artifact);
        let declared_payload_len_in_bytes = u32::try_from(payload.len())
            .expect("payload length fits u32")
            .checked_add(1)
            .expect("payload length + 1 fits u32");
        set_payload_len_in_header(&mut payload, declared_payload_len_in_bytes);

        let decode_result = RiscvCodeArtifact::wire_deserialize_payload_from_slice(&payload);
        assert!(decode_result.is_err());
    }

    #[test]
    fn wire_rejects_elf_len_header_incremented_by_one() {
        let artifact = sample_artifact();
        let mut payload = serialize_payload(&artifact);
        increment_elf_len_header_by_one(&mut payload);

        let decode_result = RiscvCodeArtifact::wire_deserialize_payload_from_slice(&payload);
        assert!(decode_result.is_err());
    }

    #[test]
    fn from_frame_rejects_elf_len_header_incremented_by_one() {
        let artifact = sample_artifact();
        let mut payload = serialize_payload(&artifact);
        increment_elf_len_header_by_one(&mut payload);

        let decode_from_frame_bytes_result =
            RiscvCodeArtifact::from_frame_bytes(Bytes::from(payload.clone()));
        assert!(decode_from_frame_bytes_result.is_err());

        let decode_from_frame_vec_result = RiscvCodeArtifact::from_frame_vec(payload);
        assert!(decode_from_frame_vec_result.is_err());
    }

    #[test]
    fn wire_rejects_truncated_header() {
        let decode_result = RiscvCodeArtifact::wire_deserialize_payload_from_slice(&[0, 0, 0]);
        assert!(decode_result.is_err());
    }

    #[test]
    fn wire_rejects_truncated_tail() {
        let artifact = sample_artifact();
        let mut payload = serialize_payload(&artifact);
        let _ = payload.pop();

        let decode_result = RiscvCodeArtifact::wire_deserialize_payload_from_slice(&payload);
        assert!(decode_result.is_err());
    }

    #[test]
    fn wire_rejects_missing_metadata_with_valid_elf_prefix() {
        let artifact = sample_artifact();
        let mut payload = serialize_payload(&artifact);
        let elf_len_field_start = size_of::<u32>();
        let elf_len_field_end = elf_len_field_start
            .checked_add(size_of::<u32>())
            .expect("elf length field end should not overflow");
        let declared_elf_len_in_bytes = u32::from_le_bytes(
            payload[elf_len_field_start..elf_len_field_end]
                .try_into()
                .expect("payload has complete ELF length field"),
        );
        let metadata_start_offset_in_bytes = FRAME_HEADER_SIZE_IN_BYTES
            .checked_add(usize::try_from(declared_elf_len_in_bytes).expect("u32 fits in usize"))
            .expect("metadata start offset should not overflow");
        payload.truncate(metadata_start_offset_in_bytes);

        let decode_result = RiscvCodeArtifact::wire_deserialize_payload_from_slice(&payload);
        assert!(decode_result.is_err());
    }

    #[test]
    fn wire_rejects_trailing_garbage() {
        let artifact = sample_artifact();
        let mut payload = serialize_payload(&artifact);
        payload.push(0xAB);

        let decode_result = RiscvCodeArtifact::wire_deserialize_payload_from_slice(&payload);
        assert!(decode_result.is_err());
    }

    #[test]
    fn elf_bytes_view_points_inside_frame() {
        let artifact = sample_artifact();
        let frame_ptr = artifact.frame.as_ptr() as usize;
        let frame_end_ptr = frame_ptr
            .checked_add(artifact.frame.len())
            .expect("frame end pointer should not overflow");
        let elf_ptr = artifact.elf_bytes().as_ptr() as usize;
        let elf_end_ptr = elf_ptr
            .checked_add(artifact.elf_bytes().len())
            .expect("elf end pointer should not overflow");

        assert!(elf_ptr >= frame_ptr);
        assert!(elf_end_ptr <= frame_end_ptr);
    }

    #[test]
    fn elf_view_matches_original_bytes() {
        let original_elf = Bytes::from(vec![9, 8, 7, 6, 5, 4]);
        let artifact = RiscvCodeArtifact::from_elf_and_metadata(
            "match".to_string(),
            original_elf.clone(),
            sample_entry_points(),
        )
        .expect("artifact should build");
        assert_eq!(artifact.elf_bytes(), &original_elf);
    }

    #[test]
    fn wire_payload_size_matches_written_bytes() {
        let artifact = sample_artifact();
        let expected_size = artifact.wire_payload_size().expect("size should compute");
        let mut payload = vec![0u8; expected_size];
        let written_size = artifact
            .wire_serialize_payload_into(&mut payload)
            .expect("serialization should succeed");
        assert_eq!(written_size, expected_size);
    }

    #[test]
    fn constructed_frame_len_matches_calculated_layout() {
        let name = "token".to_string();
        let elf_bytes = Bytes::from(vec![7, 6, 5, 4, 3, 2, 1]);
        let entry_points = sample_entry_points();
        let metadata_bytes = serialize_metadata_into_growable_buffer(&name, &entry_points, &None)
            .expect("metadata serialization should succeed");
        let expected_layout = calculate_wire_payload_layout(elf_bytes.len(), metadata_bytes.len())
            .expect("payload layout should compute");

        let artifact = RiscvCodeArtifact::from_elf_and_metadata(name, elf_bytes, entry_points)
            .expect("artifact should build");
        assert_eq!(artifact.frame.len(), expected_layout.payload_size_in_bytes);
    }

    #[test]
    fn wire_decode_rejects_invalid_payload() {
        let decode_result = RiscvCodeArtifact::wire_deserialize_payload_from_slice(&[
            0xFF, 0xFF, 0xFF, 0xFF, 1, 2, 3,
        ]);
        assert!(decode_result.is_err());
    }

    #[test]
    fn borsh_roundtrip_keeps_fields() {
        let artifact = sample_artifact();
        let borsh_payload = borsh::to_vec(&artifact).expect("borsh serialization should succeed");
        let decoded: RiscvCodeArtifact =
            borsh::from_slice(&borsh_payload).expect("borsh deserialization should succeed");
        assert_eq!(decoded, artifact);
    }

    #[test]
    fn borsh_roundtrip_grows_reader_buffer_when_payload_exceeds_initial_capacity() {
        let large_elf_size_in_bytes = FRAME_DESERIALIZE_INITIAL_CAPACITY_IN_BYTES
            .checked_mul(2)
            .expect("capacity * 2 should not overflow");
        let large_artifact = RiscvCodeArtifact::from_elf_and_metadata(
            "large".to_string(),
            Bytes::from(vec![7u8; large_elf_size_in_bytes]),
            sample_entry_points(),
        )
        .expect("large sample artifact should build");
        let borsh_payload =
            borsh::to_vec(&large_artifact).expect("borsh serialization should succeed");
        assert!(borsh_payload.len() > FRAME_DESERIALIZE_INITIAL_CAPACITY_IN_BYTES);
        let decoded: RiscvCodeArtifact =
            borsh::from_slice(&borsh_payload).expect("borsh deserialization should succeed");
        assert_eq!(decoded, large_artifact);
    }

    #[test]
    fn borsh_payload_matches_canonical_frame_payload() {
        let artifact = sample_artifact();
        let borsh_payload = borsh::to_vec(&artifact).expect("borsh serialization should succeed");
        let wire_payload = serialize_payload(&artifact);
        assert_eq!(borsh_payload, wire_payload);
    }

    #[test]
    fn borsh_encoding_is_composable_in_outer_structures() {
        let artifact = sample_artifact();
        let tagged_payload = borsh::to_vec(&(artifact.clone(), 7u32))
            .expect("borsh tuple serialization should succeed");
        let (decoded_artifact, decoded_tag): (RiscvCodeArtifact, u32) =
            borsh::from_slice(&tagged_payload).expect("borsh tuple decode should succeed");
        assert_eq!(decoded_artifact, artifact);
        assert_eq!(decoded_tag, 7);
    }

    #[test]
    /// check compatibility inside a borsh serialization with a bigger reader
    fn borsh_wrapper_struct_with_vec_roundtrip_keeps_artifacts() {
        let first_artifact = sample_artifact();
        let second_artifact = RiscvCodeArtifact::from_elf_and_metadata(
            "bundle-2".to_string(),
            Bytes::from(vec![9, 9, 9, 9]),
            sample_entry_points(),
        )
        .expect("second sample artifact should build");
        let bundle = ArtifactBundle {
            artifacts: vec![first_artifact.clone(), second_artifact.clone()],
            marker: 77,
        };
        let encoded = borsh::to_vec(&bundle).expect("borsh wrapper struct serialization");
        let decoded: ArtifactBundle =
            borsh::from_slice(&encoded).expect("borsh wrapper struct deserialization");
        assert_eq!(decoded, bundle);
    }

    #[test]
    fn digest_is_none_on_creation() {
        let artifact = sample_artifact();
        assert_eq!(artifact.digest(), None);
    }

    #[test]
    fn populate_digest_populates_expected_value() {
        let mut artifact = sample_artifact();
        artifact
            .populate_digest()
            .expect("digest should be populated");
        let expected_digest = RiscvCodeArtifact::compute_digest(
            artifact.elf_bytes().as_ref(),
            artifact.entry_points(),
        );
        assert_eq!(artifact.digest(), Some(expected_digest));
    }
}
