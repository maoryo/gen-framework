#[cfg(not(feature = "std"))]
extern crate alloc;

#[cfg(not(feature = "std"))]
use alloc::vec::Vec;
use borsh::{BorshDeserialize, BorshSerialize};
use core::cmp::Ordering;
use core::num::NonZeroU64;
use core::{fmt, ops::Sub};
use digest::Digest;
use gen_digest::HashDigest;

/// Error returned when block index arithmetic would overflow.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BlockIndexOverflow;

impl fmt::Display for BlockIndexOverflow {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "BlockIndex overflow")
    }
}

impl core::error::Error for BlockIndexOverflow {}

#[cfg(feature = "defmt")]
impl defmt::Format for BlockIndexOverflow {
    fn format(&self, f: defmt::Formatter<'_>) {
        defmt::write!(f, "BlockIndexOverflow")
    }
}

/// A monotonic index that uniquely identifies blocks in the Gen blockchain.
#[derive(
    Clone,
    Debug,
    Default,
    PartialOrd,
    Ord,
    PartialEq,
    Eq,
    Hash,
    Copy,
    BorshDeserialize,
    BorshSerialize,
)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[repr(transparent)]
pub struct BlockIndex(u64);

impl BlockIndex {
    /// Creates a new block index with the specified value.
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    /// Returns the inner numeric index value.
    pub const fn to_inner(&self) -> u64 {
        self.0
    }

    /// Returns a new block index incremented by one.
    pub fn increment_by_one(self) -> Result<Self, BlockIndexOverflow> {
        Ok(Self(self.0.checked_add(1).ok_or(BlockIndexOverflow)?))
    }

    /// Returns a new block index with `rhs` added, or `None` on overflow.
    ///
    /// # Arguments
    ///
    /// * `rhs` - The block index value to add to this block index
    ///
    /// # Returns
    ///
    /// `Some(BlockIndex)` if the addition succeeds, `None` if it would overflow.
    pub fn checked_add(&self, rhs: BlockIndex) -> Option<BlockIndex> {
        self.0.checked_add(rhs.0).map(BlockIndex)
    }

    /// Returns a new block index with `rhs` subtracted, or `None` on underflow.
    ///
    /// # Arguments
    ///
    /// * `rhs` - The block index value to subtract from this block index
    ///
    /// # Returns
    ///
    /// `Some(BlockIndex)` if the subtraction succeeds, `None` if it would underflow.
    pub fn checked_sub(&self, rhs: BlockIndex) -> Option<BlockIndex> {
        self.0.checked_sub(rhs.0).map(BlockIndex)
    }

    /// Returns the maximum possible block index (`u64::MAX`).
    pub const fn max() -> Self {
        Self(u64::MAX)
    }

    /// Converts the block index to little-endian bytes.
    pub const fn to_le_bytes(&self) -> [u8; 8] {
        self.0.to_le_bytes()
    }

    /// Returns the next block index (current index + 1).
    /// Saturates at `u64::MAX` on overflow.
    pub fn next_block(&self) -> Self {
        BlockIndex(self.0.saturating_add(1))
    }

    /// Returns the previous block index (current index - 1).
    /// Saturates at zero on underflow.
    pub fn prev_block(&self) -> Self {
        BlockIndex(self.0.saturating_sub(1))
    }

    /// Returns a vector of block indices in the range `[self, b)`.
    pub fn get_range(&self, b: BlockIndex) -> Vec<BlockIndex> {
        (self.0..b.0).map(BlockIndex).collect()
    }

    /// Converts the block index to a little-endian byte vector.
    pub fn as_le_vec(&self) -> Vec<u8> {
        self.0.to_le_bytes().to_vec()
    }

    /// Returns a new block index with `value` added, saturating at `u64::MAX`.
    pub fn saturating_add(self, value: u64) -> Self {
        Self(self.0.saturating_add(value))
    }

    /// Returns the next block index that is a multiple of the given number.
    pub fn checked_next_multiple_of(&self, n: NonZeroU64) -> Result<Self, BlockIndexOverflow> {
        Ok(BlockIndex(
            self.0
                .checked_next_multiple_of(n.get())
                .ok_or(BlockIndexOverflow)?,
        ))
    }
}

/// A sentinel value representing an invalid or uninitialized block index.
pub const INVALID_BLOCK_INDEX: BlockIndex = BlockIndex::new(u64::MAX);

impl HashDigest for BlockIndex {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        state.update(self.to_le_bytes());
    }
}

impl fmt::Display for BlockIndex {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl Sub for BlockIndex {
    type Output = u64;

    fn sub(self, other: BlockIndex) -> Self::Output {
        self.0.saturating_sub(other.0)
    }
}

impl Sub<NonZeroU64> for BlockIndex {
    type Output = BlockIndex;

    fn sub(self, other: NonZeroU64) -> Self::Output {
        BlockIndex(self.0.saturating_sub(other.get()))
    }
}

impl From<u64> for BlockIndex {
    fn from(value: u64) -> Self {
        BlockIndex(value)
    }
}

impl PartialEq<NonZeroU64> for BlockIndex {
    fn eq(&self, other: &NonZeroU64) -> bool {
        self.0 == other.get()
    }
}

impl PartialEq<BlockIndex> for NonZeroU64 {
    fn eq(&self, other: &BlockIndex) -> bool {
        other.eq(self)
    }
}

impl PartialOrd<NonZeroU64> for BlockIndex {
    fn partial_cmp(&self, other: &NonZeroU64) -> Option<Ordering> {
        Some(self.0.cmp(&other.get()))
    }
}

impl PartialOrd<BlockIndex> for NonZeroU64 {
    fn partial_cmp(&self, other: &BlockIndex) -> Option<Ordering> {
        other.partial_cmp(self).map(Ordering::reverse)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(not(feature = "std"))]
    use alloc::vec;
    #[test]
    fn increment_and_overflow() {
        let start = BlockIndex::new(u64::MAX - 1);
        let next = start
            .increment_by_one()
            .expect("Increment should not overflow");
        assert_eq!(next.to_inner(), u64::MAX);
        assert!(next.increment_by_one().is_err());
    }

    #[test]
    fn range_generation() {
        let start = BlockIndex::new(1);
        let end = BlockIndex::new(4);
        let range = start.get_range(end);
        assert_eq!(
            range,
            vec![BlockIndex::new(1), BlockIndex::new(2), BlockIndex::new(3)]
        );
    }

    #[test]
    fn default_is_zero() {
        assert_eq!(BlockIndex::default(), BlockIndex::new(0));
    }

    #[test]
    fn next_block_increments_by_one() {
        let block = BlockIndex::new(5);
        assert_eq!(block.next_block(), BlockIndex::new(6));
    }

    #[test]
    fn next_block_saturates_at_max() {
        let block = BlockIndex::new(u64::MAX);
        assert_eq!(block.next_block(), BlockIndex::new(u64::MAX));
    }

    #[test]
    fn prev_block_decrements_by_one() {
        let block = BlockIndex::new(5);
        assert_eq!(block.prev_block(), BlockIndex::new(4));
    }

    #[test]
    fn prev_block_saturates_at_zero() {
        let block = BlockIndex::new(0);
        assert_eq!(block.prev_block(), BlockIndex::new(0));
    }

    #[test]
    fn checked_add_returns_sum() {
        let a = BlockIndex::new(10);
        let b = BlockIndex::new(5);
        assert_eq!(a.checked_add(b), Some(BlockIndex::new(15)));
    }

    #[test]
    fn checked_add_returns_none_on_overflow() {
        let a = BlockIndex::new(u64::MAX);
        let b = BlockIndex::new(1);
        assert_eq!(a.checked_add(b), None);
    }

    #[test]
    fn checked_add_with_zero() {
        let a = BlockIndex::new(42);
        let zero = BlockIndex::new(0);
        assert_eq!(a.checked_add(zero), Some(BlockIndex::new(42)));
    }

    #[test]
    fn checked_add_near_max() {
        let a = BlockIndex::new(u64::MAX - 5);
        assert_eq!(
            a.checked_add(BlockIndex::new(5)),
            Some(BlockIndex::new(u64::MAX))
        );
        assert_eq!(a.checked_add(BlockIndex::new(6)), None);
    }

    #[test]
    fn saturating_add_returns_sum() {
        let a = BlockIndex::new(10);
        assert_eq!(a.saturating_add(5), BlockIndex::new(15));
    }

    #[test]
    fn saturating_add_with_zero() {
        let a = BlockIndex::new(42);
        assert_eq!(a.saturating_add(0), BlockIndex::new(42));
    }

    #[test]
    fn saturating_add_saturates_at_max() {
        let a = BlockIndex::new(u64::MAX);
        assert_eq!(a.saturating_add(1), BlockIndex::new(u64::MAX));
    }

    #[test]
    fn saturating_add_near_max() {
        let a = BlockIndex::new(u64::MAX - 5);
        assert_eq!(a.saturating_add(5), BlockIndex::new(u64::MAX));
        assert_eq!(a.saturating_add(6), BlockIndex::new(u64::MAX));
    }

    #[test]
    fn checked_sub_returns_difference() {
        let a = BlockIndex::new(10);
        let b = BlockIndex::new(3);
        assert_eq!(a.checked_sub(b), Some(BlockIndex::new(7)));
    }

    #[test]
    fn checked_sub_returns_zero_for_equal() {
        let a = BlockIndex::new(5);
        assert_eq!(a.checked_sub(a), Some(BlockIndex::new(0)));
    }

    #[test]
    fn checked_sub_returns_none_on_underflow() {
        let a = BlockIndex::new(3);
        let b = BlockIndex::new(10);
        assert_eq!(a.checked_sub(b), None);
    }

    #[test]
    fn checked_sub_with_zero() {
        let a = BlockIndex::new(42);
        let zero = BlockIndex::new(0);
        assert_eq!(a.checked_sub(zero), Some(BlockIndex::new(42)));
    }

    #[test]
    fn max_returns_u64_max() {
        assert_eq!(BlockIndex::max(), BlockIndex::new(u64::MAX));
    }

    #[test]
    fn next_multiple_of_returns_same_index_for_exact_multiple() {
        let block = BlockIndex::new(12);
        let multiple = NonZeroU64::new(3).expect("test multiple must be non-zero");

        let result = block.checked_next_multiple_of(multiple);

        assert_eq!(result, Ok(BlockIndex::new(12)));
    }

    #[test]
    fn next_multiple_of_rounds_up_when_not_exact_multiple() {
        let block = BlockIndex::new(13);
        let multiple = NonZeroU64::new(5).expect("test multiple must be non-zero");

        let result = block.checked_next_multiple_of(multiple);

        assert_eq!(result, Ok(BlockIndex::new(15)));
    }

    #[test]
    fn next_multiple_of_returns_overflow_when_rounding_exceeds_u64_max() {
        let block = BlockIndex::new(u64::MAX);
        let multiple = NonZeroU64::new(2).expect("test multiple must be non-zero");

        let result = block.checked_next_multiple_of(multiple);

        assert_eq!(result, Err(BlockIndexOverflow));
    }

    #[test]
    fn partial_eq_non_zero_u64() {
        let block = BlockIndex::new(5);
        let nz = NonZeroU64::new(5).unwrap();
        assert_eq!(block, nz);
        assert_eq!(nz, block);
        assert_ne!(block, NonZeroU64::new(6).unwrap());
    }

    #[test]
    fn sub_non_zero_u64() {
        let block = BlockIndex::new(10);
        let nz = NonZeroU64::new(3).unwrap();
        assert_eq!(block - nz, BlockIndex::new(7));
    }

    #[test]
    fn partial_ord_non_zero_u64() {
        let block = BlockIndex::new(5);
        assert!(block > NonZeroU64::new(4).unwrap());
        assert!(block < NonZeroU64::new(6).unwrap());
        assert!(NonZeroU64::new(4).unwrap() < block);
        assert!(NonZeroU64::new(6).unwrap() > block);
    }
}
