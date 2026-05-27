//! Unique Execution ID for collision-free context storage.
//!
//! `UniqueExecutionId` is a thin wrapper around `H256` derived from hashing
//! `ActivationId` + `OperationIndexInExecution`. This ensures uniqueness per-operation
//! within an activation, preventing collisions when multiple operations run in the same activation.

use borsh::{BorshDeserialize, BorshSerialize};
use digest::Digest;
use gen_digest::HashDigest;
use serde::{Deserialize, Serialize};
use sha2::Sha256;

use crate::operation_index::OperationIndexInExecution;
use crate::{ActivationId, H256};

/// A unique identifier for an execution context within an activation.
///
/// Constructed by hashing `ActivationId` + `OperationIndexInExecution`, this type
/// provides collision-free keys for storing and resuming execution context
/// (VM state, on-finish context, account context).
///
/// Unlike `ActivationId` which identifies an activation, `UniqueExecutionId` identifies
/// a specific operation's execution context within that activation.
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    Hash,
    BorshSerialize,
    BorshDeserialize,
    Serialize,
    Deserialize,
)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[serde(transparent)]
pub struct UniqueExecutionId(H256);

impl UniqueExecutionId {
    /// Creates a new unique execution ID from an activation ID and operation index.
    ///
    /// # Arguments
    ///
    /// * `activation_id` - The activation ID
    /// * `operation_index` - The operation index within the activation
    ///
    /// # Returns
    ///
    /// A new `UniqueExecutionId` derived from hashing the inputs.
    pub fn new(activation_id: &ActivationId, operation_index: OperationIndexInExecution) -> Self {
        let mut hasher = Sha256::new();
        operation_index.hash_digest(&mut hasher);
        hasher.update(activation_id.to_array());
        Self(H256::from_slice(&hasher.finalize()))
    }
}

impl From<UniqueExecutionId> for H256 {
    fn from(id: UniqueExecutionId) -> Self {
        id.0
    }
}

impl From<H256> for UniqueExecutionId {
    fn from(hash: H256) -> Self {
        Self(hash)
    }
}

impl HashDigest for UniqueExecutionId {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        state.update(self.0.as_bytes());
    }
}

impl core::fmt::Display for UniqueExecutionId {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "UniqueExecutionId({})", self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::EntityId;

    #[test]
    fn different_operation_indices_produce_different_ids() {
        let activation_id =
            ActivationId::new(H256::from_bytes([1u8; 32]), EntityId::from_bytes([2u8; 32]));

        let id1 = UniqueExecutionId::new(&activation_id, OperationIndexInExecution::new(0));
        let id2 = UniqueExecutionId::new(&activation_id, OperationIndexInExecution::new(1));

        assert_ne!(id1, id2);
    }

    #[test]
    fn same_inputs_produce_same_id() {
        let activation_id =
            ActivationId::new(H256::from_bytes([1u8; 32]), EntityId::from_bytes([2u8; 32]));

        let id1 = UniqueExecutionId::new(&activation_id, OperationIndexInExecution::new(5));
        let id2 = UniqueExecutionId::new(&activation_id, OperationIndexInExecution::new(5));

        assert_eq!(id1, id2);
    }

    #[test]
    fn roundtrip_h256_conversion() {
        let activation_id =
            ActivationId::new(H256::from_bytes([3u8; 32]), EntityId::from_bytes([4u8; 32]));

        let original = UniqueExecutionId::new(&activation_id, OperationIndexInExecution::new(10));
        let h256: H256 = original.into();
        let recovered: UniqueExecutionId = h256.into();

        assert_eq!(original, recovered);
    }

    #[test]
    fn borsh_serialization_roundtrip() {
        let activation_id =
            ActivationId::new(H256::from_bytes([5u8; 32]), EntityId::from_bytes([6u8; 32]));

        let original = UniqueExecutionId::new(&activation_id, OperationIndexInExecution::new(7));
        let serialized = borsh::to_vec(&original).expect("serialization should succeed");
        let deserialized: UniqueExecutionId =
            borsh::from_slice(&serialized).expect("deserialization should succeed");

        assert_eq!(original, deserialized);
    }
}
