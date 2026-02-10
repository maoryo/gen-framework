//! Gas amount type for computational resource accounting.

use borsh::{BorshDeserialize, BorshSerialize};
use serde::{Deserialize, Serialize};

/// Represents an amount of computational gas units consumed or required.
///
/// Gas amounts are used throughout the Gen blockchain system to measure
/// and limit computational resource usage. Each operation consumes gas
/// based on its computational complexity, and activations have gas limits
/// to prevent infinite loops and resource exhaustion.
///
/// Gas amounts are accumulated across all operations in an activation
/// and used for fee calculation and resource accounting.
#[derive(
    Debug,
    Default,
    Clone,
    PartialOrd,
    Ord,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    Serialize,
    Deserialize,
)]
#[serde(transparent)]
pub struct GasAmount(u64);

impl GasAmount {
    /// Creates a new gas amount with the specified value.
    ///
    /// # Arguments
    ///
    /// * `value` - The number of gas units
    ///
    /// # Returns
    ///
    /// A new `GasAmount` representing the specified number of gas units
    ///
    /// # Examples
    ///
    /// ```
    /// # use vm_primitives::GasAmount;
    /// let gas = GasAmount::new(100000);
    /// ```
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    pub const fn zero() -> Self {
        Self(0)
    }

    pub fn as_u64(&self) -> u64 {
        self.0
    }

    /// Increments the gas amount by another gas amount.
    pub fn increment(&mut self, other: &Self) {
        self.0 = self.0.saturating_add(other.0);
    }

    /// Adds two gas amounts and returns the result.
    pub fn add(&self, other: &Self) -> Self {
        Self(self.0.saturating_add(other.0))
    }

    /// Multiplies the gas amount by a given factor.
    pub fn multiply(&self, factor: usize) -> Self {
        Self(self.0.saturating_mul(factor as u64))
    }
}
