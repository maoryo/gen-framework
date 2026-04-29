use borsh::{BorshDeserialize, BorshSerialize};
use bytemuck::cast_ref;
use core::{fmt, str::FromStr};
use digest::Digest;
use fixed_hash::{construct_fixed_hash, impl_fixed_hash_conversions};
use gen_contract_metadata_macros::DescribeAbi;
use gen_digest::HashDigest;
#[cfg(feature = "atomics")]
use impl_rlp::impl_fixed_hash_rlp;
use impl_serde::impl_fixed_hash_serde;
#[cfg(feature = "atomics")]
use rlp::{Decodable, DecoderError, Encodable, Rlp, RlpStream};
#[cfg(feature = "std")]
use schemars::{
    JsonSchema,
    r#gen::SchemaGenerator,
    schema::{InstanceType, Schema, SchemaObject, StringValidation},
};
use serde::{Deserialize, Serialize};
use static_assertions::const_assert_eq;
use zerocopy_derive::{FromBytes, Immutable, IntoBytes, KnownLayout};

use crate::errors::{H160ParseError, H256ParseError, ParseError};

construct_fixed_hash! {
    /// Fixed-size uninterpreted hash type with 20 bytes (160 bits) size.
    #[derive(FromBytes, IntoBytes, Immutable, KnownLayout)]
    #[cfg_attr(feature = "defmt", derive(defmt::Format))]
    pub(crate) struct PTH160(20);
}

construct_fixed_hash! {
    /// Fixed-size uninterpreted hash type with 32 bytes (256 bits) size.
    #[derive(FromBytes, IntoBytes, Immutable, KnownLayout, DescribeAbi)]
    #[cfg_attr(feature = "defmt", derive(defmt::Format))]
    pub struct PTH256(32);
}

// NOTE: RLP support requires the `atomics` feature because the `rlp` crate depends on
// `bytes`, which requires atomic operations (AtomicUsize). Our target riscv32im-unknown-none-elf
// does not have atomic support ('A' extension).
//
// TODO: Once atomic instructions are supported in the transpiler (and we build for
//       riscv32ima-unknown-none-elf), remove `atomics` feature gating.
// See: https://linear.app/genlabs/issue/GVM-357/add-atomic-instructions-to-transpiler
#[cfg(feature = "atomics")]
impl_fixed_hash_rlp!(PTH160, 20);
#[cfg(feature = "atomics")]
impl_fixed_hash_rlp!(PTH256, 32);

impl_fixed_hash_serde!(PTH160, 20);
impl_fixed_hash_serde!(PTH256, 32);

impl_fixed_hash_conversions!(PTH256, PTH160);

/// Wrapper around a 20-byte hash with additional trait implementations.
#[derive(
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
    Default,
    FromBytes,
    IntoBytes,
    Immutable,
    KnownLayout,
)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[repr(transparent)]
pub struct H160(pub(crate) PTH160);

impl fmt::Display for H160 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:#x}", self.0)
    }
}

impl fmt::Debug for H160 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

#[cfg(feature = "atomics")]
impl Encodable for H160 {
    fn rlp_append(&self, s: &mut RlpStream) {
        self.0.rlp_append(s);
    }
}

#[cfg(feature = "atomics")]
impl Decodable for H160 {
    fn decode(rlp: &Rlp<'_>) -> Result<Self, DecoderError> {
        Ok(Self(PTH160::decode(rlp)?))
    }
}

impl BorshSerialize for H160 {
    fn serialize<W: borsh::io::Write>(&self, writer: &mut W) -> borsh::io::Result<()> {
        writer.write_all(self.0.as_bytes())?;
        Ok(())
    }
}

impl BorshDeserialize for H160 {
    fn deserialize_reader<R: borsh::io::Read>(reader: &mut R) -> borsh::io::Result<Self> {
        let mut bytes = [0u8; 20];
        reader.read_exact(&mut bytes)?;
        Ok(H160(PTH160::from_slice(&bytes)))
    }
}

impl H160 {
    /// Create a zero value.
    pub const fn zero() -> Self {
        Self(PTH160::zero())
    }

    /// Create `H160` from a 20-byte array.
    pub fn from_bytes(bytes: [u8; 20]) -> Self {
        H160(PTH160::from(bytes))
    }

    /// Create `H160` from a byte slice.
    pub fn from_slice(slice: &[u8]) -> Self {
        Self(PTH160::from_slice(slice))
    }

    /// Get the underlying bytes.
    pub fn as_bytes(&self) -> &[u8] {
        self.0.as_bytes()
    }

    /// Get the underlying bytes as an array reference.
    pub fn as_array(&self) -> &[u8; 20] {
        const_assert_eq!(size_of::<PTH160>(), 20);
        cast_ref(&self.0.0)
    }

    /// Create `H160` from a u64 value in big-endian format.
    pub fn from_low_u64_be(value: u64) -> Self {
        let mut bytes = [0u8; 20];
        for (i, shift) in (0..8).rev().enumerate() {
            bytes[12 + i] = ((value >> (shift * 8)) & 0xff) as u8;
        }
        Self::from_bytes(bytes)
    }
}

impl From<[u8; 20]> for H160 {
    fn from(value: [u8; 20]) -> Self {
        H160(PTH160::from(value))
    }
}

impl From<H160> for [u8; 20] {
    fn from(value: H160) -> Self {
        value.0.into()
    }
}

impl AsRef<[u8]> for H160 {
    fn as_ref(&self) -> &[u8] {
        self.0.as_bytes()
    }
}

impl FromStr for H160 {
    type Err = H160ParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let hex_str = s
            .strip_prefix("0x")
            .or_else(|| s.strip_prefix("0X"))
            .unwrap_or(s);
        if hex_str.len() != 40 {
            return Err(ParseError::InvalidHex);
        }

        let mut bytes = [0u8; 20];
        for i in 0..20 {
            let hex = &hex_str[i * 2..i * 2 + 2];
            bytes[i] = u8::from_str_radix(hex, 16).map_err(|_| ParseError::InvalidHex)?;
        }
        Ok(H160(PTH160::from(bytes)))
    }
}

/// 256-bit hash value. Encoded as a 0x-prefixed, 64-character hex string.
#[derive(
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
    Default,
    FromBytes,
    IntoBytes,
    Immutable,
    KnownLayout,
    DescribeAbi,
)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[repr(transparent)]
pub struct H256(PTH256);

#[cfg(feature = "std")]
impl JsonSchema for H256 {
    fn schema_name() -> String {
        "H256".to_string()
    }

    fn json_schema(_generator: &mut SchemaGenerator) -> Schema {
        // H256 is serialized as a 64-character hex string with optional 0x prefix
        Schema::Object(SchemaObject {
            metadata: Some(Box::new(schemars::schema::Metadata {
                description: Some(
                    "256-bit hash value. Encoded as a 0x-prefixed, 64-character hex string."
                        .to_string(),
                ),
                ..Default::default()
            })),
            instance_type: Some(InstanceType::String.into()),
            format: Some("hex".to_string()),
            string: Some(Box::new(StringValidation {
                pattern: Some("^(0x)?[0-9a-fA-F]{64}$".to_string()),
                ..Default::default()
            })),
            ..Default::default()
        })
    }
}

impl fmt::Display for H256 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:#x}", self.0)
    }
}

impl fmt::Debug for H256 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

#[cfg(feature = "atomics")]
impl Encodable for H256 {
    fn rlp_append(&self, s: &mut RlpStream) {
        self.0.rlp_append(s);
    }
}

#[cfg(feature = "atomics")]
impl Decodable for H256 {
    fn decode(rlp: &Rlp<'_>) -> Result<Self, DecoderError> {
        Ok(Self(PTH256::decode(rlp)?))
    }
}

impl BorshSerialize for H256 {
    fn serialize<W: borsh::io::Write>(&self, writer: &mut W) -> borsh::io::Result<()> {
        writer.write_all(self.0.as_bytes())?;
        Ok(())
    }
}

impl BorshDeserialize for H256 {
    fn deserialize_reader<R: borsh::io::Read>(reader: &mut R) -> borsh::io::Result<Self> {
        let mut bytes = [0u8; 32];
        reader.read_exact(&mut bytes)?;
        Ok(H256(PTH256::from_slice(&bytes)))
    }
}

impl H256 {
    /// Create a new H256 from a 32-byte array
    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        H256(PTH256::from(bytes))
    }

    /// Create H256 from a byte slice
    pub fn from_slice(slice: &[u8]) -> Self {
        Self(PTH256::from_slice(slice))
    }

    /// Create H256 from a u64 value in big-endian format
    pub fn from_u64(value: u64) -> Self {
        let mut bytes = [0u8; 32];
        bytes[0..8].copy_from_slice(&value.to_le_bytes());
        Self(PTH256::from(bytes))
    }

    /// Create a zero value
    pub const fn zero() -> Self {
        Self(PTH256::zero())
    }

    /// Get the underlying bytes
    pub fn as_bytes(&self) -> &[u8] {
        self.0.as_bytes()
    }

    /// Returns the underlying bytes as a reference to a 32-byte array
    pub fn as_array(&self) -> &[u8; 32] {
        // compile-time check that the size of PTH256 is 32 bytes
        const_assert_eq!(size_of::<PTH256>(), 32);
        cast_ref(&self.0.0)
    }

    /// Get the underlying bytes as a 32-byte array
    pub fn to_array(&self) -> [u8; 32] {
        self.0.into()
    }

    /// Returns the low 64 bits of the H256
    /// # Panics
    /// Panics if the bytes are not valid u64.
    /// This should never happen, as the bytes are always valid.
    pub fn low_u64(&self) -> u64 {
        let bytes = self.0.as_fixed_bytes();
        u64::from_le_bytes(
            bytes[0..8]
                .try_into()
                .expect("Failed to convert 8 bytes to [u8; 8]"),
        )
    }
}

// From implementations for H256

impl From<[u8; 32]> for H256 {
    fn from(value: [u8; 32]) -> Self {
        H256(PTH256::from(value))
    }
}

impl From<H256> for [u8; 32] {
    fn from(val: H256) -> Self {
        val.0.into()
    }
}

impl AsRef<[u8]> for H256 {
    fn as_ref(&self) -> &[u8] {
        self.0.as_bytes()
    }
}

impl AsMut<[u8]> for H256 {
    fn as_mut(&mut self) -> &mut [u8] {
        self.0.as_bytes_mut()
    }
}

// H160/H256 conversions delegating to macro-generated PTH conversions
impl From<H160> for H256 {
    fn from(value: H160) -> Self {
        H256(PTH256::from(value.0))
    }
}

impl From<H256> for H160 {
    fn from(value: H256) -> Self {
        H160(PTH160::from(value.0))
    }
}

impl HashDigest for H256 {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        state.update(self.as_bytes());
    }
}

impl FromStr for H256 {
    type Err = H256ParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let hex_str = s
            .strip_prefix("0x")
            .or_else(|| s.strip_prefix("0X"))
            .unwrap_or(s);
        if hex_str.len() != 64 {
            return Err(ParseError::InvalidHex);
        }

        let mut bytes = [0u8; 32];
        for i in 0..32 {
            let hex = &hex_str[i * 2..i * 2 + 2];
            bytes[i] = u8::from_str_radix(hex, 16).map_err(|_| ParseError::InvalidHex)?;
        }
        Ok(H256(PTH256::from(bytes)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rstest::rstest;
    #[cfg(not(feature = "std"))]
    extern crate alloc;

    #[cfg(not(feature = "std"))]
    use alloc::string::ToString;
    #[cfg(not(feature = "std"))]
    use alloc::vec::Vec;

    #[test]
    fn test_h160_h256_conversions() {
        let h160_bytes = [1u8; 20];
        let h160 = H160::from_bytes(h160_bytes);

        let h256: H256 = h160.into();
        assert_eq!(&h256.as_bytes()[0..12], &[0u8; 12]);
        assert_eq!(&h256.as_bytes()[12..], &h160_bytes);

        let h256_full = H256::from_bytes([1u8; 32]);
        let h160_from_h256: H160 = h256_full.into();
        assert_eq!(h160_from_h256.as_bytes(), &h256_full.as_bytes()[12..]);
    }

    #[test]
    fn test_h160_basic_operations() {
        let bytes = [1u8; 20];
        let h160 = H160::from_bytes(bytes);
        assert_eq!(h160.as_bytes(), &bytes);

        let slice = &[2u8; 20];
        let from_slice = H160::from_slice(slice);
        assert_eq!(from_slice.as_bytes(), slice);

        let zero = H160::zero();
        assert_eq!(zero.as_bytes(), &[0u8; 20]);

        let low = H160::from_low_u64_be(0x1234);
        let mut expected = [0u8; 20];
        for (i, shift) in (0..8).rev().enumerate() {
            expected[12 + i] = ((0x1234u64 >> (shift * 8)) & 0xff) as u8;
        }
        assert_eq!(&low.as_bytes()[12..], &expected[12..]);
    }

    #[test]
    fn test_h160_conversions() {
        let bytes = [1u8; 20];
        let h160 = H160::from(bytes);
        assert_eq!(h160.as_bytes(), &bytes);

        let array: [u8; 20] = h160.into();
        assert_eq!(array, bytes);

        let vec = h160.as_bytes().to_vec();
        assert_eq!(vec.len(), 20);
        assert_eq!(vec, bytes.to_vec());

        let slice = h160.as_bytes();
        assert_eq!(slice, &bytes);
    }

    #[cfg(feature = "atomics")]
    #[test]
    fn test_h160_rlp_serialization() {
        use rlp::{Decodable, Encodable, Rlp, RlpStream};

        let h160 = H160::from_bytes([1u8; 20]);
        let mut stream = RlpStream::new();
        h160.rlp_append(&mut stream);
        let encoded = stream.out();
        let decoded = H160::decode(&Rlp::new(&encoded)).expect("Failed to decode H160 from RLP");
        assert_eq!(h160, decoded);
    }

    #[test]
    fn test_h160_serialization() {
        let h160 = H160::from_bytes([1u8; 20]);
        let mut buffer = Vec::new();
        BorshSerialize::serialize(&h160, &mut buffer).expect("Failed to serialize H160");
        let deserialized =
            H160::deserialize_reader(&mut buffer.as_slice()).expect("Failed to deserialize H160");
        assert_eq!(h160, deserialized);
    }

    #[test]
    fn test_h160_from_str() {
        let h160_str = "0x1234567890123456789012345678901234567890";
        let h160 = H160::from_str(h160_str).expect("Failed to parse H160 string");
        assert_eq!(h160.to_string(), h160_str);

        assert!(matches!(
            H160::from_str("invalid"),
            Err(H160ParseError::InvalidHex)
        ));
        assert!(matches!(
            H160::from_str("0x123"),
            Err(H160ParseError::InvalidHex)
        ));
    }

    #[test]
    fn test_h160_display() {
        let h160 = H160::from_bytes([1u8; 20]);
        let h160_str = h160.to_string();
        assert!(h160_str.starts_with("0x"));
    }

    #[test]
    fn test_h256_basic_operations() {
        let bytes = [1u8; 32];
        let h256 = H256::from_bytes(bytes);
        assert_eq!(h256.as_bytes(), &bytes);

        let slice = &[2u8; 32];
        let from_slice = H256::from_slice(slice);
        assert_eq!(from_slice.as_bytes(), slice);

        let zero = H256::zero();
        assert_eq!(zero.as_bytes(), &[0u8; 32]);

        let low_u64 = H256::from_u64(12345);

        let low_u64_bytes = 12345u64.to_le_bytes().to_vec();
        assert_eq!(&low_u64.as_bytes()[0..8], &low_u64_bytes);
    }

    #[test]
    fn test_h256_conversions() {
        let bytes = [1u8; 32];
        let h256 = H256::from(bytes);
        assert_eq!(h256.as_bytes(), &bytes);

        let array: [u8; 32] = h256.into();
        assert_eq!(array, bytes);
    }

    #[test]
    fn test_serialization() {
        let h256 = H256::from_bytes([1u8; 32]);
        let mut buffer = Vec::new();
        BorshSerialize::serialize(&h256, &mut buffer).expect("Failed to serialize H256");
        let deserialized =
            H256::deserialize_reader(&mut buffer.as_slice()).expect("Failed to deserialize H256");
        assert_eq!(h256, deserialized);
    }

    #[cfg(feature = "atomics")]
    #[test]
    fn test_rlp_serialization() {
        use rlp::{Decodable, Encodable, Rlp, RlpStream};

        let h256 = H256::from_bytes([1u8; 32]);
        let mut stream = RlpStream::new();
        h256.rlp_append(&mut stream);
        let encoded = stream.out();
        let decoded = H256::decode(&Rlp::new(&encoded)).expect("Failed to decode H256 from RLP");
        assert_eq!(h256, decoded);
    }

    #[test]
    fn test_from_str() {
        let h256_str = "0x1234567890123456789012345678901234567890123456789012345678901234";
        let h256 = H256::from_str(h256_str).expect("Failed to parse H256 string");
        assert_eq!(h256.to_string(), h256_str);

        // Test invalid strings
        assert!(matches!(
            H256::from_str("invalid"),
            Err(H256ParseError::InvalidHex)
        ));

        // Test invalid length
        assert!(matches!(
            H256::from_str("0x123"),
            Err(H256ParseError::InvalidHex)
        ));
    }

    #[test]
    fn test_display() {
        let h256 = H256::from_bytes([1u8; 32]);
        let h256_str = h256.to_string();
        assert!(h256_str.starts_with("0x"));
    }

    #[test]
    fn test_as_ref_as_mut() {
        let mut h256 = H256::from_bytes([1u8; 32]);
        let slice: &[u8] = h256.as_ref();
        assert_eq!(slice.len(), 32);
        assert_eq!(slice, &[1u8; 32]);

        let mut_slice: &mut [u8] = h256.as_mut();
        mut_slice[0] = 42;
        assert_eq!(h256.as_bytes()[0], 42);
    }

    #[rstest]
    #[case(H256::from_u64(0), 0)]
    #[case(H256::from_u64(1), 1)]
    #[case(H256::from_u64(2), 2)]
    #[case(H256::from_u64(u64::MAX), u64::MAX)]
    #[case(H256::from(crate::U256::from(u64::MAX) + crate::U256::from(1u64)), 0)]
    #[case(H256::from(crate::U256::from(u64::MAX) + crate::U256::from(2u64)), 1)]
    fn test_h256_low_u64(#[case] input: H256, #[case] expected: u64) {
        assert_eq!(input.low_u64(), expected);
    }

    #[test]
    fn test_to_endian_bytes() {
        assert_eq!(1u64.to_le_bytes(), [1, 0, 0, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn test_h256_low_u64_from_bytes() {
        // Test with a byte array to confirm little-endian interpretation
        let mut bytes = [0u8; 32];
        bytes[0] = 0xef;
        bytes[1] = 0xcd;
        bytes[2] = 0xab;
        bytes[3] = 0x90;
        bytes[4] = 0x78;
        bytes[5] = 0x56;
        bytes[6] = 0x34;
        bytes[7] = 0x12;
        bytes[8] = 0xff; // This byte should be ignored by low_u64

        let h256_from_bytes = H256::from(bytes);
        assert_eq!(h256_from_bytes.low_u64(), 0x1234567890abcdef);
    }

    #[test]
    fn test_serde_format_hex_string() {
        let hash = H256::from_bytes([
            0x12, 0x34, 0x56, 0x78, 0x9a, 0xbc, 0xde, 0xf0, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66,
            0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff, 0x00, 0x01, 0x02, 0x03, 0x04,
            0x05, 0x06, 0x07, 0x08,
        ]);

        let json = serde_json::to_string(&hash).expect("Failed to serialize");

        // The impl_fixed_hash_serde! macro serializes as a hex string with 0x prefix
        assert!(
            json.starts_with("\"0x"),
            "Expected hex string format, got: {json}"
        );
        assert!(json.ends_with('\"'), "Expected quoted string, got: {json}");

        // Verify deserialization works
        let deserialized: H256 = serde_json::from_str(&json).expect("Failed to deserialize");
        assert_eq!(hash, deserialized);
    }
}
