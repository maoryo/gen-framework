use core::fmt;
use core::str::FromStr;

use borsh::{BorshDeserialize, BorshSerialize};
use serde::{Deserialize, Serialize};

#[cfg(feature = "std")]
use crate::ACTIVATION_ID_BYTES_LENGTH;
use crate::{ActivationId, ActivationIdParseError};

#[cfg(feature = "std")]
gen_serialization::impl_hex_json_schema!(TransactionId, ACTIVATION_ID_BYTES_LENGTH);

/// An identifier for a transaction.
/// For External activations, the transaction id is the same as the activation id.
/// For Internal activations, this will be the parent activation id that initialized the activation.
///
/// Serialized over JSON identically to [`ActivationId`] (0x-prefixed 128 hex chars).
#[derive(
    Clone,
    Copy,
    Debug,
    Hash,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    Serialize,
    Deserialize,
)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[serde(transparent)]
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

impl fmt::Display for TransactionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl FromStr for TransactionId {
    type Err = ActivationIdParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Ok(Self(s.parse()?))
    }
}
