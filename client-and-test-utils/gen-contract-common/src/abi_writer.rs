//! Shared ABI JSON file writing utilities.
//!
//! This module provides common functionality for writing ABI JSON files,
//! used by both `gen-macros` (for genie contracts) and `builtin-component-macros`
//! (for native components like Account).

use std::fs;
use std::io::Write;
use std::path::Path;

use gen_contract_metadata::abi::abi_v1::AbiContract;
use serde::{Deserialize, Serialize};
use tempfile::NamedTempFile;

/// An external type referenced in the ABI that could not be resolved at macro expansion
/// time. The proc macro emits these as `Named` placeholders; `cargo-genie` resolves them
/// post-build by invoking `DescribeAbi` on the host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnresolvedAbiType {
    /// Name as it appears in the consumer's ABI (e.g. `Alpha`).
    abi_name: String,
    /// Full Rust import path segments (e.g. `["token_mock", "instance", "Alpha"]`).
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
    /// Failed to atomically rename the temporary ABI file to the target path.
    FileRename {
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
            AbiWriteError::FileRename { path, source } => {
                write!(
                    f,
                    "Failed to atomically rename ABI temp file to '{path}': {source}"
                )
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
            AbiWriteError::FileRename { source, .. } => Some(source),
        }
    }
}

/// Writes an ABI contract to a JSON file.
///
/// # Arguments
///
/// * `abi_contract` - The ABI contract to serialize
/// * `filename` - The output filename (e.g., "account.abi.json")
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
/// Creates `output_dir` if it does not already exist. If the file already exists with
/// identical content, the write is skipped to preserve the file's mtime. This prevents
/// cargo from seeing a spurious mtime change and unnecessarily recompiling downstream
/// crates that read the file via proc macros.
///
/// When a write is needed, it is atomic: content is first written to a temporary file,
/// then renamed to the target path. This prevents concurrent readers from observing a
/// truncated/empty file during `build-all`.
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

    // Skip the write if the file already exists with identical content. This preserves
    // the file's mtime so cargo's fingerprinting does not mark downstream crates as dirty.
    if let Ok(existing) = fs::read_to_string(&file_path)
        && existing == json
    {
        return Ok(());
    }

    let mut tmp_file = NamedTempFile::new_in(output_dir).map_err(|e| AbiWriteError::FileWrite {
        path: output_dir.display().to_string(),
        source: e,
    })?;

    tmp_file
        .write_all(json.as_bytes())
        .map_err(|e| AbiWriteError::FileWrite {
            path: tmp_file.path().display().to_string(),
            source: e,
        })?;

    tmp_file
        .persist(&file_path)
        .map_err(|e| AbiWriteError::FileRename {
            path: file_path.display().to_string(),
            source: e.error,
        })?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::*;

    fn unique_test_dir(prefix: &str) -> PathBuf {
        let timestamp_in_nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system time should be after unix epoch")
            .as_nanos();
        std::env::temp_dir().join(format!(
            "gen_abi_writer_{prefix}_{}_{}",
            std::process::id(),
            timestamp_in_nanos
        ))
    }

    struct TestDirGuard(PathBuf);

    impl Drop for TestDirGuard {
        fn drop(&mut self) {
            drop(fs::remove_dir_all(&self.0));
        }
    }

    #[test]
    #[expect(clippy::disallowed_methods)]
    fn skips_write_when_content_unchanged() {
        let output_dir = unique_test_dir("skip_unchanged");
        let _guard = TestDirGuard(output_dir.clone());

        let value = serde_json::json!({ "contract": "account", "version": 1 });

        // First write creates the file.
        write_json_file(&value, "test.abi.json", &output_dir).expect("first write should succeed");

        let mtime_after_first = fs::metadata(output_dir.join("test.abi.json"))
            .expect("file should exist")
            .modified()
            .expect("modified time should be available");

        // Tiny sleep so a second write would have a different mtime.
        std::thread::sleep(std::time::Duration::from_millis(50));

        // Second write with identical content should be skipped.
        write_json_file(&value, "test.abi.json", &output_dir).expect("second write should succeed");

        let mtime_after_second = fs::metadata(output_dir.join("test.abi.json"))
            .expect("file should exist")
            .modified()
            .expect("modified time should be available");

        assert_eq!(
            mtime_after_first, mtime_after_second,
            "mtime must not change when content is identical"
        );
    }

    #[test]
    fn writes_when_content_changed() {
        let output_dir = unique_test_dir("write_changed");
        let _guard = TestDirGuard(output_dir.clone());

        let value_v1 = serde_json::json!({ "contract": "account", "version": 1 });
        let value_v2 = serde_json::json!({ "contract": "account", "version": 2 });

        write_json_file(&value_v1, "test.abi.json", &output_dir)
            .expect("first write should succeed");

        let content_v1 =
            fs::read_to_string(output_dir.join("test.abi.json")).expect("file should exist");

        write_json_file(&value_v2, "test.abi.json", &output_dir)
            .expect("second write should succeed");

        let content_v2 =
            fs::read_to_string(output_dir.join("test.abi.json")).expect("file should exist");

        assert_ne!(content_v1, content_v2, "file content should be updated");
        assert!(
            content_v2.contains("\"version\": 2"),
            "file should contain new version"
        );
    }

    #[test]
    #[expect(clippy::disallowed_methods)]
    fn persist_failure_cleans_up_temporary_file() {
        let output_dir = unique_test_dir("rename_cleanup");
        fs::create_dir_all(&output_dir).expect("failed to create test output dir");
        let _guard = TestDirGuard(output_dir.clone());
        let target_path = output_dir.join("conflict.json");
        fs::create_dir_all(&target_path).expect("failed to create conflicting target directory");

        let err = write_json_file(
            &serde_json::json!({ "key": "value" }),
            "conflict.json",
            &output_dir,
        )
        .expect_err("persist should fail when target path is a directory");
        assert!(
            matches!(err, AbiWriteError::FileRename { .. }),
            "expected FileRename error, got: {err}"
        );

        let unexpected_files: Vec<_> = fs::read_dir(&output_dir)
            .expect("failed to read output dir")
            .filter_map(|entry| entry.ok())
            .filter_map(|entry| entry.file_name().to_str().map(|name| name.to_owned()))
            .filter(|name| name != "conflict.json")
            .collect();
        assert!(
            unexpected_files.is_empty(),
            "temporary files must be cleaned up after persist failure, found: {unexpected_files:?}"
        );
    }
}
