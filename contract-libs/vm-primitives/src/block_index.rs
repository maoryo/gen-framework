#[cfg(not(feature = "std"))]
extern crate alloc;

#[cfg(not(feature = "std"))]
use alloc::vec::Vec;
use borsh::{BorshDeserialize, BorshSerialize};
use core::cmp::Ordering;
use core::num::NonZeroU128;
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
pub struct BlockIndex(u128);

impl BlockIndex {
    /// Creates a new block index with the specified value.
    pub const fn new(value: u128) -> Self {
        Self(value)
    }

    /// Returns the inner numeric index value.
    pub const fn as_u128(&self) -> u128 {
        self.0
    }

    /// Returns a new block index incremented by one.
    pub fn increment_by_one(self) -> Result<Self, BlockIndexOverflow> {
        Ok(Self(self.0.checked_add(1).ok_or(BlockIndexOverflow)?))
    }

    /// Returns the difference `self - other` as a `u128`, or `None` on underflow.
    pub fn checked_sub(self, other: BlockIndex) -> Option<u128> {
        self.0.checked_sub(other.0)
    }

    /// Returns the maximum possible block index (`u128::MAX`).
    pub const fn max() -> Self {
        Self(u128::MAX)
    }

    /// Converts the block index to little-endian bytes.
    pub const fn to_le_bytes(&self) -> [u8; 16] {
        self.0.to_le_bytes()
    }

    /// Returns the next block index (current index + 1).
    /// Saturates at `u128::MAX` on overflow.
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
}

/// A sentinel value representing an invalid or uninitialized block index.
pub const INVALID_BLOCK_INDEX: BlockIndex = BlockIndex::new(u128::MAX);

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
    type Output = u128;

    fn sub(self, other: BlockIndex) -> Self::Output {
        self.0.saturating_sub(other.0)
    }
}

impl Sub<NonZeroU128> for BlockIndex {
    type Output = BlockIndex;

    fn sub(self, other: NonZeroU128) -> Self::Output {
        BlockIndex(self.0.saturating_sub(other.get()))
    }
}

impl From<u128> for BlockIndex {
    fn from(value: u128) -> Self {
        BlockIndex(value)
    }
}

impl PartialEq<NonZeroU128> for BlockIndex {
    fn eq(&self, other: &NonZeroU128) -> bool {
        self.0 == other.get()
    }
}

impl PartialEq<BlockIndex> for NonZeroU128 {
    fn eq(&self, other: &BlockIndex) -> bool {
        other.eq(self)
    }
}

impl PartialOrd<NonZeroU128> for BlockIndex {
    fn partial_cmp(&self, other: &NonZeroU128) -> Option<Ordering> {
        Some(self.0.cmp(&other.get()))
    }
}

impl PartialOrd<BlockIndex> for NonZeroU128 {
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
        let start = BlockIndex::new(u128::MAX - 1);
        let next = start
            .increment_by_one()
            .expect("Increment should not overflow");
        assert_eq!(next.as_u128(), u128::MAX);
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
        let block = BlockIndex::new(u128::MAX);
        assert_eq!(block.next_block(), BlockIndex::new(u128::MAX));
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
    fn checked_sub_returns_difference() {
        let a = BlockIndex::new(10);
        let b = BlockIndex::new(3);
        assert_eq!(a.checked_sub(b), Some(7));
    }

    #[test]
    fn checked_sub_returns_zero_for_equal() {
        let a = BlockIndex::new(5);
        assert_eq!(a.checked_sub(a), Some(0));
    }

    #[test]
    fn checked_sub_returns_none_on_underflow() {
        let a = BlockIndex::new(3);
        let b = BlockIndex::new(10);
        assert_eq!(a.checked_sub(b), None);
    }

    #[test]
    fn max_returns_u128_max() {
        assert_eq!(BlockIndex::max(), BlockIndex::new(u128::MAX));
    }

    #[test]
    fn partial_eq_non_zero_u128() {
        let block = BlockIndex::new(5);
        let nz = NonZeroU128::new(5).unwrap();
        assert_eq!(block, nz);
        assert_eq!(nz, block);
        assert_ne!(block, NonZeroU128::new(6).unwrap());
    }

    #[test]
    fn sub_non_zero_u128() {
        let block = BlockIndex::new(10);
        let nz = NonZeroU128::new(3).unwrap();
        assert_eq!(block - nz, BlockIndex::new(7));
    }

    #[test]
    fn partial_ord_non_zero_u128() {
        let block = BlockIndex::new(5);
        assert!(block > NonZeroU128::new(4).unwrap());
        assert!(block < NonZeroU128::new(6).unwrap());
        assert!(NonZeroU128::new(4).unwrap() < block);
        assert!(NonZeroU128::new(6).unwrap() > block);
    }
}
