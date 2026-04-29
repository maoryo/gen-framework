//! Borsh-aware packed byte buffer type for GVM payloads.

#[cfg(not(feature = "std"))]
use alloc::vec::Vec;
use borsh::{BorshDeserialize, BorshSerialize};
use bytes::Bytes;
use core::ops::Deref;
use digest::Digest;
use gen_digest::HashDigest;
use gen_serialization::{genzee_pack, genzee_unpack, genzee_unpack_into};

use super::VmBytes;

/// Borsh-aware wrapper around [`VmBytes`] that uses Gen Zero Elision Encoding (`GenZee`).
///
/// The in-memory representation stays identical to [`VmBytes`], but the Borsh
/// wire format is different:
/// `[original_len_in_bytes: u32 LE][packed_payload_bytes]`
///
/// packed payload bytes:
/// - `0x00 [additional_zero_word_count]` encodes a zero run
/// - `0xFF [additional_raw_word_count] [raw logical words...]` encodes a raw run
///
/// The packed payload bytes follow the `GenZee` length-prefixed run encoding
/// implemented in `gen_serialization`.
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
pub struct PackedVmBytes(VmBytes);

impl PackedVmBytes {
    pub fn from_static(bytes: &'static [u8]) -> Self {
        Self(VmBytes::from_static(bytes))
    }

    /// Serializes `payload` with the `GenZee` `PackedVmBytes` wire format.
    ///
    /// # Arguments
    ///
    /// * `payload` - Logical payload bytes to serialize
    /// * `writer` - Destination Borsh writer
    ///
    /// # Errors
    ///
    /// Returns an error if the payload length does not fit into the wire header
    /// or writing the packed payload fails.
    pub fn serialize_slice<W: borsh::io::Write>(
        payload: &[u8],
        writer: &mut W,
    ) -> Result<(), borsh::io::Error> {
        genzee_pack(writer, payload).map_err(Into::into)
    }

    /// Deserializes a `GenZee` `PackedVmBytes` field directly into `output`.
    ///
    /// The wire header must advertise exactly `output.len()` bytes.
    ///
    /// # Arguments
    ///
    /// * `reader` - Source Borsh reader
    /// * `output` - Final destination buffer for the unpacked payload
    ///
    /// # Errors
    ///
    /// Returns an error if the wire header length does not match `output.len()`
    /// or the packed payload is malformed.
    pub fn deserialize_reader_into_slice<R: borsh::io::Read>(
        reader: &mut R,
        output: &mut [u8],
    ) -> Result<(), borsh::io::Error> {
        genzee_unpack_into(reader, output).map_err(Into::into)
    }

    /// Deserializes a `GenZee` `PackedVmBytes` field into a newly allocated `Vec<u8>`.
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
    /// Returns an error if the wire header is invalid or the packed payload is
    /// malformed.
    pub fn deserialize_reader_to_vec<R: borsh::io::Read>(
        reader: &mut R,
    ) -> Result<Vec<u8>, borsh::io::Error> {
        genzee_unpack(reader).map_err(Into::into)
    }

    pub fn into_inner(self) -> VmBytes {
        self.0
    }

    pub fn as_inner(&self) -> &VmBytes {
        &self.0
    }
}

impl From<VmBytes> for PackedVmBytes {
    fn from(value: VmBytes) -> Self {
        Self(value)
    }
}

impl From<Bytes> for PackedVmBytes {
    fn from(value: Bytes) -> Self {
        Self(VmBytes::from(value))
    }
}

impl From<Vec<u8>> for PackedVmBytes {
    fn from(value: Vec<u8>) -> Self {
        Self(VmBytes::from(value))
    }
}

impl From<&[u8]> for PackedVmBytes {
    fn from(value: &[u8]) -> Self {
        Self(VmBytes::from(value))
    }
}

impl From<PackedVmBytes> for VmBytes {
    fn from(value: PackedVmBytes) -> Self {
        value.0
    }
}

impl AsRef<[u8]> for PackedVmBytes {
    fn as_ref(&self) -> &[u8] {
        self.0.as_ref()
    }
}

impl Deref for PackedVmBytes {
    type Target = VmBytes;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl gen_contract_metadata::DescribeAbi for PackedVmBytes {
    fn describe() -> gen_contract_metadata::abi::abi_v1::AbiTypeInfo {
        <VmBytes as gen_contract_metadata::DescribeAbi>::describe()
    }
}

impl HashDigest for PackedVmBytes {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        state.update(self.as_ref());
    }
}

impl BorshSerialize for PackedVmBytes {
    fn serialize<W: borsh::io::Write>(&self, writer: &mut W) -> Result<(), borsh::io::Error> {
        Self::serialize_slice(self.as_ref(), writer)
    }
}

impl BorshDeserialize for PackedVmBytes {
    fn deserialize_reader<R: borsh::io::Read>(reader: &mut R) -> Result<Self, borsh::io::Error> {
        let output = Self::deserialize_reader_to_vec(reader)?;
        Ok(Self(VmBytes::from(output)))
    }
}

#[cfg(test)]
mod tests {
    #[cfg(not(feature = "std"))]
    extern crate alloc;

    use super::*;
    use crate::HashMap;
    #[cfg(not(feature = "std"))]
    use alloc::string::String;
    use borsh::{from_slice, to_vec};

    #[derive(Debug, Clone, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
    struct PackedVmBytesEnvelope {
        prefix: u16,
        payload: PackedVmBytes,
        suffix: u32,
    }

    // used to verify borsh serialization of nested PackedVmBytes structures
    #[derive(Debug, Clone, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
    struct PackedVmBytesAggregateEnvelope {
        payload: PackedVmBytes,
        payloads: Vec<PackedVmBytes>,
        payloads_by_name: HashMap<String, PackedVmBytes>,
        suffix_label: String,
    }

    const ALL_ZERO_PAYLOAD_NAME: &str = "all_zero";
    const MIXED_PAYLOAD_NAME: &str = "mixed";
    const AGGREGATE_ROOT_PAYLOAD: &[u8] = b"root-\0\0-payload";
    const AGGREGATE_FIRST_VECTOR_PAYLOAD: &[u8] = b"vec-first-\0";
    const AGGREGATE_SUFFIX_LABEL: &str = "packed-vm-bytes-tail";

    #[test]
    fn packed_vm_bytes_roundtrip_all_zero_payload() {
        let original = PackedVmBytes::from(alloc::vec![0u8; 64]);
        let encoded = to_vec(&original).expect("PackedVmBytes should serialize");
        let decoded: PackedVmBytes =
            from_slice(&encoded).expect("PackedVmBytes should deserialize");

        assert_eq!(decoded, original);
        assert!(encoded.len() < 32, "zero payload should pack very small");
    }

    #[test]
    fn packed_vm_bytes_roundtrip_dense_payload() {
        let original = PackedVmBytes::from((1u8..=64u8).collect::<Vec<_>>());
        let encoded = to_vec(&original).expect("PackedVmBytes should serialize");
        let decoded: PackedVmBytes =
            from_slice(&encoded).expect("PackedVmBytes should deserialize");

        assert_eq!(decoded, original);
    }

    #[test]
    fn packed_vm_bytes_roundtrip_with_intertwined_zeros() {
        let original = PackedVmBytes::from(alloc::vec![
            1, 0, 2, 0, 3, 0, 4, 0, 0, 5, 0, 6, 0, 7, 0, 8, 9, 10, 0, 0, 11, 0, 12, 0,
        ]);
        let encoded = to_vec(&original).expect("PackedVmBytes should serialize");
        let decoded: PackedVmBytes =
            from_slice(&encoded).expect("PackedVmBytes should deserialize");

        assert_eq!(decoded, original);
    }

    #[test]
    fn packed_vm_bytes_roundtrip_inside_larger_borsh_struct() {
        let original = PackedVmBytesEnvelope {
            prefix: 17,
            payload: PackedVmBytes::from_static(b"payload-with-zeros-\0\0\0-tail"),
            suffix: 42,
        };

        let encoded = to_vec(&original).expect("envelope should serialize");
        let decoded: PackedVmBytesEnvelope =
            from_slice(&encoded).expect("envelope should deserialize");

        assert_eq!(decoded, original);
    }

    #[test]
    fn packed_vm_bytes_roundtrip_inside_aggregate_borsh_struct() {
        let mut payloads_by_name = HashMap::default();
        payloads_by_name.insert(
            String::from(ALL_ZERO_PAYLOAD_NAME),
            PackedVmBytes::from(alloc::vec![0u8; 64]),
        );
        payloads_by_name.insert(
            String::from(MIXED_PAYLOAD_NAME),
            PackedVmBytes::from(alloc::vec![7u8, 0, 0, 0, 8u8, 0, 9u8, 0, 10u8, 11u8]),
        );

        let original = PackedVmBytesAggregateEnvelope {
            payload: PackedVmBytes::from_static(AGGREGATE_ROOT_PAYLOAD),
            payloads: alloc::vec![
                PackedVmBytes::from_static(AGGREGATE_FIRST_VECTOR_PAYLOAD),
                PackedVmBytes::from(alloc::vec![1u8, 2u8, 0, 0, 3u8, 4u8, 0, 5u8]),
            ],
            payloads_by_name,
            suffix_label: String::from(AGGREGATE_SUFFIX_LABEL),
        };

        let encoded = to_vec(&original).expect("aggregate envelope should serialize");
        let decoded: PackedVmBytesAggregateEnvelope =
            from_slice(&encoded).expect("aggregate envelope should deserialize");

        assert_eq!(decoded, original);
        assert_eq!(decoded.payload.as_ref(), AGGREGATE_ROOT_PAYLOAD);
        assert_eq!(decoded.payloads.len(), 2);
        assert_eq!(decoded.payloads[0].as_ref(), AGGREGATE_FIRST_VECTOR_PAYLOAD);
        assert_eq!(
            decoded
                .payloads_by_name
                .get(ALL_ZERO_PAYLOAD_NAME)
                .expect("all_zero entry should exist")
                .as_ref(),
            &[0u8; 64]
        );
        assert_eq!(decoded.suffix_label, AGGREGATE_SUFFIX_LABEL);
    }

    #[test]
    fn packed_vm_bytes_reader_into_slice_rejects_wrong_length() {
        let original = PackedVmBytes::from_static(b"payload");
        let encoded = to_vec(&original).expect("PackedVmBytes should serialize");
        let mut reader = encoded.as_slice();
        let mut output = [0u8; 6];

        let result = PackedVmBytes::deserialize_reader_into_slice(&mut reader, &mut output);
        assert!(result.is_err(), "wrong destination length should fail");
    }
}
