//! RISC-V code artifact types and ABI extraction.
//!
//! This crate provides [`RiscvCodeArtifact`] and related types for representing
//! RISC-V contract binaries with embedded ABI metadata.

use gen_contract_metadata::entry_point_configuration::EntryPointConfiguration;
use gen_digest::HashDigest;
use gen_macro_runtime::read_json_from_riscv_section;
use std::collections::HashMap;
use std::fmt;

// Generate the reader function for the "abi" section
read_json_from_riscv_section!("abi");

/// Error type for ABI extraction from RISC-V code artifacts
#[derive(Debug)]
pub enum AbiExtractionError {
    /// Failed to read and parse ABI section from the contract binary
    AbiReadError(String),
    /// No entry points found in the ABI methods
    NoEntryPointsFound,
}

impl fmt::Display for AbiExtractionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AbiReadError(msg) => write!(f, "Failed to read ABI from contract bytes: {msg}"),
            Self::NoEntryPointsFound => write!(f, "No entry points found in ABI methods"),
        }
    }
}

impl std::error::Error for AbiExtractionError {}

/// RISC-V code artifact containing raw binary bytes and entry points
#[derive(Clone, Debug, PartialEq, Eq, borsh::BorshSerialize, borsh::BorshDeserialize)]
pub struct RiscvCodeArtifact {
    /// Contract or artifact name
    pub name: String,
    /// Raw RISC-V ELF bytes
    pub bytes: Vec<u8>,
    /// Entry point name to configuration
    pub entry_points: HashMap<String, EntryPointConfiguration>,
}

impl RiscvCodeArtifact {
    /// Creates a new code artifact with multiple entry points by reading from a file path
    pub fn new_with_multiple_entry_points(
        name: String,
        path: &str,
        entry_points: HashMap<String, EntryPointConfiguration>,
    ) -> Self {
        #[expect(clippy::disallowed_methods)]
        let bytes = std::fs::read(path)
            .unwrap_or_else(|e| panic!("Failed to read contract file at {path}: {e}"));

        Self {
            name,
            bytes,
            entry_points,
        }
    }

    /// Creates a new code artifact directly from bytes
    pub fn from_bytes(
        name: String,
        bytes: Vec<u8>,
        entry_points: HashMap<String, EntryPointConfiguration>,
    ) -> Self {
        Self {
            name,
            bytes,
            entry_points,
        }
    }

    /// Creates a new code artifact from bytes and extracts entry points from the ABI section.
    /// Entry points will have their access modifiers populated from the ABI.
    pub fn new_with_abi(bytes: Vec<u8>) -> Result<Self, AbiExtractionError> {
        let abi = read_abi_json_from_riscv(&bytes).map_err(AbiExtractionError::AbiReadError)?;

        let entry_points: HashMap<String, EntryPointConfiguration> = abi
            .entry_points_with_access_modifiers()
            .into_iter()
            .collect();

        if entry_points.is_empty() {
            return Err(AbiExtractionError::NoEntryPointsFound);
        }

        Ok(Self {
            name: abi.contract_name(),
            bytes,
            entry_points,
        })
    }
}

impl HashDigest for RiscvCodeArtifact {
    fn hash_digest<D: digest::Digest>(&self, state: &mut D) {
        state.update(self.name.as_bytes());
        state.update(&self.bytes);
        let mut sorted_keys: Vec<_> = self.entry_points.keys().collect();
        sorted_keys.sort();
        for key in sorted_keys {
            state.update(key.as_bytes());
            self.entry_points[key].hash_digest(state);
        }
    }
}
