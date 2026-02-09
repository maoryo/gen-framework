//Caused by imported macros impl_uint_rlp and construct_uint
#![expect(
    clippy::manual_div_ceil,
    reason = "construct_uint! emits manual div ceil helpers"
)]

use borsh::{BorshDeserialize, BorshSerialize};
use core::{fmt, str::FromStr};
#[cfg(feature = "atomics")]
use impl_rlp::impl_uint_rlp;
use impl_serde::impl_uint_serde;
use serde::{Deserialize, Serialize};
use uint::construct_uint;
use uint::static_assertions::const_assert_eq;
use zerocopy_derive::{FromBytes, Immutable, IntoBytes, KnownLayout};

use crate::{
    H256,
    errors::{ParseError, U256ParseError},
};

construct_uint! {
    /// 256-bit unsigned integer. this is exactly the same as primitive_types::U256 but
    /// by running the macros here, and thus avoiding the rust orphan trait rule we can own it
    #[derive(FromBytes, IntoBytes, Immutable, KnownLayout)]
    #[cfg_attr(feature = "defmt", derive(defmt::Format))]
    pub struct PTU256(4);
}

// NOTE: RLP support requires the `atomics` feature because the `rlp` crate depends on
// `bytes`, which requires atomic operations (AtomicUsize). Our target riscv32im-unknown-none-elf
// does not have atomic support ('A' extension).
//
// TODO: Once atomic instructions are supported in the transpiler (and we build for
//       riscv32ima-unknown-none-elf), remove `atomics` feature gating.
// See: https://linear.app/genlabs/issue/GVM-357/add-atomic-instructions-to-transpiler
#[cfg(feature = "atomics")]
impl_uint_rlp!(PTU256, 4);

impl_uint_serde!(PTU256, 4);

/// Wrapper around PTU256 with additional trait implementations
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Serialize,
    Default,
    Deserialize,
    PartialOrd,
    Ord,
    FromBytes,
    IntoBytes,
    Immutable,
    KnownLayout,
)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[repr(transparent)]
pub struct U256(PTU256);

impl fmt::Display for U256 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

#[cfg(feature = "atomics")]
impl rlp::Encodable for U256 {
    fn rlp_append(&self, s: &mut rlp::RlpStream) {
        self.0.rlp_append(s);
    }
}

#[cfg(feature = "atomics")]
impl rlp::Decodable for U256 {
    fn decode(rlp: &rlp::Rlp<'_>) -> Result<Self, rlp::DecoderError> {
        PTU256::decode(rlp).map(U256)
    }
}

impl BorshSerialize for U256 {
    fn serialize<W: borsh::io::Write>(&self, writer: &mut W) -> borsh::io::Result<()> {
        let bytes = self.to_little_endian();
        writer.write_all(&bytes)
    }
}

impl BorshDeserialize for U256 {
    fn deserialize_reader<R: borsh::io::Read>(reader: &mut R) -> borsh::io::Result<Self> {
        let mut bytes = [0u8; 32];
        reader.read_exact(&mut bytes)?;
        Ok(U256::from_little_endian(&bytes))
    }
}

// From implementations for primitives
impl From<u8> for U256 {
    fn from(value: u8) -> Self {
        U256(PTU256::from(value))
    }
}

impl From<u16> for U256 {
    fn from(value: u16) -> Self {
        U256(PTU256::from(value))
    }
}

impl From<u32> for U256 {
    fn from(value: u32) -> Self {
        U256(PTU256::from(value))
    }
}

impl From<u64> for U256 {
    fn from(value: u64) -> Self {
        U256(PTU256::from(value))
    }
}

impl From<u128> for U256 {
    fn from(value: u128) -> Self {
        U256(PTU256::from(value))
    }
}

impl From<usize> for U256 {
    fn from(value: usize) -> Self {
        U256(PTU256::from(value))
    }
}

impl From<i8> for U256 {
    fn from(value: i8) -> Self {
        U256(PTU256::from(value as u64))
    }
}

impl From<i16> for U256 {
    fn from(value: i16) -> Self {
        U256(PTU256::from(value as u64))
    }
}

impl From<i32> for U256 {
    fn from(value: i32) -> Self {
        U256(PTU256::from(value as u64))
    }
}

impl From<i64> for U256 {
    fn from(value: i64) -> Self {
        U256(PTU256::from(value as u64))
    }
}

impl From<i128> for U256 {
    fn from(value: i128) -> Self {
        U256(PTU256::from(value as u128))
    }
}

impl From<isize> for U256 {
    fn from(value: isize) -> Self {
        U256(PTU256::from(value as u64))
    }
}

// Additional U256 methods
impl U256 {
    /// Create a zero value
    pub const fn zero() -> Self {
        U256(PTU256::zero())
    }

    /// Create a one value
    pub const fn one() -> Self {
        U256(PTU256::one())
    }

    /// Return the maximum value
    pub const fn max_value() -> Self {
        U256(PTU256::max_value())
    }

    /// Create from big-endian bytes
    pub fn from_big_endian(bytes: &[u8]) -> Self {
        U256(PTU256::from_big_endian(bytes))
    }

    /// Create from little-endian bytes
    pub fn from_little_endian(bytes: &[u8]) -> Self {
        U256(PTU256::from_little_endian(bytes))
    }

    /// Convert to big-endian bytes
    pub fn to_big_endian(&self) -> [u8; 32] {
        self.0.to_big_endian()
    }

    /// Convert to little-endian bytes
    pub fn to_little_endian(&self) -> [u8; 32] {
        self.0.to_little_endian()
    }

    /// Convert to u64.
    ///
    /// # Panics
    /// Panics if the number is larger than u64::MAX.
    pub fn as_u64(&self) -> u64 {
        self.0.as_u64()
    }

    /// Create U256 from a decimal string
    ///
    /// # Errors
    /// Returns a `U256ParseError` if the string is not a valid decimal representation of U256
    pub fn from_dec_str(s: &str) -> Result<Self, U256ParseError> {
        if s.is_empty() {
            return Err(ParseError::EmptyString);
        }

        // Check for invalid characters first
        if !s.chars().all(|c| c.is_ascii_digit()) {
            return Err(ParseError::InvalidCharacter);
        }

        PTU256::from_dec_str(s)
            .map(U256)
            .map_err(|_| ParseError::InvalidFormat)
    }

    /// Returns the low 128 bits as u128
    pub fn low_u128(&self) -> u128 {
        self.0.low_u128()
    }

    /// Returns the low 64 bits as u64
    pub fn low_u64(&self) -> u64 {
        self.0.low_u64()
    }

    /// Returns true if the value is zero
    pub fn is_zero(&self) -> bool {
        self.0.is_zero()
    }

    /// Checked addition. Returns None if overflow occurred.
    pub fn checked_add(&self, other: Self) -> Option<Self> {
        self.0.checked_add(other.0).map(U256)
    }

    /// Checked subtraction. Returns None if overflow occurred.
    pub fn checked_sub(&self, other: Self) -> Option<Self> {
        self.0.checked_sub(other.0).map(U256)
    }

    /// Checked multiplication. Returns None if overflow occurred.
    pub fn checked_mul(&self, other: Self) -> Option<Self> {
        self.0.checked_mul(other.0).map(U256)
    }

    /// Checked division. Returns None if the divisor is zero.
    pub fn checked_div(&self, other: Self) -> Option<Self> {
        self.0.checked_div(other.0).map(U256)
    }

    /// Checked remainder. Returns None if the divisor is zero.
    pub fn checked_rem(&self, other: Self) -> Option<Self> {
        self.0.checked_rem(other.0).map(U256)
    }

    /// Return the minimum of two U256 values
    pub fn min(self, other: Self) -> Self {
        U256(self.0.min(other.0))
    }

    /// Get the underlying bytes as an array (zero-copy, native-endian format)
    ///
    /// The cast is safe because:
    /// 1. Both [u64; 4] and [u8; 32] are exactly 32 bytes in size
    /// 2. We're only reading the memory, not modifying it
    /// 3. The memory layout is compatible for reading as bytes
    /// 4. The lifetime of the returned reference is tied to `self`
    pub fn as_array(&self) -> &[u8; 32] {
        // compile-time check that the size of PTU256 is 32 bytes
        const_assert_eq!(size_of::<PTU256>(), 32);
        bytemuck::cast_ref(&self.0.0)
    }

    #[cfg(target_endian = "little")]
    /// Get the underlying bytes as an array (zero-copy, little-endian format)
    pub fn as_array_le(&self) -> &[u8; 32] {
        self.as_array()
    }

    #[cfg(target_endian = "big")]
    /// Get the underlying bytes as an array (zero-copy, little-endian format)
    pub fn as_array_le(&self) -> &[u8; 32] {
        compile_error!("U256::as_array_le is only supported on little-endian targets");
    }
}

// Bitwise operations for U256
impl core::ops::BitAnd for U256 {
    type Output = Self;

    fn bitand(self, other: Self) -> Self::Output {
        U256(self.0 & other.0)
    }
}

impl core::ops::BitAnd<&U256> for U256 {
    type Output = Self;

    fn bitand(self, other: &Self) -> Self::Output {
        U256(self.0 & other.0)
    }
}

impl core::ops::BitAnd<U256> for &U256 {
    type Output = U256;

    fn bitand(self, other: U256) -> Self::Output {
        U256(self.0 & other.0)
    }
}

impl core::ops::BitAnd<&U256> for &U256 {
    type Output = U256;

    fn bitand(self, other: &U256) -> Self::Output {
        U256(self.0 & other.0)
    }
}

impl core::ops::BitOr for U256 {
    type Output = Self;

    fn bitor(self, other: Self) -> Self::Output {
        U256(self.0 | other.0)
    }
}

impl core::ops::BitOr<&U256> for U256 {
    type Output = Self;

    fn bitor(self, other: &Self) -> Self::Output {
        U256(self.0 | other.0)
    }
}

impl core::ops::BitOr<U256> for &U256 {
    type Output = U256;

    fn bitor(self, other: U256) -> Self::Output {
        U256(self.0 | other.0)
    }
}

impl core::ops::BitOr<&U256> for &U256 {
    type Output = U256;

    fn bitor(self, other: &U256) -> Self::Output {
        U256(self.0 | other.0)
    }
}

impl core::ops::BitXor for U256 {
    type Output = Self;

    fn bitxor(self, other: Self) -> Self::Output {
        U256(self.0 ^ other.0)
    }
}

impl core::ops::BitXor<&U256> for U256 {
    type Output = Self;

    fn bitxor(self, other: &Self) -> Self::Output {
        U256(self.0 ^ other.0)
    }
}

impl core::ops::BitXor<U256> for &U256 {
    type Output = U256;

    fn bitxor(self, other: U256) -> Self::Output {
        U256(self.0 ^ other.0)
    }
}

impl core::ops::BitXor<&U256> for &U256 {
    type Output = U256;

    fn bitxor(self, other: &U256) -> Self::Output {
        U256(self.0 ^ other.0)
    }
}

impl core::ops::Not for U256 {
    type Output = Self;

    fn not(self) -> Self::Output {
        U256(!self.0)
    }
}

impl core::ops::Not for &U256 {
    type Output = U256;

    fn not(self) -> Self::Output {
        U256(!self.0)
    }
}

// Arithmetic operations
impl core::ops::Add for U256 {
    type Output = Self;

    fn add(self, other: Self) -> Self::Output {
        U256(self.0 + other.0)
    }
}

impl core::ops::Add<&U256> for U256 {
    type Output = Self;

    fn add(self, other: &Self) -> Self::Output {
        U256(self.0 + other.0)
    }
}

impl core::ops::Add<U256> for &U256 {
    type Output = U256;

    fn add(self, other: U256) -> Self::Output {
        U256(self.0 + other.0)
    }
}

impl core::ops::Add<&U256> for &U256 {
    type Output = U256;

    fn add(self, other: &U256) -> Self::Output {
        U256(self.0 + other.0)
    }
}

impl core::ops::Sub for U256 {
    type Output = Self;

    fn sub(self, other: Self) -> Self::Output {
        U256(self.0 - other.0)
    }
}

impl core::ops::Sub<&U256> for U256 {
    type Output = Self;

    fn sub(self, other: &Self) -> Self::Output {
        U256(self.0 - other.0)
    }
}

impl core::ops::Sub<U256> for &U256 {
    type Output = U256;

    fn sub(self, other: U256) -> Self::Output {
        U256(self.0 - other.0)
    }
}

impl core::ops::Sub<&U256> for &U256 {
    type Output = U256;

    fn sub(self, other: &U256) -> Self::Output {
        U256(self.0 - other.0)
    }
}

impl core::ops::Mul for U256 {
    type Output = Self;

    fn mul(self, other: Self) -> Self::Output {
        U256(self.0 * other.0)
    }
}

impl core::ops::Div for U256 {
    type Output = Self;

    fn div(self, other: Self) -> Self::Output {
        U256(self.0 / other.0)
    }
}

impl core::ops::Rem for U256 {
    type Output = Self;

    fn rem(self, other: Self) -> Self::Output {
        U256(self.0 % other.0)
    }
}

impl core::ops::AddAssign for U256 {
    fn add_assign(&mut self, other: Self) {
        self.0 += other.0;
    }
}

impl core::ops::AddAssign<&U256> for U256 {
    fn add_assign(&mut self, other: &Self) {
        self.0 += other.0;
    }
}

impl core::ops::SubAssign for U256 {
    fn sub_assign(&mut self, other: Self) {
        self.0 -= other.0;
    }
}

impl core::ops::SubAssign<&U256> for U256 {
    fn sub_assign(&mut self, other: &Self) {
        self.0 -= other.0;
    }
}

impl core::ops::BitAndAssign for U256 {
    fn bitand_assign(&mut self, other: Self) {
        self.0 &= other.0;
    }
}

impl core::ops::BitAndAssign<&U256> for U256 {
    fn bitand_assign(&mut self, other: &Self) {
        self.0 &= other.0;
    }
}

impl core::ops::BitOrAssign for U256 {
    fn bitor_assign(&mut self, other: Self) {
        self.0 |= other.0;
    }
}

impl core::ops::BitOrAssign<&U256> for U256 {
    fn bitor_assign(&mut self, other: &Self) {
        self.0 |= other.0;
    }
}

impl core::ops::BitXorAssign for U256 {
    fn bitxor_assign(&mut self, other: Self) {
        self.0 ^= other.0;
    }
}

impl core::ops::BitXorAssign<&U256> for U256 {
    fn bitxor_assign(&mut self, other: &Self) {
        self.0 ^= other.0;
    }
}

impl core::ops::Shl<u32> for U256 {
    type Output = Self;

    fn shl(self, other: u32) -> Self::Output {
        U256(self.0 << other)
    }
}

impl core::ops::Shl<u32> for &U256 {
    type Output = U256;

    fn shl(self, other: u32) -> Self::Output {
        U256(self.0 << other)
    }
}

impl core::ops::Shl<usize> for U256 {
    type Output = Self;

    fn shl(self, other: usize) -> Self::Output {
        U256(self.0 << other)
    }
}

impl core::ops::Shl<usize> for &U256 {
    type Output = U256;

    fn shl(self, other: usize) -> Self::Output {
        U256(self.0 << other)
    }
}

impl core::ops::Shl<u64> for U256 {
    type Output = Self;

    fn shl(self, other: u64) -> Self::Output {
        U256(self.0 << other)
    }
}

impl core::ops::Shl<u64> for &U256 {
    type Output = U256;

    fn shl(self, other: u64) -> Self::Output {
        U256(self.0 << other)
    }
}

impl core::ops::Shr<u32> for U256 {
    type Output = Self;

    fn shr(self, other: u32) -> Self::Output {
        U256(self.0 >> other)
    }
}

impl core::ops::Shr<u32> for &U256 {
    type Output = U256;

    fn shr(self, other: u32) -> Self::Output {
        U256(self.0 >> other)
    }
}

impl core::ops::Shr<usize> for U256 {
    type Output = Self;

    fn shr(self, other: usize) -> Self::Output {
        U256(self.0 >> other)
    }
}

impl core::ops::Shr<usize> for &U256 {
    type Output = U256;

    fn shr(self, other: usize) -> Self::Output {
        U256(self.0 >> other)
    }
}

impl core::ops::ShlAssign<u32> for U256 {
    fn shl_assign(&mut self, other: u32) {
        self.0 <<= other;
    }
}

impl core::ops::ShlAssign<usize> for U256 {
    fn shl_assign(&mut self, other: usize) {
        self.0 <<= other;
    }
}

impl core::ops::ShlAssign<u64> for U256 {
    fn shl_assign(&mut self, other: u64) {
        self.0 <<= other;
    }
}

impl core::ops::ShrAssign<u32> for U256 {
    fn shr_assign(&mut self, other: u32) {
        self.0 >>= other;
    }
}

impl core::ops::ShrAssign<usize> for U256 {
    fn shr_assign(&mut self, other: usize) {
        self.0 >>= other;
    }
}

// Add implementations for integer primitives
impl core::ops::Add<u8> for U256 {
    type Output = Self;

    fn add(self, other: u8) -> Self::Output {
        U256(self.0 + other)
    }
}

impl core::ops::Add<u16> for U256 {
    type Output = Self;

    fn add(self, other: u16) -> Self::Output {
        U256(self.0 + other)
    }
}

impl core::ops::Add<u32> for U256 {
    type Output = Self;

    fn add(self, other: u32) -> Self::Output {
        U256(self.0 + other)
    }
}

impl core::ops::Add<u64> for U256 {
    type Output = Self;

    fn add(self, other: u64) -> Self::Output {
        U256(self.0 + other)
    }
}

impl core::ops::Add<usize> for U256 {
    type Output = Self;

    fn add(self, other: usize) -> Self::Output {
        U256(self.0 + other)
    }
}

impl core::ops::Add<i32> for U256 {
    type Output = Self;

    fn add(self, other: i32) -> Self::Output {
        U256(self.0 + other)
    }
}

impl core::ops::Add<i64> for U256 {
    type Output = Self;

    fn add(self, other: i64) -> Self::Output {
        U256(self.0 + other)
    }
}

// Sub implementations for integer primitives
impl core::ops::Sub<u8> for U256 {
    type Output = Self;

    fn sub(self, other: u8) -> Self::Output {
        U256(self.0 - other)
    }
}

impl core::ops::Sub<u16> for U256 {
    type Output = Self;

    fn sub(self, other: u16) -> Self::Output {
        U256(self.0 - other)
    }
}

impl core::ops::Sub<u32> for U256 {
    type Output = Self;

    fn sub(self, other: u32) -> Self::Output {
        U256(self.0 - other)
    }
}

impl core::ops::Sub<u64> for U256 {
    type Output = Self;

    fn sub(self, other: u64) -> Self::Output {
        U256(self.0 - other)
    }
}

impl core::ops::Sub<usize> for U256 {
    type Output = Self;

    fn sub(self, other: usize) -> Self::Output {
        U256(self.0 - other)
    }
}

impl core::ops::Sub<i32> for U256 {
    type Output = Self;

    fn sub(self, other: i32) -> Self::Output {
        U256(self.0 - other)
    }
}

impl core::ops::Sub<i64> for U256 {
    type Output = Self;

    fn sub(self, other: i64) -> Self::Output {
        U256(self.0 - other)
    }
}

// Conversions between U256 and H256
impl From<U256> for H256 {
    fn from(value: U256) -> Self {
        H256::from_bytes(value.to_little_endian())
    }
}

impl From<H256> for U256 {
    fn from(value: H256) -> Self {
        U256::from_little_endian(value.as_bytes())
    }
}

impl FromStr for U256 {
    type Err = U256ParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        PTU256::from_str(s)
            .map(U256)
            .map_err(|_| ParseError::InvalidHex)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(not(feature = "std"))]
    extern crate alloc;
    #[cfg(not(feature = "std"))]
    use alloc::string::ToString;
    #[cfg(not(feature = "std"))]
    use alloc::vec::Vec;

    #[test]
    fn test_u256_basic_operations() {
        let zero = U256::zero();
        let one = U256::one();
        let five = U256::from(5u32);
        let ten = U256::from(10u32);

        assert_eq!(zero, U256::from(0u32));
        assert_eq!(one, U256::from(1u32));
        assert!(zero.is_zero());
        assert!(!one.is_zero());
        assert!(!five.is_zero());

        // Arithmetic operations
        assert_eq!(five + five, ten);
        assert_eq!(ten - five, five);

        // Bitwise operations
        assert_eq!(five & U256::from(3u32), U256::from(1u32));
        assert_eq!(five | U256::from(3u32), U256::from(7u32));
        assert_eq!(five ^ U256::from(3u32), U256::from(6u32));

        // Shift operations
        assert_eq!(five << 1u32, U256::from(10u32));
        assert_eq!(ten >> 1u32, U256::from(5u32));
    }

    #[test]
    fn test_u256_conversions() {
        let u8_val = U256::from(255u8);
        let u16_val = U256::from(65535u16);
        let u32_val = U256::from(4294967295u32);
        let u64_val = U256::from(18446744073709551615u64);
        let u128_val = U256::from(340282366920938463463374607431768211455u128);

        assert_eq!(u8_val.as_u64(), 255);
        assert_eq!(u16_val.as_u64(), 65535);
        assert_eq!(u32_val.as_u64(), 4294967295);
        assert_eq!(u64_val.as_u64(), 18446744073709551615);
        assert_eq!(u128_val.low_u128(), 340282366920938463463374607431768211455);
    }

    #[test]
    fn test_u256_byte_operations() {
        let original = U256::from(0x1234567890abcdefu64);
        let bytes = original.to_little_endian();
        let reconstructed = U256::from_little_endian(&bytes);
        assert_eq!(original, reconstructed);

        let big_endian = original.to_big_endian();
        let little_endian = original.to_little_endian();
        let from_big = U256::from_big_endian(&big_endian);
        let from_little = U256::from_little_endian(&little_endian);
        assert_eq!(original, from_big);
        assert_eq!(original, from_little);
    }

    #[test]
    fn test_u256_from_dec_str() {
        let valid_str = "123456789";
        let parsed = U256::from_dec_str(valid_str).expect("Failed to parse valid decimal string");
        assert_eq!(parsed, U256::from(123456789u64));

        let invalid_str = "not_a_number";
        assert!(U256::from_dec_str(invalid_str).is_err());
    }

    #[test]
    fn test_serialization() {
        // Test Borsh serialization
        let u256 = U256::from(12345u64);
        let mut buffer = Vec::new();
        BorshSerialize::serialize(&u256, &mut buffer).expect("Failed to serialize U256");
        let deserialized =
            U256::deserialize_reader(&mut buffer.as_slice()).expect("Failed to deserialize U256");
        assert_eq!(u256, deserialized);
    }

    #[cfg(feature = "atomics")]
    #[test]
    fn test_rlp_serialization() {
        use rlp::{Decodable, Encodable, Rlp, RlpStream};

        let u256 = U256::from(12345u64);
        let mut stream = RlpStream::new();
        u256.rlp_append(&mut stream);
        let encoded = stream.out();
        let decoded = U256::decode(&Rlp::new(&encoded)).expect("Failed to decode U256 from RLP");
        assert_eq!(u256, decoded);
    }

    #[test]
    fn test_display() {
        let u256 = U256::from(12345u64);
        assert_eq!(u256.to_string(), "12345");
    }

    #[test]
    fn test_u256_arithmetic_with_references() {
        let a = U256::from(10u32);
        let b = U256::from(5u32);
        let c = U256::from(3u32);

        // Test operations with references
        assert_eq!(a + b, U256::from(15u32));
        assert_eq!(a - b, U256::from(5u32));
        assert_eq!(a & c, U256::from(2u32));
        assert_eq!(a | c, U256::from(11u32));
        assert_eq!(a ^ c, U256::from(9u32));
    }

    #[test]
    fn test_u256_assign_operations() {
        let mut a = U256::from(10u32);
        let b = U256::from(5u32);

        a += b;
        assert_eq!(a, U256::from(15u32));

        a -= b;
        assert_eq!(a, U256::from(10u32));

        a &= b;
        assert_eq!(a, U256::from(0u32));

        a = U256::from(10u32);
        a |= b;
        assert_eq!(a, U256::from(15u32));

        a = U256::from(10u32);
        a ^= b;
        assert_eq!(a, U256::from(15u32));
    }

    #[test]
    fn test_u256_shift_assign() {
        let mut a = U256::from(10u32);
        a <<= 1u32;
        assert_eq!(a, U256::from(20u32));

        a >>= 1u32;
        assert_eq!(a, U256::from(10u32));
    }

    #[test]
    fn test_u256_not_operation() {
        let a = U256::from(0u32);
        let not_a = !a;
        // Use a more reasonable value for testing
        assert_eq!(not_a, U256::from_big_endian(&[0xffu8; 32]));

        let b = U256::from(0xffffffffu32);
        let not_b = !b;
        // Test that the lower 32 bits are zeroed
        assert_eq!(not_b & U256::from(0xffffffffu32), U256::from(0u32));
    }

    #[test]
    #[should_panic(expected = "Integer overflow when casting to u64")]
    fn test_u256_overflow_panic() {
        // Create a U256 that exceeds u64::MAX
        let large_u256 = U256::from_big_endian(&[0xffu8; 32]);

        // This should panic because the value is larger than u64::MAX
        let _result = large_u256.as_u64();
    }

    #[test]
    fn test_u256_checked_operations() {
        let max_u256 = U256::from_big_endian(&[0xffu8; 32]);
        let one = U256::from(1u32);

        // Test checked_add - should return None on overflow
        assert_eq!(max_u256.0.checked_add(one.0), None);

        // Test normal addition that doesn't overflow
        let small = U256::from(100u32);
        let result = small.0.checked_add(U256::from(200u32).0);
        assert_eq!(result, Some(U256::from(300u32).0));

        // Test checked_sub
        assert_eq!(
            U256::from(100u32).0.checked_sub(U256::from(50u32).0),
            Some(U256::from(50u32).0)
        );
        assert_eq!(U256::from(50u32).0.checked_sub(U256::from(100u32).0), None);

        // Test checked_mul
        let large = U256::from(0xffffffffu32);
        assert_eq!(
            large.0.checked_mul(U256::from(2u32).0),
            Some(large.0 + large.0)
        );

        // Test checked_div
        assert_eq!(
            U256::from(100u32).0.checked_div(U256::from(2u32).0),
            Some(U256::from(50u32).0)
        );
        assert_eq!(U256::from(100u32).0.checked_div(U256::from(0u32).0), None);
    }

    #[test]
    fn test_u256_checked_methods() {
        let max_u256 = U256::from_big_endian(&[0xffu8; 32]);
        let one = U256::from(1u32);
        let hundred = U256::from(100u32);
        let two = U256::from(2u32);
        let zero = U256::from(0u32);

        // Test checked_add method
        assert_eq!(max_u256.checked_add(one), None);
        assert_eq!(hundred.checked_add(hundred), Some(U256::from(200u32)));

        // Test checked_sub method
        assert_eq!(
            hundred.checked_sub(U256::from(50u32)),
            Some(U256::from(50u32))
        );
        assert_eq!(U256::from(50u32).checked_sub(hundred), None);

        // Test checked_mul method
        assert_eq!(hundred.checked_mul(two), Some(U256::from(200u32)));

        // Test checked_div method
        assert_eq!(hundred.checked_div(two), Some(U256::from(50u32)));
        assert_eq!(hundred.checked_div(zero), None);

        // Test checked_rem method
        assert_eq!(
            hundred.checked_rem(U256::from(3u32)),
            Some(U256::from(1u32))
        );
        assert_eq!(hundred.checked_rem(zero), None);
    }

    #[test]
    fn test_u256_as_array() {
        let u256 = U256::from(0x1234567890abcdefu64);
        let array_ref = u256.as_array();

        // The as_array method returns a reference to little-endian bytes
        let expected = u256.to_little_endian();
        assert_eq!(*array_ref, expected);

        // Test with zero
        let zero = U256::zero();
        let zero_array_ref = zero.as_array();
        assert_eq!(*zero_array_ref, [0u8; 32]);

        // Test with a large value
        let large = U256::from_little_endian(&[0xffu8; 32]);
        let large_array_ref = large.as_array();
        assert_eq!(*large_array_ref, large.to_little_endian());

        // Test that it's actually zero-copy (same memory location)
        let u256_2 = U256::from(0x1234567890abcdefu64);
        #[expect(trivial_casts)]
        let array_ref_1 = u256_2.as_array() as *const [u8; 32];
        #[expect(trivial_casts)]
        let array_ref_2 = u256_2.as_array() as *const [u8; 32];
        assert_eq!(array_ref_1, array_ref_2);
    }
}
