use borsh::{BorshDeserialize, BorshSerialize};

use crate::ActivationId;

/// An identifier for a transaction.
/// For External activations, the transaction id is the same as the activation id.
/// For Internal activations, this will be the parent activation id that initialized the activation.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct TransactionId(ActivationId);

impl TransactionId {
    /// Creates a new transaction id from an activation id.
    pub const fn new(activation_id: ActivationId) -> Self {
        Self(activation_id)
    }

    /// Returns the transaction id as a 64-byte array.
    pub fn to_array(&self) -> [u8; 64] {
        self.0.to_array()
    }

    /// Returns a reference to the activation id.
    pub fn activation_id(&self) -> &ActivationId {
        &self.0
    }
}
