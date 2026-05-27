use borsh::{BorshDeserialize, BorshSerialize};
use gen_digest::HashDigest;
use sha2::Digest;

use crate::errors::IncrementError;

/// A unique identifier for an operation within an activation during execution.
///
/// This struct represents the index of an operation within an activation during
/// the execution process. It is used to track the position of an operation within
/// an activation and is crucial for maintaining proper ordering and synchronization
/// during execution.
///
/// The index is zero-based, meaning the first operation in an activation has an
/// index of 0, the second has 1, and so on. This allows for efficient lookup
/// and traversal of operations within an activation during execution.
#[derive(
    Clone, Copy, Default, Debug, Ord, PartialOrd, Eq, PartialEq, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[repr(transparent)]
pub struct OperationIndexInExecution(u32);

impl OperationIndexInExecution {
    /// Creates a new operation index with the specified value.
    ///
    /// # Arguments
    ///
    /// * `index` - The value to set for the operation index
    ///
    /// # Returns
    ///
    /// A new `OperationIndexInExecution` with the specified value
    pub const fn new(index: u32) -> Self {
        Self(index)
    }

    /// Increments the operation index by one.
    ///
    /// # Returns
    ///
    /// A `Result` containing:
    /// - `Ok(OperationIndexInExecution)` - A new operation index with value incremented by one
    /// - `Err(IncrementError<OperationIndexInExecution>)` - If incrementing would cause overflow
    pub fn increment_by_one(self) -> Result<Self, IncrementError<Self>> {
        self.0
            .checked_add(1)
            .map(Self)
            .ok_or(IncrementError { value: self })
    }

    /// Returns the numeric value of this operation index.
    pub const fn value(&self) -> u32 {
        self.0
    }
}

impl core::fmt::Display for OperationIndexInExecution {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl HashDigest for OperationIndexInExecution {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        state.update(self.0.to_le_bytes());
    }
}
