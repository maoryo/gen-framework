//! Borsh-aware byte buffer type for GVM payloads.

#[cfg(not(feature = "std"))]
use alloc::vec::Vec;
use borsh::{BorshDeserialize, BorshSerialize};
use bytes::{Bytes, BytesMut};
use core::ops::{Deref, DerefMut};
use digest::Digest;
use gen_contract_metadata::abi::abi_v1::{
    AbiTypeDefinition, AbiTypeInfo, AbiValueType, PrimitiveType,
};
use gen_digest::HashDigest;

use crate::{BorshBytes, BorshBytesWireError};

const MAX_VM_BYTES_PAYLOAD_LEN_IN_BYTES: usize = u32::MAX as usize;

fn concatenated_vm_bytes_len(left_len_in_bytes: usize, right_len_in_bytes: usize) -> Option<usize> {
    let total_len_in_bytes = left_len_in_bytes.checked_add(right_len_in_bytes)?;
    if total_len_in_bytes > MAX_VM_BYTES_PAYLOAD_LEN_IN_BYTES {
        return None;
    }
    Some(total_len_in_bytes)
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
pub struct VmBytes(BorshBytes);

impl VmBytes {
    pub fn from_static(bytes: &'static [u8]) -> Self {
        Self(BorshBytes::from_static(bytes))
    }

    pub fn concat_with_other(&self, other: impl AsRef<[u8]>) -> Option<Self> {
        let other_ref = other.as_ref();
        let total_len_in_bytes = concatenated_vm_bytes_len(self.len(), other_ref.len())?;
        let mut bytes = BytesMut::with_capacity(total_len_in_bytes);
        bytes.extend_from_slice(self.as_ref());
        bytes.extend_from_slice(other_ref);
        Some(Self(BorshBytes::from(bytes.freeze())))
    }

    /// Decodes a single canonical Borsh `Vec<u8>` payload from `frame` without
    /// copying the payload bytes.
    ///
    /// This is the zero-copy fast path for callers that already own the encoded
    /// bytes as `Bytes`. The standard `BorshDeserialize` impl cannot do this
    /// because it only receives a generic reader and must allocate an owned
    /// buffer for the payload.
    pub fn from_borsh_bytes(frame: Bytes) -> Result<Self, BorshBytesWireError> {
        BorshBytes::from_borsh_bytes(frame).map(Self)
    }

    /// Decodes one canonical Borsh `Vec<u8>` payload from the start of `frame`
    /// without copying the payload bytes and returns the remaining bytes.
    pub fn from_borsh_prefix(frame: Bytes) -> Result<(Self, Bytes), BorshBytesWireError> {
        BorshBytes::from_borsh_prefix(frame).map(|(payload, trailing)| (Self(payload), trailing))
    }

    pub fn into_inner(self) -> Bytes {
        self.0.into_inner()
    }

    pub fn as_inner(&self) -> &Bytes {
        self.0.as_inner()
    }
}

impl From<Bytes> for VmBytes {
    fn from(value: Bytes) -> Self {
        Self(BorshBytes::from(value))
    }
}

impl From<Vec<u8>> for VmBytes {
    fn from(value: Vec<u8>) -> Self {
        Self(BorshBytes::from(value))
    }
}

impl From<&[u8]> for VmBytes {
    fn from(value: &[u8]) -> Self {
        Self(BorshBytes::from(value))
    }
}

impl From<VmBytes> for Bytes {
    fn from(value: VmBytes) -> Self {
        value.0.into_inner()
    }
}

impl From<VmBytes> for Vec<u8> {
    fn from(value: VmBytes) -> Self {
        value.0.into()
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
        self.0.as_inner()
    }
}

impl DerefMut for VmBytes {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.0.as_mut()
    }
}

impl PartialEq<Bytes> for VmBytes {
    fn eq(&self, other: &Bytes) -> bool {
        self.0.as_inner() == other
    }
}

impl PartialEq<VmBytes> for Bytes {
    fn eq(&self, other: &VmBytes) -> bool {
        *self == *other.0.as_inner()
    }
}

impl BorshSerialize for VmBytes {
    fn serialize<W: borsh::io::Write>(&self, writer: &mut W) -> Result<(), borsh::io::Error> {
        self.0.serialize(writer)
    }
}

impl BorshDeserialize for VmBytes {
    fn deserialize_reader<R: borsh::io::Read>(reader: &mut R) -> Result<Self, borsh::io::Error> {
        BorshBytes::deserialize_reader(reader).map(Self)
    }
}

impl gen_contract_metadata::DescribeAbi for VmBytes {
    fn describe() -> AbiTypeInfo {
        // VmBytes is a named ABI type even though it shares the Vec<u8> wire
        // format, so imported `genie::VmBytes` references can resolve by name.
        AbiTypeInfo::named_with_def(AbiTypeDefinition::new(
            "VmBytes",
            Vec::new(),
            AbiValueType::tuple(Vec::from([AbiValueType::vector(AbiValueType::primitive(
                PrimitiveType::U8,
            ))])),
        ))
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
            frame.as_ptr() as usize + size_of::<u32>()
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
    fn vm_bytes_describe_abi_returns_named_newtype_definition() {
        let abi = <VmBytes as gen_contract_metadata::DescribeAbi>::describe();
        let definition = abi
            .definition
            .expect("VmBytes should have a named ABI definition");

        assert_eq!(abi.reference, AbiValueType::named("VmBytes"));
        assert_eq!(definition.name.as_ref(), "VmBytes");
        assert_eq!(
            definition.def,
            AbiValueType::tuple(Vec::from([AbiValueType::vector(AbiValueType::primitive(
                PrimitiveType::U8,
            ))]))
        );
    }

    #[test]
    fn vm_bytes_concat_with_other_returns_concatenated_bytes() {
        let original = VmBytes::from_static(b"payload");
        let bytes = original
            .concat_with_other(b"-tail")
            .expect("concatenation should succeed");

        assert_eq!(original.as_ref(), b"payload");
        assert_eq!(bytes.as_ref(), b"payload-tail");
    }

    #[test]
    fn concatenated_vm_bytes_len_rejects_lengths_above_borsh_limit() {
        assert_eq!(
            concatenated_vm_bytes_len(MAX_VM_BYTES_PAYLOAD_LEN_IN_BYTES, 0),
            Some(MAX_VM_BYTES_PAYLOAD_LEN_IN_BYTES)
        );
        assert_eq!(
            concatenated_vm_bytes_len(MAX_VM_BYTES_PAYLOAD_LEN_IN_BYTES, 1),
            None
        );
        assert_eq!(concatenated_vm_bytes_len(usize::MAX, 1), None);
    }

    #[test]
    fn vm_bytes_zero_copy_decode_from_borsh_prefix_preserves_trailing_bytes() {
        let original = VmBytes::from_static(b"payload");
        let mut frame_vec = to_vec(&original).expect("VmBytes should serialize");
        frame_vec.extend_from_slice(b"tail");
        let frame = Bytes::from(frame_vec);

        let (decoded, trailing) =
            VmBytes::from_borsh_prefix(frame).expect("VmBytes prefix decode should succeed");

        assert_eq!(decoded.as_ref(), b"payload");
        assert_eq!(trailing.as_ref(), b"tail");
    }

    #[test]
    fn vm_bytes_borsh_decode_rejects_truncated_header() {
        let frame = Bytes::from_static(&[7, 0, 0]);

        let err_bytes =
            VmBytes::from_borsh_bytes(frame.clone()).expect_err("short header must fail");
        assert!(matches!(err_bytes, BorshBytesWireError::HeaderDecode));

        let err_prefix =
            VmBytes::from_borsh_prefix(frame).expect_err("short header prefix must fail");
        assert!(matches!(err_prefix, BorshBytesWireError::HeaderDecode));
    }

    #[test]
    fn vm_bytes_borsh_decode_rejects_truncated_payload() {
        let frame = Bytes::from_static(&[7, 0, 0, 0, b'p', b'a', b'y']);

        let err_bytes =
            VmBytes::from_borsh_bytes(frame.clone()).expect_err("short payload must fail");
        assert!(matches!(
            err_bytes,
            BorshBytesWireError::PayloadLengthOutOfBounds
        ));

        let err_prefix =
            VmBytes::from_borsh_prefix(frame).expect_err("short payload prefix must fail");
        assert!(matches!(
            err_prefix,
            BorshBytesWireError::PayloadLengthOutOfBounds
        ));
    }

    #[test]
    fn vm_bytes_from_borsh_bytes_rejects_trailing_bytes() {
        let original = VmBytes::from_static(b"payload");
        let mut frame_vec = to_vec(&original).expect("VmBytes should serialize");
        frame_vec.extend_from_slice(b"tail");
        let frame = Bytes::from(frame_vec);

        let err =
            VmBytes::from_borsh_bytes(frame.clone()).expect_err("trailing bytes must be rejected");
        assert!(matches!(
            err,
            BorshBytesWireError::TrailingBytes { trailing_bytes: 4 }
        ));

        let (decoded, trailing) =
            VmBytes::from_borsh_prefix(frame).expect("prefix decode should keep trailing bytes");
        assert_eq!(decoded.as_ref(), b"payload");
        assert_eq!(trailing.as_ref(), b"tail");
    }
}
