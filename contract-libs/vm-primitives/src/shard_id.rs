use borsh::{BorshDeserialize, BorshSerialize};
use core::fmt::{self, Debug, Display, Formatter};
use core::num::NonZeroU64;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use zerocopy_derive::{FromBytes, Immutable, IntoBytes, KnownLayout, TryFromBytes};

#[cfg(feature = "atomics")]
use core::sync::atomic::{AtomicU64, Ordering};

/// Unique identifier of a shard.
///
/// This type uses an internal `NonZeroU64` with XOR encoding to enable niche optimization,
/// making `Option<ShardId>` the same size as `ShardId` (8 bytes).
/// The trade-off is that `u64::MAX` is not a valid shard ID.
/// Note: Borsh serialization will use the internal representation. Serde (JSON) will use the logical
/// value for human readability.
///
/// # Internal Representation
///
/// Internally stores `!value` (bitwise NOT) as a `NonZeroU64`. This means:
/// - Logical value 0 is stored as `u64::MAX`
/// - Logical value `u64::MAX - 1` is stored as 1
/// - Logical value `u64::MAX` would be stored as 0, which is the niche (invalid)
#[derive(
    Copy,
    Clone,
    PartialEq,
    Eq,
    Hash,
    BorshSerialize,
    BorshDeserialize,
    TryFromBytes,
    IntoBytes,
    KnownLayout,
    Immutable,
)]
#[repr(transparent)]
pub struct ShardId(NonZeroU64);

// Compile-time assertion that Option<ShardId> has the same size as ShardId
static_assertions::assert_eq_size!(ShardId, Option<ShardId>);
static_assertions::assert_eq_size!(ShardId, EncodedOptionShardId);

/// A byte-encoded representation of `Option<ShardId>` suitable for network transmission.
///
/// This type provides a zerocopy-compatible encoding where:
/// - `None` is represented as all zero bytes
/// - `Some(shard_id)` is represented using zerocopy's `IntoBytes` representation of `ShardId`
///
/// This encoding leverages `ShardId`'s niche optimization (using `NonZeroU64` internally),
/// ensuring that the all-zeros pattern uniquely represents `None`.
#[derive(Copy, Clone, PartialEq, Eq, Hash, FromBytes, IntoBytes, KnownLayout, Immutable)]
#[repr(transparent)]
pub struct EncodedOptionShardId([u8; size_of::<ShardId>()]);

impl EncodedOptionShardId {
    /// Decodes to `Option<ShardId>`.
    ///
    /// Returns `None` if the bytes are all zeros, otherwise attempts to
    /// interpret the bytes as a valid `ShardId`.
    fn to_option(self) -> Option<ShardId> {
        use zerocopy::TryFromBytes;
        ShardId::try_read_from_bytes(&self.0).ok()
    }
}

impl From<Option<ShardId>> for EncodedOptionShardId {
    fn from(opt: Option<ShardId>) -> Self {
        use zerocopy::IntoBytes;
        match opt {
            Some(id) => {
                let mut bytes = [0u8; size_of::<ShardId>()];
                // INVARIANT: as_bytes returns a slice, but we have compile_time assertions
                // guaranteeing that the slice is the same size as ShardId, so we can safely copy
                bytes.copy_from_slice(id.as_bytes());
                Self(bytes)
            }
            None => Self([0u8; size_of::<ShardId>()]),
        }
    }
}

impl From<EncodedOptionShardId> for Option<ShardId> {
    fn from(encoded: EncodedOptionShardId) -> Self {
        encoded.to_option()
    }
}

impl Debug for EncodedOptionShardId {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self.to_option() {
            Some(id) => write!(f, "{id:?}"),
            None => write!(f, "ShardId(None)"),
        }
    }
}

impl Default for EncodedOptionShardId {
    fn default() -> Self {
        Self::from(None)
    }
}

#[cfg(feature = "defmt")]
impl defmt::Format for EncodedOptionShardId {
    fn format(&self, f: defmt::Formatter<'_>) {
        match self.to_option() {
            Some(id) => defmt::write!(f, "{}", id.as_u64()),
            None => defmt::write!(f, "None"),
        }
    }
}

// Manual Ord implementation to compare by logical value (not internal representation)
impl Ord for ShardId {
    fn cmp(&self, other: &Self) -> core::cmp::Ordering {
        self.as_u64().cmp(&other.as_u64())
    }
}

impl PartialOrd for ShardId {
    fn partial_cmp(&self, other: &Self) -> Option<core::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// Errors that can occur when configuring the global shard count in host environments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShardCountError {
    /// Shard count cannot be zero.
    ZeroNotAllowed,
    /// Shard count was already set and cannot be changed.
    AlreadySet,
    /// Dynamic shard configuration is not supported in this build configuration.
    Unsupported,
}

/// Errors that can occur when creating a ShardId.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShardIdError {
    /// The value u64::MAX is reserved and cannot be used as a ShardId.
    MaxValueReserved,
}

/// Stores the configured shard count. A value of 0 means "not yet set" (uses default).
/// Since 0 is an invalid shard count, we use it as a sentinel.
#[cfg(feature = "atomics")]
static SHARD_COUNT: AtomicU64 = AtomicU64::new(0);

impl ShardId {
    /// The total number of shards in the system.
    /// This value determines how EntityIds are mapped to ShardIds via modulo operation.
    /// Right now this is a const and should not be changed once the system is deployed.
    pub const DEFAULT_SHARD_COUNT: u64 = 8192;

    /// A constant representing shard ID 0.
    ///
    /// This is useful for production code that needs a default or specific shard ID
    /// without relying on the test-only `new()` method.
    // Note: !0u64 = u64::MAX which is non-zero, so this is valid for NonZeroU64.
    pub const ZERO: Self = Self(match NonZeroU64::new(!0u64) {
        Some(nz) => nz,
        None => unreachable!(),
    });

    /// Creates a new shard ID with the specified value.
    ///
    /// # Availability
    ///
    /// This function is only available in test builds (`#[cfg(test)]`) or when the
    /// `test-utils` feature is enabled. For production code, use [`ShardId::try_new`].
    ///
    /// # Arguments
    ///
    /// * `shard_id` - The numerical identifier for the shard. Must not be `u64::MAX`.
    ///
    /// # Returns
    ///
    /// A new `ShardId` with the specified value.
    ///
    /// # Panics
    ///
    /// Panics if `shard_id` is `u64::MAX`, which is reserved for niche optimization.
    #[cfg(any(test, feature = "test-utils"))]
    pub const fn new(shard_id: u64) -> Self {
        match Self::try_new(shard_id) {
            Some(v) => v,
            None => panic!("ShardId cannot be u64::MAX (reserved for Option niche)"),
        }
    }

    /// Tries to create a new shard ID with the specified value.
    ///
    /// # Arguments
    ///
    /// * `shard_id` - The numerical identifier for the shard.
    ///
    /// # Returns
    ///
    /// `Some(ShardId)` if the value is valid, `None` if the value is `u64::MAX`.
    pub const fn try_new(shard_id: u64) -> Option<Self> {
        // Store !value internally. This means:
        // - !u64::MAX = 0, which is invalid for NonZeroU64 (the niche)
        // - All other values flip to non-zero values, valid for NonZeroU64
        match NonZeroU64::new(!shard_id) {
            Some(nz) => Some(Self(nz)),
            None => None, // shard_id was u64::MAX
        }
    }

    /// Returns the shard id as a u64 which is the underlying value.
    pub const fn as_u64(&self) -> u64 {
        // Bitwise NOT is its own inverse: !!value = value
        !self.0.get()
    }

    /// Returns the configured shard count.
    ///
    /// In host builds with the `atomics` feature enabled, this returns the value
    /// last set via [`Self::set_shard_count`], or the default if it was never set.
    ///
    /// In `no_std` VM builds without the `atomics` feature, this always returns
    /// the compile-time constant [`Self::SHARD_COUNT`].
    #[inline]
    pub fn shard_count() -> u64 {
        #[cfg(feature = "atomics")]
        {
            let count = SHARD_COUNT.load(Ordering::Acquire);
            if count == 0 {
                Self::DEFAULT_SHARD_COUNT
            } else {
                count
            }
        }

        #[cfg(not(feature = "atomics"))]
        {
            // when atomics feature is removed we need to find a way to prevent this being called inside the vm since it wont be updated with the right shard count
            unreachable!("shard count is not supported in no_std builds")
        }
    }

    /// Configures the global shard count.
    ///
    /// - The value must be greater than zero.
    /// - In host builds with `atomics` enabled, this is idempotent: subsequent calls
    ///   with the same value succeed, but calls with a different value return
    ///   [`ShardCountError::AlreadySet`].
    /// - In `no_std` VM builds without `atomics`, dynamic configuration is not
    ///   supported and this will return [`ShardCountError::Unsupported`].
    ///
    /// # Thread Safety
    ///
    /// This function is safe to call from multiple threads. The idempotent guarantee
    /// holds even under concurrent calls: if two threads race to set the same value,
    /// both will succeed; if they race to set different values, exactly one will
    /// succeed and the other will receive [`ShardCountError::AlreadySet`].
    pub fn set_shard_count(count: u64) -> Result<(), ShardCountError> {
        if count == 0 {
            return Err(ShardCountError::ZeroNotAllowed);
        }

        #[cfg(feature = "atomics")]
        {
            // Use a single CAS to atomically check-and-set. A value of 0 means "unset".
            // This avoids the race condition that would exist with separate flag + value atomics.
            match SHARD_COUNT.compare_exchange(0, count, Ordering::AcqRel, Ordering::Acquire) {
                Ok(_) => Ok(()),
                Err(current) => {
                    // Already set - check if the value matches (idempotent behavior)
                    if current == count {
                        Ok(())
                    } else {
                        Err(ShardCountError::AlreadySet)
                    }
                }
            }
        }

        #[cfg(not(feature = "atomics"))]
        {
            let _ = count;
            Err(ShardCountError::Unsupported)
        }
    }
}

impl Default for ShardId {
    fn default() -> Self {
        Self::ZERO
    }
}

impl From<u32> for ShardId {
    fn from(shard_id: u32) -> Self {
        // !u32 values are always non-zero (since !u32::MAX > 0 in u64)
        Self(NonZeroU64::new(!(shard_id as u64)).expect("!u32 is always non-zero in u64"))
    }
}

/// Infallible conversion from u64. Only available in tests.
///
/// # Panics
///
/// Panics if `shard_id` is `u64::MAX`.
#[cfg(any(test, feature = "test-utils"))]
impl From<u64> for ShardId {
    fn from(shard_id: u64) -> Self {
        Self::new(shard_id)
    }
}

/// Fallible conversion from u64. Available in production code.
#[cfg(not(any(test, feature = "test-utils")))]
impl TryFrom<u64> for ShardId {
    type Error = ShardIdError;

    fn try_from(shard_id: u64) -> Result<Self, Self::Error> {
        Self::try_new(shard_id).ok_or(ShardIdError::MaxValueReserved)
    }
}

/// Infallible conversion from usize. Only available in tests.
///
/// # Panics
///
/// Panics if `shard_id` is `u64::MAX` (possible on 64-bit platforms).
#[cfg(any(test, feature = "test-utils"))]
impl From<usize> for ShardId {
    fn from(shard_id: usize) -> Self {
        Self::new(shard_id as u64)
    }
}

/// Fallible conversion from usize. Available in production code.
#[cfg(not(any(test, feature = "test-utils")))]
impl TryFrom<usize> for ShardId {
    type Error = ShardIdError;

    fn try_from(shard_id: usize) -> Result<Self, Self::Error> {
        Self::try_new(shard_id as u64).ok_or(ShardIdError::MaxValueReserved)
    }
}

impl Debug for ShardId {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let val = self.as_u64();
        write!(f, "{val} ({val:#x})")
    }
}

impl Display for ShardId {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let val = self.as_u64();
        write!(f, "{val} ({val:#x})")
    }
}

#[cfg(feature = "defmt")]
impl defmt::Format for ShardId {
    fn format(&self, f: defmt::Formatter<'_>) {
        defmt::write!(f, "{}", self.as_u64())
    }
}

// Manual Serde implementation to serialize the logical u64 value
impl Serialize for ShardId {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        Serialize::serialize(&self.as_u64(), serializer)
    }
}

impl<'de> Deserialize<'de> for ShardId {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = <u64 as Deserialize>::deserialize(deserializer)?;
        Self::try_new(value).ok_or_else(|| {
            serde::de::Error::custom("ShardId cannot be u64::MAX (reserved for Option niche)")
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::cmp::Ordering;
    #[cfg(feature = "atomics")]
    use core::sync::atomic::Ordering as AtomicOrdering;

    #[test]
    fn option_shard_id_same_size_as_shard_id() {
        assert_eq!(size_of::<ShardId>(), size_of::<Option<ShardId>>());
    }

    #[test]
    fn shard_id_is_8_bytes() {
        assert_eq!(size_of::<ShardId>(), 8);
    }

    // Though the following 3 tests: test_shard_id_ordering_ascending, test_shard_id_ordering_edge_cases, test_shard_id_equality_same_inner_value look trivial
    // Our global block hash calculation relies on the Ord implementation of ShardId, so we want to make sure it works as expected as well as make it less fragile to future changes.

    #[test]
    fn test_shard_id_ordering_ascending() {
        let shard_0 = ShardId::new(0);
        let shard_1 = ShardId::new(1);
        let shard_2 = ShardId::new(2);
        let shard_100 = ShardId::new(100);
        let shard_max_minus_one = ShardId::new(u64::MAX - 1);

        assert!(shard_0 < shard_1);
        assert!(shard_1 < shard_2);
        assert!(shard_2 < shard_100);
        assert!(shard_100 < shard_max_minus_one);

        assert_eq!(shard_0.cmp(&shard_1), Ordering::Less);
        assert_eq!(shard_1.cmp(&shard_0), Ordering::Greater);
        assert_eq!(shard_0.cmp(&shard_0), Ordering::Equal);
    }

    #[test]
    fn test_shard_id_ordering_edge_cases() {
        // Test edge cases: zero, one, and max-1 values (max is reserved)
        let shard_zero = ShardId::new(0);
        let shard_one = ShardId::new(1);
        let shard_max_minus_one = ShardId::new(u64::MAX - 1);
        let shard_max_minus_two = ShardId::new(u64::MAX - 2);

        assert!(shard_zero < shard_one);
        assert!(shard_max_minus_two < shard_max_minus_one);
        assert!(shard_zero < shard_max_minus_one);

        // Test that ordering matches u64 ordering
        assert_eq!(
            shard_zero.as_u64() < shard_one.as_u64(),
            shard_zero < shard_one
        );
        assert_eq!(
            shard_max_minus_two.as_u64() < shard_max_minus_one.as_u64(),
            shard_max_minus_two < shard_max_minus_one
        );
    }

    #[test]
    fn test_shard_id_equality_same_inner_value() {
        let shard_1 = ShardId::new(42);
        let shard_2 = ShardId::new(42);

        assert_eq!(shard_1.as_u64(), shard_2.as_u64());

        assert_eq!(shard_1, shard_2);

        assert_eq!(shard_1.cmp(&shard_2), Ordering::Equal);
        assert_eq!(shard_2.cmp(&shard_1), Ordering::Equal);

        assert!(shard_1 >= shard_2);
        assert!(shard_1 <= shard_2);
    }

    #[test]
    fn set_shard_count_zero_returns_error() {
        assert_eq!(
            ShardId::set_shard_count(0),
            Err(ShardCountError::ZeroNotAllowed)
        );
    }

    #[test]
    fn try_new_rejects_max_value() {
        assert!(ShardId::try_new(u64::MAX).is_none());
    }

    #[test]
    fn try_new_accepts_max_minus_one() {
        let shard = ShardId::try_new(u64::MAX - 1);
        assert!(shard.is_some());
        assert_eq!(shard.expect("should be Some").as_u64(), u64::MAX - 1);
    }

    #[test]
    fn try_new_accepts_zero() {
        let shard = ShardId::try_new(0);
        assert!(shard.is_some());
        assert_eq!(shard.expect("should be Some").as_u64(), 0);
    }

    #[test]
    fn zero_constant_equals_try_new_zero() {
        let from_const = ShardId::ZERO;
        let from_try_new = ShardId::try_new(0).expect("0 is valid");
        let from_new = ShardId::new(0);

        assert_eq!(from_const, from_try_new);
        assert_eq!(from_const, from_new);
        assert_eq!(from_const.as_u64(), 0);
    }

    #[test]
    #[should_panic(expected = "ShardId cannot be u64::MAX")]
    fn new_panics_on_max_value() {
        let _ = ShardId::new(u64::MAX);
    }

    #[test]
    fn borsh_roundtrip() {
        let original = ShardId::new(12345);
        let encoded = borsh::to_vec(&original).expect("borsh encoding failed");
        let decoded: ShardId = borsh::from_slice(&encoded).expect("borsh decoding failed");
        assert_eq!(original, decoded);
    }

    #[test]
    fn borsh_rejects_zero_internal_value() {
        // Internal representation 0 corresponds to logical u64::MAX (the invalid value)
        // NonZeroU64's Borsh impl rejects 0 bytes
        let zero_bytes = 0u64.to_le_bytes();
        let result: Result<ShardId, _> = borsh::from_slice(&zero_bytes);
        assert!(result.is_err());
    }

    #[test]
    fn serde_roundtrip() {
        let original = ShardId::new(12345);
        let json = serde_json::to_string(&original).expect("serde encoding failed");
        let decoded: ShardId = serde_json::from_str(&json).expect("serde decoding failed");
        assert_eq!(original, decoded);
    }

    #[test]
    fn serde_rejects_max_value() {
        let json = serde_json::to_string(&u64::MAX).expect("serde encoding failed");
        let result: Result<ShardId, _> = serde_json::from_str(&json);
        assert!(result.is_err());
    }

    #[test]
    fn zerocopy_roundtrip() {
        use zerocopy::{IntoBytes, TryFromBytes};

        let original = ShardId::new(12345);
        let bytes = original.as_bytes();
        let decoded = ShardId::try_read_from_bytes(bytes).expect("zerocopy read failed");
        assert_eq!(original, decoded);
    }

    #[test]
    fn zerocopy_rejects_zero_bytes() {
        use zerocopy::TryFromBytes;

        // Raw bytes of 0 represent the niche value (invalid)
        let zero_bytes = [0u8; 8];
        let result = ShardId::try_read_from_bytes(&zero_bytes);
        assert!(result.is_err());
    }

    /// Tests that `set_shard_count` is idempotent for same values and rejects different values.
    ///
    /// Note: This test modifies global state. Since shard count can only be set once,
    /// we use a distinctive value and handle the case where it may already be set.
    #[test]
    #[cfg(feature = "atomics")]
    fn set_shard_count_idempotent_and_rejects_different_value() {
        // Use a distinctive value unlikely to conflict with other tests
        let test_count = 7777_u64;

        // Detect whether the shard count was ever set (0 is the sentinel for "unset")
        let was_never_set = SHARD_COUNT.load(AtomicOrdering::Acquire) == 0;

        if was_never_set {
            // Not yet set - we can test the full flow starting from the sentinel state
            // First call should succeed
            assert_eq!(ShardId::set_shard_count(test_count), Ok(()));

            // Second call with same value should succeed (idempotent)
            assert_eq!(ShardId::set_shard_count(test_count), Ok(()));

            // Third call with same value should still succeed (idempotent)
            assert_eq!(ShardId::set_shard_count(test_count), Ok(()));

            // Call with different value should fail
            assert_eq!(
                ShardId::set_shard_count(test_count.checked_add(1).expect("no overflow")),
                Err(ShardCountError::AlreadySet)
            );

            // Verify the count is actually set
            assert_eq!(ShardId::shard_count(), test_count);
        } else {
            // Already set by another test - verify idempotent behavior with current value
            let current = ShardId::shard_count();
            assert_eq!(ShardId::set_shard_count(current), Ok(()));

            // Different value should fail
            let different_value = if current == 1 { 2 } else { 1 };
            assert_eq!(
                ShardId::set_shard_count(different_value),
                Err(ShardCountError::AlreadySet)
            );
        }
    }

    #[test]
    fn encoded_option_shard_id_none_roundtrip() {
        let encoded = EncodedOptionShardId::from(None);
        let decoded: Option<ShardId> = encoded.into();
        assert_eq!(decoded, None);
    }

    #[test]
    fn encoded_option_shard_id_some_roundtrip() {
        let original = Some(ShardId::new(42));
        let encoded = EncodedOptionShardId::from(original);
        let decoded: Option<ShardId> = encoded.into();
        assert_eq!(decoded, original);
    }

    #[test]
    fn encoded_option_shard_id_zero_roundtrip() {
        let original = Some(ShardId::ZERO);
        let encoded = EncodedOptionShardId::from(original);
        let decoded: Option<ShardId> = encoded.into();
        assert_eq!(decoded, original);
    }

    #[test]
    fn encoded_option_shard_id_max_minus_one_roundtrip() {
        let original = Some(ShardId::try_new(u64::MAX - 1).expect("MAX-1 is valid"));
        let encoded = EncodedOptionShardId::from(original);
        let decoded: Option<ShardId> = encoded.into();
        assert_eq!(decoded, original);
    }

    #[test]
    fn encoded_option_shard_id_default_is_none() {
        let encoded = EncodedOptionShardId::default();
        let decoded: Option<ShardId> = encoded.into();
        assert_eq!(decoded, None);
    }

    #[test]
    fn encoded_option_shard_id_none_is_all_zeros() {
        let encoded = EncodedOptionShardId::from(None);
        assert_eq!(encoded.0, [0u8; size_of::<ShardId>()]);
    }
}
