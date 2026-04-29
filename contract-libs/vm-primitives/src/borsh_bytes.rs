//! Borsh-aware byte buffer type backed by `bytes::Bytes`.

#[cfg(not(feature = "std"))]
use alloc::vec::Vec;
use borsh::{BorshDeserialize, BorshSerialize};
use bytes::Bytes;
use core::ops::{Deref, DerefMut};
use thiserror::Error;

const BORSH_BYTES_LEN_HEADER_SIZE_IN_BYTES: usize = size_of::<u32>();

/// Errors raised while decoding a `BorshBytes` value from canonical Borsh bytes
/// backed by `Bytes`.
#[derive(Debug, Error)]
pub enum BorshBytesWireError {
    #[error("Failed to decode BorshBytes Borsh wire header")]
    HeaderDecode,
    #[error("BorshBytes length does not fit into usize")]
    LengthDoesNotFitInUsize,
    #[error("BorshBytes payload length exceeds the available frame bytes")]
    PayloadLengthOutOfBounds,
    #[error("BorshBytes payload end offset overflowed")]
    PayloadEndOffsetOverflow,
    #[error("BorshBytes Borsh frame contains {trailing_bytes} trailing bytes")]
    TrailingBytes { trailing_bytes: usize },
}

/// Borsh-aware wrapper around `bytes::Bytes`.
///
/// This preserves the standard Borsh `Vec<u8>` wire format while keeping the
/// cheap-clone semantics of `Bytes` in memory.
#[derive(
    Debug,
    Default,
    Clone,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    serde::Serialize,
    serde::Deserialize,
)]
#[serde(transparent)]
#[repr(transparent)]
pub struct BorshBytes(Bytes);

impl BorshBytes {
    pub fn from_static(bytes: &'static [u8]) -> Self {
        Self(Bytes::from_static(bytes))
    }

    /// Decodes a single canonical Borsh `Vec<u8>` payload from `frame` without
    /// copying the payload bytes.
    ///
    /// This is the zero-copy fast path for callers that already own the encoded
    /// bytes as `Bytes`. The standard `BorshDeserialize` impl cannot do this
    /// because it only receives a generic reader and must allocate an owned
    /// buffer for the payload.
    pub fn from_borsh_bytes(frame: Bytes) -> Result<Self, BorshBytesWireError> {
        let (payload, trailing) = Self::from_borsh_prefix(frame)?;
        if !trailing.is_empty() {
            return Err(BorshBytesWireError::TrailingBytes {
                trailing_bytes: trailing.len(),
            });
        }
        Ok(payload)
    }

    /// Decodes one canonical Borsh `Vec<u8>` payload from the start of `frame`
    /// without copying the payload bytes and returns the remaining bytes.
    pub fn from_borsh_prefix(frame: Bytes) -> Result<(Self, Bytes), BorshBytesWireError> {
        let len_prefix_bytes = frame
            .as_ref()
            .get(..BORSH_BYTES_LEN_HEADER_SIZE_IN_BYTES)
            .ok_or(BorshBytesWireError::HeaderDecode)?;
        let payload_len_in_bytes = usize::try_from(u32::from_le_bytes(
            len_prefix_bytes
                .try_into()
                .map_err(|_| BorshBytesWireError::HeaderDecode)?,
        ))
        .map_err(|_| BorshBytesWireError::LengthDoesNotFitInUsize)?;
        let payload_end_offset = BORSH_BYTES_LEN_HEADER_SIZE_IN_BYTES
            .checked_add(payload_len_in_bytes)
            .ok_or(BorshBytesWireError::PayloadEndOffsetOverflow)?;
        if frame.len() < payload_end_offset {
            return Err(BorshBytesWireError::PayloadLengthOutOfBounds);
        }
        let payload = frame.slice(BORSH_BYTES_LEN_HEADER_SIZE_IN_BYTES..payload_end_offset);
        let trailing = frame.slice(payload_end_offset..);
        Ok((Self(payload), trailing))
    }

    pub fn into_inner(self) -> Bytes {
        self.0
    }

    pub fn as_inner(&self) -> &Bytes {
        &self.0
    }
}

impl From<Bytes> for BorshBytes {
    fn from(value: Bytes) -> Self {
        Self(value)
    }
}

impl From<Vec<u8>> for BorshBytes {
    fn from(value: Vec<u8>) -> Self {
        Self(Bytes::from(value))
    }
}

impl From<&[u8]> for BorshBytes {
    fn from(value: &[u8]) -> Self {
        Self(Bytes::copy_from_slice(value))
    }
}

impl From<BorshBytes> for Bytes {
    fn from(value: BorshBytes) -> Self {
        value.0
    }
}

impl From<BorshBytes> for Vec<u8> {
    fn from(value: BorshBytes) -> Self {
        value.0.to_vec()
    }
}

impl AsRef<[u8]> for BorshBytes {
    fn as_ref(&self) -> &[u8] {
        self.0.as_ref()
    }
}

impl PartialEq<Bytes> for BorshBytes {
    fn eq(&self, other: &Bytes) -> bool {
        self.0 == *other
    }
}

impl PartialEq<BorshBytes> for Bytes {
    fn eq(&self, other: &BorshBytes) -> bool {
        *self == other.0
    }
}

impl AsMut<Bytes> for BorshBytes {
    fn as_mut(&mut self) -> &mut Bytes {
        &mut self.0
    }
}

impl Deref for BorshBytes {
    type Target = Bytes;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for BorshBytes {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl BorshSerialize for BorshBytes {
    fn serialize<W: borsh::io::Write>(&self, writer: &mut W) -> Result<(), borsh::io::Error> {
        let payload_len_as_u32 = u32::try_from(self.0.len()).map_err(|_| {
            borsh::io::Error::new(
                borsh::io::ErrorKind::InvalidData,
                "BorshBytes length exceeds borsh Vec<u8> limit",
            )
        })?;
        writer.write_all(&payload_len_as_u32.to_le_bytes())?;
        writer.write_all(self.as_ref())?;
        Ok(())
    }
}

impl BorshDeserialize for BorshBytes {
    fn deserialize_reader<R: borsh::io::Read>(reader: &mut R) -> Result<Self, borsh::io::Error> {
        // Generic Borsh readers do not expose an owned `Bytes` frame we can
        // slice into, so this fallback allocates a fresh payload buffer.
        // Use `BorshBytes::from_borsh_bytes` for zero-copy decode from `Bytes`.
        Vec::<u8>::deserialize_reader(reader).map(Self::from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use borsh::{from_slice, to_vec};

    #[test]
    fn borsh_bytes_borsh_matches_vec_u8_wire_format() {
        let original = BorshBytes::from_static(b"payload");

        let serialized_borsh_bytes = to_vec(&original).expect("BorshBytes should serialize");
        let serialized_vec =
            to_vec(&Vec::<u8>::from(&b"payload"[..])).expect("Vec<u8> should serialize");
        let roundtrip: BorshBytes =
            from_slice(&serialized_borsh_bytes).expect("BorshBytes should deserialize");

        assert_eq!(serialized_borsh_bytes, serialized_vec);
        assert_eq!(roundtrip.as_ref(), b"payload");
    }

    #[test]
    fn borsh_bytes_zero_copy_decode_from_borsh_bytes() {
        let original = BorshBytes::from_static(b"payload");
        let frame = Bytes::from(to_vec(&original).expect("BorshBytes should serialize"));
        let decoded =
            BorshBytes::from_borsh_bytes(frame.clone()).expect("BorshBytes should decode");

        assert_eq!(decoded.as_ref(), b"payload");
        assert_eq!(
            decoded.as_ref().as_ptr() as usize,
            frame.as_ptr() as usize + BORSH_BYTES_LEN_HEADER_SIZE_IN_BYTES
        );
    }

    #[test]
    fn borsh_bytes_from_borsh_bytes_rejects_trailing_bytes() {
        let original = BorshBytes::from_static(b"payload");
        let mut frame_vec = to_vec(&original).expect("BorshBytes should serialize");
        frame_vec.extend_from_slice(b"tail");
        let frame = Bytes::from(frame_vec);

        let err = BorshBytes::from_borsh_bytes(frame.clone())
            .expect_err("trailing bytes must be rejected");
        assert!(matches!(
            err,
            BorshBytesWireError::TrailingBytes { trailing_bytes: 4 }
        ));

        let (decoded, trailing) =
            BorshBytes::from_borsh_prefix(frame).expect("prefix decode should keep trailing bytes");
        assert_eq!(decoded.as_ref(), b"payload");
        assert_eq!(trailing.as_ref(), b"tail");
    }
}
