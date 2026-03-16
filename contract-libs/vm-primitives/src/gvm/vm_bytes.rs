//! Borsh-aware byte buffer type for GVM payloads.

#[cfg(not(feature = "std"))]
use alloc::vec::Vec;
use borsh::{BorshDeserialize, BorshSerialize};
use bytes::Bytes;
use core::ops::{Deref, DerefMut};
use digest::Digest;
use gen_digest::HashDigest;
use thiserror::Error;
use zerocopy::byteorder::{LittleEndian, U32};
use zerocopy::{FromBytes as _, IntoBytes as _};
use zerocopy_derive::{FromBytes, Immutable, IntoBytes, KnownLayout, Unaligned};

#[derive(Clone, Copy, Debug, FromBytes, IntoBytes, KnownLayout, Immutable, Unaligned)]
#[repr(C, packed)]
struct VmBytesWireHeader {
    len_in_bytes: U32<LittleEndian>,
}

impl VmBytesWireHeader {
    fn new(payload_len_in_bytes: usize) -> Result<Self, borsh::io::Error> {
        let payload_len_in_bytes = u32::try_from(payload_len_in_bytes).map_err(|_| {
            borsh::io::Error::new(
                borsh::io::ErrorKind::InvalidData,
                "VmBytes length exceeds borsh Vec<u8> limit",
            )
        })?;
        Ok(Self {
            len_in_bytes: U32::new(payload_len_in_bytes),
        })
    }

    fn payload_len_in_bytes(&self) -> Result<usize, borsh::io::Error> {
        usize::try_from(self.len_in_bytes.get()).map_err(|_| {
            borsh::io::Error::new(
                borsh::io::ErrorKind::InvalidData,
                "VmBytes length does not fit into usize",
            )
        })
    }

    fn read_from_reader<R: borsh::io::Read>(reader: &mut R) -> Result<Self, borsh::io::Error> {
        let mut wire_header_bytes = [0u8; VM_BYTES_WIRE_HEADER_SIZE_IN_BYTES];
        reader.read_exact(&mut wire_header_bytes)?;
        let wire_header = VmBytesWireHeader::ref_from_bytes(&wire_header_bytes).map_err(|_| {
            borsh::io::Error::new(
                borsh::io::ErrorKind::InvalidData,
                "Failed to decode VmBytes Borsh wire header",
            )
        })?;
        Ok(*wire_header)
    }
}

#[derive(FromBytes, IntoBytes, KnownLayout, Immutable, Unaligned)]
#[repr(C, packed)]
struct VmBytesWirePrefix {
    header: VmBytesWireHeader,
    payload: [u8],
}

const VM_BYTES_WIRE_HEADER_SIZE_IN_BYTES: usize = size_of::<VmBytesWireHeader>();

/// Errors raised while decoding a `VmBytes` value from canonical Borsh bytes
/// backed by `Bytes`.
#[derive(Debug, Error)]
pub enum VmBytesWireError {
    #[error("Failed to decode VmBytes Borsh wire header")]
    HeaderDecode,
    #[error("VmBytes length does not fit into usize")]
    LengthDoesNotFitInUsize,
    #[error("VmBytes payload length exceeds the available frame bytes")]
    PayloadLengthOutOfBounds,
    #[error("VmBytes payload end offset overflowed")]
    PayloadEndOffsetOverflow,
    #[error("VmBytes Borsh frame contains {trailing_bytes} trailing bytes")]
    TrailingBytes { trailing_bytes: usize },
}

/// Borsh-aware wrapper around `bytes::Bytes` for VM-facing payloads.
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
pub struct VmBytes(Bytes);

impl VmBytes {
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
    pub fn from_borsh_bytes(frame: Bytes) -> Result<Self, VmBytesWireError> {
        let (payload, trailing) = Self::from_borsh_prefix(frame)?;
        if !trailing.is_empty() {
            return Err(VmBytesWireError::TrailingBytes {
                trailing_bytes: trailing.len(),
            });
        }
        Ok(payload)
    }

    /// Decodes one canonical Borsh `Vec<u8>` payload from the start of `frame`
    /// without copying the payload bytes and returns the remaining bytes.
    pub fn from_borsh_prefix(frame: Bytes) -> Result<(Self, Bytes), VmBytesWireError> {
        let (wire_header, _) = VmBytesWireHeader::ref_from_prefix(frame.as_ref())
            .map_err(|_| VmBytesWireError::HeaderDecode)?;
        let payload_len_in_bytes = wire_header
            .payload_len_in_bytes()
            .map_err(|_| VmBytesWireError::LengthDoesNotFitInUsize)?;
        let (_, trailing_bytes) =
            VmBytesWirePrefix::ref_from_prefix_with_elems(frame.as_ref(), payload_len_in_bytes)
                .map_err(|_| VmBytesWireError::PayloadLengthOutOfBounds)?;
        let payload_end_offset = frame
            .len()
            .checked_sub(trailing_bytes.len())
            .ok_or(VmBytesWireError::PayloadEndOffsetOverflow)?;
        let payload = frame.slice(VM_BYTES_WIRE_HEADER_SIZE_IN_BYTES..payload_end_offset);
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

impl From<Bytes> for VmBytes {
    fn from(value: Bytes) -> Self {
        Self(value)
    }
}

impl From<Vec<u8>> for VmBytes {
    fn from(value: Vec<u8>) -> Self {
        Self(Bytes::from(value))
    }
}

impl From<&[u8]> for VmBytes {
    fn from(value: &[u8]) -> Self {
        Self(Bytes::copy_from_slice(value))
    }
}

impl From<VmBytes> for Bytes {
    fn from(value: VmBytes) -> Self {
        value.0
    }
}

impl From<VmBytes> for Vec<u8> {
    fn from(value: VmBytes) -> Self {
        value.0.to_vec()
    }
}

impl AsRef<[u8]> for VmBytes {
    fn as_ref(&self) -> &[u8] {
        self.0.as_ref()
    }
}

impl Deref for VmBytes {
    type Target = Bytes;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for VmBytes {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl PartialEq<Bytes> for VmBytes {
    fn eq(&self, other: &Bytes) -> bool {
        self.0 == *other
    }
}

impl PartialEq<VmBytes> for Bytes {
    fn eq(&self, other: &VmBytes) -> bool {
        *self == other.0
    }
}

impl BorshSerialize for VmBytes {
    fn serialize<W: borsh::io::Write>(&self, writer: &mut W) -> Result<(), borsh::io::Error> {
        let wire_header = VmBytesWireHeader::new(self.len())?;
        writer.write_all(wire_header.as_bytes())?;
        writer.write_all(self.as_ref())?;
        Ok(())
    }
}

impl BorshDeserialize for VmBytes {
    fn deserialize_reader<R: borsh::io::Read>(reader: &mut R) -> Result<Self, borsh::io::Error> {
        // Generic Borsh readers do not expose an owned `Bytes` frame we can
        // slice into, so this fallback allocates a fresh payload buffer.
        // Use `VmBytes::from_borsh_bytes` for zero-copy decode from `Bytes`.
        let wire_header = VmBytesWireHeader::read_from_reader(reader)?;
        let len_in_bytes = wire_header.payload_len_in_bytes()?;
        let mut bytes = alloc::vec![0u8; len_in_bytes];
        reader.read_exact(&mut bytes)?;
        Ok(Self::from(bytes))
    }
}

impl gen_contract_metadata::DescribeAbi for VmBytes {
    fn describe() -> gen_contract_metadata::abi::abi_v1::AbiTypeInfo {
        <Bytes as gen_contract_metadata::DescribeAbi>::describe()
    }
}

impl HashDigest for VmBytes {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        state.update(self.0.as_ref());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use borsh::{from_slice, to_vec};

    #[test]
    fn vm_bytes_borsh_matches_vec_u8_wire_format() {
        let original = VmBytes::from_static(b"payload");

        let serialized_vm_bytes = to_vec(&original).expect("VmBytes should serialize");
        let serialized_vec =
            to_vec(&Vec::<u8>::from(&b"payload"[..])).expect("Vec<u8> should serialize");
        let roundtrip: VmBytes =
            from_slice(&serialized_vm_bytes).expect("VmBytes should deserialize");

        assert_eq!(serialized_vm_bytes, serialized_vec);
        assert_eq!(roundtrip, Bytes::from_static(b"payload"));
    }

    #[test]
    fn vm_bytes_zero_copy_decode_from_borsh_bytes() {
        let original = VmBytes::from_static(b"payload");
        let frame = Bytes::from(to_vec(&original).expect("VmBytes should serialize"));
        let decoded = VmBytes::from_borsh_bytes(frame.clone()).expect("VmBytes should decode");

        assert_eq!(decoded.as_ref(), b"payload");
        assert_eq!(
            decoded.as_ptr() as usize,
            frame.as_ptr() as usize + VM_BYTES_WIRE_HEADER_SIZE_IN_BYTES
        );
    }

    #[test]
    fn vm_bytes_roundtrip_from_borsh_bytes() {
        let original = VmBytes::from_static(b"payload");
        let frame = Bytes::from(to_vec(&original).expect("VmBytes should serialize"));

        let decoded = VmBytes::from_borsh_bytes(frame.clone()).expect("VmBytes should decode");
        let serialized_again = to_vec(&decoded).expect("VmBytes should serialize again");

        assert_eq!(decoded, original);
        assert_eq!(serialized_again.as_slice(), frame.as_ref());
    }

    #[test]
    fn vm_bytes_roundtrip_from_borsh_reader() {
        let original = VmBytes::from_static(b"payload");
        let encoded = to_vec(&original).expect("VmBytes should serialize");
        let mut reader = encoded.as_slice();

        let decoded = VmBytes::deserialize_reader(&mut reader).expect("VmBytes should deserialize");
        let serialized_again = to_vec(&decoded).expect("VmBytes should serialize again");

        assert_eq!(decoded, original);
        assert_eq!(serialized_again, encoded);
        assert!(reader.is_empty(), "reader should be fully consumed");
    }

    #[test]
    fn vm_bytes_zero_copy_decode_from_borsh_prefix_preserves_trailing_bytes() {
        let original = VmBytes::from_static(b"payload");
        let mut frame = to_vec(&original).expect("VmBytes should serialize");
        frame.extend_from_slice(b"tail");
        let frame = Bytes::from(frame);

        let (decoded, trailing) =
            VmBytes::from_borsh_prefix(frame).expect("VmBytes prefix decode should succeed");

        assert_eq!(decoded.as_ref(), b"payload");
        assert_eq!(trailing.as_ref(), b"tail");
    }

    #[test]
    fn vm_bytes_borsh_decode_rejects_truncated_header() {
        let frame = Bytes::from_static(&[7, 0, 0]);

        let err = VmBytes::from_borsh_bytes(frame.clone()).expect_err("short header must fail");
        assert!(matches!(err, VmBytesWireError::HeaderDecode));

        let err = VmBytes::from_borsh_prefix(frame).expect_err("short header prefix must fail");
        assert!(matches!(err, VmBytesWireError::HeaderDecode));
    }

    #[test]
    fn vm_bytes_borsh_decode_rejects_truncated_payload() {
        let frame = Bytes::from_static(&[7, 0, 0, 0, b'p', b'a', b'y']);

        let err = VmBytes::from_borsh_bytes(frame.clone()).expect_err("short payload must fail");
        assert!(matches!(err, VmBytesWireError::PayloadLengthOutOfBounds));

        let err = VmBytes::from_borsh_prefix(frame).expect_err("short payload prefix must fail");
        assert!(matches!(err, VmBytesWireError::PayloadLengthOutOfBounds));
    }

    #[test]
    fn vm_bytes_from_borsh_bytes_rejects_trailing_bytes() {
        let original = VmBytes::from_static(b"payload");
        let mut frame = to_vec(&original).expect("VmBytes should serialize");
        frame.extend_from_slice(b"tail");
        let frame = Bytes::from(frame);

        let err =
            VmBytes::from_borsh_bytes(frame.clone()).expect_err("trailing bytes must be rejected");
        assert!(matches!(
            err,
            VmBytesWireError::TrailingBytes { trailing_bytes: 4 }
        ));

        let (decoded, trailing) =
            VmBytes::from_borsh_prefix(frame).expect("prefix decode should keep trailing bytes");
        assert_eq!(decoded.as_ref(), b"payload");
        assert_eq!(trailing.as_ref(), b"tail");
    }
}
