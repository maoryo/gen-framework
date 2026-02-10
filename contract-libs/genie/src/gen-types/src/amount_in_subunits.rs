use borsh::{BorshDeserialize, BorshSerialize};
use core::cmp::Ordering;
use core::fmt;
use core::ops::{Add, Mul, Sub};
use gen_contract_metadata_macros::DescribeAbi;

/// Amount in subunits (base units) for the GVM standard library. Wraps an unsigned 128-bit integer.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    Hash,
    PartialOrd,
    Ord,
    DescribeAbi,
)]
#[cfg_attr(feature = "std", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "std", serde(transparent))]
pub struct AmountInSubunits(pub u128);

impl fmt::Display for AmountInSubunits {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl AmountInSubunits {
    /// Creates a new `AmountInSubunits` from a u128 value.
    ///
    /// # Arguments
    ///
    /// * `value` - The amount value in subunits
    ///
    /// # Returns
    ///
    /// Returns a new `AmountInSubunits` instance.
    pub const fn new(value: u128) -> Self {
        AmountInSubunits(value)
    }

    /// Checked addition. Returns `None` on overflow.
    pub fn checked_add(self, other: Self) -> Option<Self> {
        self.0.checked_add(other.0).map(AmountInSubunits)
    }

    /// Checked multiplication. Returns `None` on overflow.
    pub fn checked_mul(self, other: Self) -> Option<Self> {
        self.0.checked_mul(other.0).map(AmountInSubunits)
    }

    /// Checked subtraction. Returns `None` on underflow.
    pub fn checked_sub(self, other: Self) -> Option<Self> {
        self.0.checked_sub(other.0).map(AmountInSubunits)
    }

    /// Checked division. Returns `None` on division by zero.
    pub fn checked_div(self, other: Self) -> Option<Self> {
        self.0.checked_div(other.0).map(AmountInSubunits)
    }

    /// Checked remainder. Returns `None` on division by zero.
    pub fn checked_rem(self, other: Self) -> Option<Self> {
        self.0.checked_rem(other.0).map(AmountInSubunits)
    }
}

impl Add for AmountInSubunits {
    type Output = Self;
    fn add(self, other: Self) -> Self {
        AmountInSubunits(self.0.saturating_add(other.0))
    }
}

impl Sub for AmountInSubunits {
    type Output = Self;
    fn sub(self, other: Self) -> Self {
        AmountInSubunits(self.0.saturating_sub(other.0))
    }
}

impl PartialOrd<u128> for AmountInSubunits {
    fn partial_cmp(&self, other: &u128) -> Option<Ordering> {
        self.0.partial_cmp(other)
    }
}

impl PartialEq<u128> for AmountInSubunits {
    fn eq(&self, other: &u128) -> bool {
        self.0 == *other
    }
}

impl From<u128> for AmountInSubunits {
    fn from(value: u128) -> Self {
        AmountInSubunits(value)
    }
}

impl Mul for AmountInSubunits {
    type Output = Self;
    fn mul(self, other: Self) -> Self {
        AmountInSubunits(self.0.saturating_mul(other.0))
    }
}

impl From<u64> for AmountInSubunits {
    fn from(value: u64) -> Self {
        AmountInSubunits(value as u128)
    }
}

impl From<u32> for AmountInSubunits {
    fn from(value: u32) -> Self {
        AmountInSubunits(value as u128)
    }
}
