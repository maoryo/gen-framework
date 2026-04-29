#[cfg(not(feature = "std"))]
use alloc::{
    string::{String, ToString},
    vec::Vec,
};

use borsh::{BorshDeserialize, BorshSerialize};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::entry_point_configuration::{EntryPointConfiguration, GasConfiguration};

pub use abi_v1::{ABI_HEADER_SIZE, ABI_MAGIC, ABI_VERSION, AbiSelfStorageSchema};

pub mod abi_v1;

/// The reserved key string used for component self-storage.
///
/// All component structs are stored under a key derived from hashing this string
/// with SHA256. Each component's storage is isolated by its component slot,
/// not by the key itself.
///
/// This constant is the single source of truth used by:
/// - `libg` for runtime storage operations
/// - `gen-macros` for ABI generation
/// - External tools for parsing stored component data
pub const GENIE_SELF_STORAGE_KEY: &str = "_genie_reserved_key_self";

/// Computes the hex-encoded SHA256 hash of a storage key string.
///
/// This function calculates `SHA256(key)` and returns the result as a
/// 64-character lowercase hex string.
///
/// External tools (indexers, explorers) can use this to compute storage
/// key hashes from key strings found in the ABI.
///
/// # Arguments
///
/// * `key` - The storage key string to hash
///
/// # Returns
///
/// A 64-character hex string representing the 32-byte SHA256 hash.
pub fn storage_key_to_hex(key: &str) -> String {
    let hash = Sha256::digest(key.as_bytes());
    hex::encode(hash)
}

/// Versioned ABI enum that can represent different ABI versions.
/// The version is determined from the binary header, not from the JSON itself.
#[cfg_attr(feature = "std", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Serialize, Deserialize, BorshSerialize, BorshDeserialize, PartialEq)]
pub enum Abi {
    /// ABI version 1
    V1(abi_v1::AbiContract),
}

impl Abi {
    /// Extract entry point names from the ABI regardless of version
    pub fn entry_points(&self) -> Vec<String> {
        match self {
            Abi::V1(contract) => contract
                .methods
                .iter()
                .map(|method| method.name.to_string())
                .collect(),
        }
    }

    /// Extract entry points with their access modifiers from the ABI
    pub fn entry_points_with_access_modifiers(&self) -> Vec<(String, EntryPointConfiguration)> {
        match self {
            Abi::V1(contract) => contract
                .methods
                .iter()
                .map(|method| {
                    let entry_point_name = method.name.to_string();
                    let gas_configuration = GasConfiguration::new(method.min_gas, method.max_gas);
                    let entry_point_configuration = EntryPointConfiguration::builder()
                        .access_modifier(method.access_modifier)
                        .gas_config(gas_configuration)
                        .is_async(method.is_async)
                        .build();
                    (entry_point_name, entry_point_configuration)
                })
                .collect::<Vec<_>>(),
        }
    }

    pub fn contract_name(&self) -> String {
        match self {
            Abi::V1(contract) => contract.contract_name.to_string(),
        }
    }

    /// Returns a reference to the contained `AbiContract` if available
    pub fn as_contract(&self) -> Option<&abi_v1::AbiContract> {
        match self {
            Abi::V1(contract) => Some(contract),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storage_key_to_hex_returns_expected_hash() {
        let hex = storage_key_to_hex("_genie_reserved_key_self");

        // Verify the hash is 64 characters (32 bytes in hex)
        assert_eq!(hex.len(), 64);

        // Verify the hash matches the expected value
        assert_eq!(
            hex,
            "54f0016766ff27b91991c1b8a028dcc5be392d0b454fd84a8ce514b75bc0a737"
        );
    }

    #[test]
    fn storage_key_to_hex_is_deterministic() {
        let hex1 = storage_key_to_hex("test_key");
        let hex2 = storage_key_to_hex("test_key");
        assert_eq!(hex1, hex2);
    }

    #[test]
    fn storage_key_to_hex_different_keys_produce_different_hashes() {
        let hex1 = storage_key_to_hex("key_one");
        let hex2 = storage_key_to_hex("key_two");
        assert_ne!(hex1, hex2);
    }
}
