use crate::abi::abi_v1::GasLimit;
use crate::access_modifiers::AccessModifier;
use bon::Builder;
use borsh::{BorshDeserialize, BorshSerialize};
use digest::Digest;
use gen_digest::HashDigest;
use serde::{Deserialize, Serialize};

/// Gas configuration for an entry point
#[derive(
    Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
pub struct GasConfiguration {
    /// Minimum gas limit (optional)
    pub min_gas: Option<GasLimit>,
    /// Maximum gas limit (optional)
    pub max_gas: Option<GasLimit>,
}

impl GasConfiguration {
    pub fn new(min_gas: Option<GasLimit>, max_gas: Option<GasLimit>) -> Self {
        Self { min_gas, max_gas }
    }
}

impl HashDigest for GasConfiguration {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        self.min_gas.hash_digest(state);
        self.max_gas.hash_digest(state);
    }
}

#[derive(Clone, Debug, Hash, PartialEq, Eq, BorshSerialize, BorshDeserialize, Builder)]
pub struct EntryPointConfiguration {
    /// Access modifier for the entry point
    pub access_modifier: AccessModifier,
    /// Gas configuration
    pub gas_config: GasConfiguration,
    /// Whether the entry point is async
    pub is_async: bool,
}

impl HashDigest for EntryPointConfiguration {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        self.access_modifier.hash_digest(state);
        self.gas_config.hash_digest(state);
        self.is_async.hash_digest(state);
    }
}
