//! Shared ABI JSON file writing utilities.
//!
//! This module provides common functionality for writing ABI JSON files,
//! used by both `gen-macros` (for genie contracts) and `builtin-component-macros`
//! (for native components like EntityManager).

use std::fs;
use std::io::Write;
use std::path::Path;

use gen_contract_metadata::abi::abi_v1::AbiContract;
use serde::{Deserialize, Serialize};

/// An external type referenced in the ABI that could not be resolved at macro expansion
/// time. The proc macro emits these as `Named` placeholders; `cargo-genie` resolves them
/// post-build by invoking `DescribeAbi` on the host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnresolvedAbiType {
    /// Name as it appears in the consumer's ABI (e.g. `Alpha`).
    abi_name: String,
    /// Full Rust import path segments (e.g. `["token_mock", "component_refs", "Alpha"]`).
    rust_path: Vec<String>,
}

impl UnresolvedAbiType {
    pub fn new(abi_name: impl Into<String>, rust_path: Vec<String>) -> Self {
        Self {
            abi_name: abi_name.into(),
            rust_path,
        }
    }

    pub fn abi_name(&self) -> &str {
        &self.abi_name
    }

    pub fn rust_path(&self) -> &[String] {
        &self.rust_path
    }
}

/// Error type for ABI writing operations.
#[derive(Debug)]
pub enum AbiWriteError {
    /// Failed to create the output directory.
    DirectoryCreation {
        path: String,
        source: std::io::Error,
    },
    /// Failed to serialize the ABI to JSON.
    Serialization(serde_json::Error),
    /// Failed to create or write to the ABI file.
    FileWrite {
        path: String,
        source: std::io::Error,
    },
}

impl std::fmt::Display for AbiWriteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AbiWriteError::DirectoryCreation { path, source } => {
                write!(f, "Failed to create ABI directory '{path}': {source}")
            }
            AbiWriteError::Serialization(e) => {
                write!(f, "Failed to serialize ABI to JSON: {e}")
            }
            AbiWriteError::FileWrite { path, source } => {
                write!(f, "Failed to write ABI file '{path}': {source}")
            }
        }
    }
}

impl std::error::Error for AbiWriteError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            AbiWriteError::DirectoryCreation { source, .. } => Some(source),
            AbiWriteError::Serialization(e) => Some(e),
            AbiWriteError::FileWrite { source, .. } => Some(source),
        }
    }
}

/// Writes an ABI contract to a JSON file.
///
/// # Arguments
///
/// * `abi_contract` - The ABI contract to serialize
/// * `filename` - The output filename (e.g., "entity_manager.abi.json")
/// * `output_dir` - The directory to write the file to
///
/// # Errors
///
/// Returns an error if:
/// - The output directory cannot be created
/// - JSON serialization fails
/// - The file cannot be written
pub fn write_abi_json(
    abi_contract: &AbiContract,
    filename: &str,
    output_dir: &Path,
) -> Result<(), AbiWriteError> {
    write_json_file(abi_contract, filename, output_dir)
}

/// Writes any `Serialize`-able value to a pretty-printed JSON file inside `output_dir`.
///
/// Creates `output_dir` if it does not already exist.
///
/// # Arguments
///
/// * `value` - The value to serialize
/// * `filename` - The output filename (e.g., "contract_root.abi.json")
/// * `output_dir` - The directory to write the file to
///
/// # Errors
///
/// Returns an error if directory creation, serialization, or file writing fails.
pub fn write_json_file<T: Serialize + ?Sized>(
    value: &T,
    filename: &str,
    output_dir: &Path,
) -> Result<(), AbiWriteError> {
    if let Err(e) = fs::create_dir_all(output_dir) {
        return Err(AbiWriteError::DirectoryCreation {
            path: output_dir.display().to_string(),
            source: e,
        });
    }

    let mut json = serde_json::to_string_pretty(value).map_err(AbiWriteError::Serialization)?;
    json.push('\n');

    let file_path = output_dir.join(filename);
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(&file_path)
        .map_err(|e| AbiWriteError::FileWrite {
            path: file_path.display().to_string(),
            source: e,
        })?;

    file.write_all(json.as_bytes())
        .map_err(|e| AbiWriteError::FileWrite {
            path: file_path.display().to_string(),
            source: e,
        })?;

    Ok(())
}
