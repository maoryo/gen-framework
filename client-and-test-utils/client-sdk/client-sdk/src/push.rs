//! Push contract code artifacts to the Account.
//!
//! This module provides functionality to read contract artifacts from a manifest file
//! and create an activation payload for pushing code to the Account.

use bytes::Bytes;
use ecalls::types::ACCOUNT_PUSH_FUNC;
use gen_contract_metadata::artifacts_manifest::ContractArtifactsManifest;
use gen_riscv_artifact::RiscvCodeArtifact;
use gen_rpc_client::types::Base64Bytes;
use gen_rpc_wire::{
    EXTERNAL_ACTIVATION_PAYLOAD_ENCODING_VERSION, EXTERNAL_ACTIVATION_VERSION,
    ExternalActivationHeader, default_external_activation_valid_until_block,
};
use std::path::{Path, PathBuf};
use thiserror::Error;
use tokio::fs::read;
use vm_primitives::{
    external_activation::ChainId,
    gvm::{
        ComponentTypeIndex, ContractVersion, GvmComponentCodeId, GvmComponentHeader,
        GvmComponentId, GvmComponentIndex, GvmContract, GvmPushIndex,
    },
};

use crate::abi_verification::{AbiVerificationError, verify_embedded_abi_from_bytes};
use crate::errors::{Result, SdkError};
use crate::gen_signer::EddsaSigner;

const PLACEHOLDER_EXTERNAL_ACTIVATION_CHAIN_ID: ChainId = ChainId::new(1);

/// Error type for push operations.
#[derive(Debug, Error)]
pub enum PushError {
    /// File does not exist.
    #[error(
        "file does not exist: {0}\nhelp: check the path and ensure the file is generated (e.g. via `gen genie build`)\nhelp: if this is a manifest path from a generated protocol module, verify `MANIFEST_PATH` is correct for the crate"
    )]
    FileNotFound(PathBuf),

    /// Path is not a file (e.g., it's a directory).
    #[error("path is not a file: {0}\nhelp: pass a path to a manifest JSON file, not a directory")]
    NotAFile(PathBuf),

    /// Failed to read the manifest file.
    #[error(
        "failed to read manifest file {0}: {1}\nhelp: ensure the manifest JSON is readable and the path is correct"
    )]
    ReadManifestFailed(PathBuf, std::io::Error),

    /// Failed to parse the manifest JSON.
    #[error(
        "failed to parse manifest JSON from {0}: {1}\nhelp: regenerate the manifest (e.g. with `gen genie build`) or fix the file contents"
    )]
    ParseManifestFailed(PathBuf, serde_json::Error),

    /// Manifest file content is not valid UTF-8.
    #[error(
        "manifest file is not valid UTF-8: {0}: {1}\nhelp: ensure the manifest is a UTF-8 encoded JSON file"
    )]
    ManifestNotUtf8(PathBuf, std::string::FromUtf8Error),

    /// Manifest contains no modules.
    #[error(
        "manifest contains no modules - at least one module is required\nhelp: regenerate the manifest; it should include a non-empty `modules` array"
    )]
    EmptyManifest,

    /// Push payload was constructed without any code artifacts.
    #[error(
        "push requires at least one code artifact\nhelp: provide a non-empty artifact bundle before building the push payload"
    )]
    EmptyArtifacts,

    /// Role indices are not contiguous starting at 0.
    #[error(
        "manifest role_index values must be contiguous starting at 0; got {0:?}\nhelp: regenerate the manifest; role indices should be 0..N without gaps"
    )]
    NonContiguousRoleIndices(Vec<u32>),

    /// Cannot determine directory of manifest file.
    #[error(
        "cannot determine directory of manifest file: {0}\nhelp: provide a normal filesystem path"
    )]
    CannotDetermineManifestDir(PathBuf),

    /// Module is missing required object_path field.
    #[error(
        "module '{0}' (component_type_index: {1}) is missing required 'object_path' field\nhelp: this usually means the contract build skipped linking (.o was not produced)\nhelp: rebuild contracts with linking enabled to produce object files, then rerun\nhelp: deploy/install helpers do not require local .o files if you already have a PushId from elsewhere"
    )]
    MissingObjectPath(String, u32),

    /// Failed to read ELF file.
    #[error(
        "failed to read ELF file '{0}' (resolved from '{1}'): {2}\nhelp: ensure the referenced object file exists relative to the manifest directory"
    )]
    ReadElfFailed(PathBuf, String, std::io::Error),

    /// Failed to create RiscvCodeArtifact from ELF file.
    #[error("failed to create RiscvCodeArtifact from ELF file '{0}': {1}")]
    CreateArtifactFailed(PathBuf, gen_riscv_artifact::AbiExtractionError),

    /// Failed to populate artifact digest before push.
    #[error(
        "failed to populate digest for module '{module_name}' (artifact name: {artifact_name}): {source}"
    )]
    PopulateDigestFailed {
        module_name: String,
        artifact_name: String,
        #[source]
        source: gen_riscv_artifact::RiscvCodeArtifactError,
    },

    /// Failed to serialize code artifacts.
    #[error("failed to serialize code artifacts: {0}")]
    SerializeArtifactsFailed(borsh::io::Error),

    /// Invalid entity ID format.
    #[error("invalid entity ID: {0}")]
    InvalidEntityId(String),

    /// Failed to serialize external activation.
    #[error("failed to serialize external activation: {0}")]
    SerializeActivationFailed(borsh::io::Error),

    /// Wrong number of Code IDs returned.
    #[error("wrong number of code IDs returned: expected {expected}, got {actual}")]
    WrongNumberOfCodeIds { expected: usize, actual: usize },

    /// Failed to read ABI file.
    #[error(
        "failed to read ABI file '{abi_path}' for module '{module_name}': {source}\n\
         help: rebuild the contract with `gen genie build`"
    )]
    ReadAbiFileFailed {
        module_name: String,
        abi_path: PathBuf,
        source: std::io::Error,
    },

    /// ABI file is not valid UTF-8.
    #[error(
        "ABI file '{abi_path}' for module '{module_name}' is not valid UTF-8: {source}\n\
         help: regenerate the ABI file with `gen genie build`"
    )]
    AbiFileNotUtf8 {
        module_name: String,
        abi_path: PathBuf,
        source: std::string::FromUtf8Error,
    },

    /// ABI mismatch between embedded ABI and ABI file.
    #[error(
        "ABI verification failed for module '{module_name}' (object: {object_path}, abi: {abi_path}): {source}\n\
         help: rebuild the contract with `gen genie build`"
    )]
    AbiMismatch {
        module_name: String,
        object_path: PathBuf,
        abi_path: PathBuf,
        #[source]
        source: AbiVerificationError,
    },

    #[error(transparent)]
    SdkError(#[from] SdkError),
}

/// Result type for push operations.
pub type PushResult<T> = Result<T, PushError>;

/// Resolves a file path relative to a base directory.
fn resolve_path(file: &str, base_dir: &Path) -> PathBuf {
    if Path::new(file).is_absolute() {
        PathBuf::from(file)
    } else {
        base_dir.join(file)
    }
}

/// Constructs an AbiMismatch error from verification failure details.
fn abi_mismatch_error(
    module_name: &str,
    object_path: &Path,
    abi_path: PathBuf,
    source: AbiVerificationError,
) -> PushError {
    PushError::AbiMismatch {
        module_name: module_name.to_string(),
        object_path: object_path.to_path_buf(),
        abi_path,
        source,
    }
}

/// Load code artifacts from a contract artifacts manifest.
///
/// This is intentionally runtime-agnostic: the caller provides the async file reader.
///
/// # Arguments
///
/// * `manifest_path` - Path to the `ContractArtifactsManifest` JSON file
/// * `read_file` - Async file reader (Tokio, MonoIO, etc.) that returns the file bytes
///
/// # Errors
///
/// Returns `PushError` if manifest validation fails or any file read/conversion fails.
pub async fn code_artifacts_from_manifest_with_reader<ReadFile, ReadFut>(
    manifest_path: impl AsRef<Path>,
    read_file: ReadFile,
) -> PushResult<Vec<RiscvCodeArtifact>>
where
    ReadFile: Fn(PathBuf) -> ReadFut,
    ReadFut: Future<Output = std::io::Result<Vec<u8>>>,
{
    let manifest_path_ref = manifest_path.as_ref();

    // Validate file path exists
    if !manifest_path_ref.exists() {
        return Err(PushError::FileNotFound(manifest_path_ref.to_path_buf()));
    }

    // Validate file is actually a file (not a directory)
    if !manifest_path_ref.is_file() {
        return Err(PushError::NotAFile(manifest_path_ref.to_path_buf()));
    }

    let json_bytes = read_file(manifest_path_ref.to_path_buf())
        .await
        .map_err(|e| PushError::ReadManifestFailed(manifest_path_ref.to_path_buf(), e))?;
    let json_content = String::from_utf8(json_bytes)
        .map_err(|e| PushError::ManifestNotUtf8(manifest_path_ref.to_path_buf(), e))?;

    // Parse JSON as ContractArtifactsManifest (matches genie manifest format)
    let manifest: ContractArtifactsManifest = serde_json::from_str(&json_content)
        .map_err(|e| PushError::ParseManifestFailed(manifest_path_ref.to_path_buf(), e))?;

    let modules = manifest.modules();
    if modules.is_empty() {
        return Err(PushError::EmptyManifest);
    }

    // Get the directory of the manifest file to resolve relative ELF file paths
    let manifest_dir = manifest_path_ref
        .parent()
        .ok_or_else(|| PushError::CannotDetermineManifestDir(manifest_path_ref.to_path_buf()))?;

    // Sort by component_type_index and validate contiguity.
    let mut modules_sorted: Vec<_> = modules.iter().collect();
    modules_sorted.sort_by_key(|m| m.component_type_index());
    let role_indices: Vec<u32> = modules_sorted
        .iter()
        .map(|m| m.component_type_index())
        .collect();
    let expected: Vec<u32> = (0..(role_indices.len() as u32)).collect();
    if role_indices != expected {
        return Err(PushError::NonContiguousRoleIndices(role_indices));
    }

    // Validate all modules have ELF files and read them
    let mut code_artifacts = Vec::with_capacity(modules_sorted.len());
    for module in modules_sorted {
        let elf_file = module.object_path().ok_or_else(|| {
            PushError::MissingObjectPath(module.name().to_string(), module.component_type_index())
        })?;

        let elf_path = resolve_path(elf_file, manifest_dir);

        // Read ELF file bytes
        let elf_bytes = read_file(elf_path.clone())
            .await
            .map_err(|e| PushError::ReadElfFailed(elf_path.clone(), elf_file.to_string(), e))?;

        // Verify ABI if abi_path is specified
        if let Some(abi_file) = module.abi_path() {
            let abi_path = resolve_path(abi_file, manifest_dir);
            let abi_bytes =
                read_file(abi_path.clone())
                    .await
                    .map_err(|e| PushError::ReadAbiFileFailed {
                        module_name: module.name().to_string(),
                        abi_path: abi_path.clone(),
                        source: e,
                    })?;
            let abi_content =
                String::from_utf8(abi_bytes).map_err(|e| PushError::AbiFileNotUtf8 {
                    module_name: module.name().to_string(),
                    abi_path: abi_path.clone(),
                    source: e,
                })?;
            verify_embedded_abi_from_bytes(&elf_bytes, &abi_content)
                .map_err(|e| abi_mismatch_error(module.name(), &elf_path, abi_path, e))?;
        }

        // Convert to RiscvCodeArtifact
        let mut artifact = RiscvCodeArtifact::new_with_abi(elf_bytes)
            .map_err(|e| PushError::CreateArtifactFailed(elf_path, e))?;
        artifact
            .populate_digest()
            .map_err(|source| PushError::PopulateDigestFailed {
                module_name: module.name().to_string(),
                artifact_name: artifact.name().to_string(),
                source,
            })?;

        code_artifacts.push(artifact);
    }

    Ok(code_artifacts)
}

/// Creates a push activation payload from a contract artifacts manifest.
///
/// This function reads the manifest file, loads all ELF files referenced in the manifest,
/// converts them to RiscvCodeArtifact, and creates an external activation payload for
/// pushing the code to the Account.
///
/// `signer` may be any [`EddsaSigner`] — the in-process [`GenSigner`] or a
/// custom KMS / HSM adapter.
///
/// # Arguments
///
/// * `manifest_path` - Path to the ContractArtifactsManifest JSON file
/// * `signer` - Real signer used to target and authenticate the account push
///
/// # Returns
///
/// Returns `Ok(payload)` where:
/// - `payload` - Base64-encoded activation payload
///
/// # Errors
///
/// Returns `PushError` if any step fails (file I/O, parsing, validation, etc.)
pub async fn push_payload_from_manifest<S: EddsaSigner>(
    manifest_path: impl AsRef<Path>,
    signer: &S,
) -> PushResult<Base64Bytes> {
    let manifest_path_ref = manifest_path.as_ref();
    let code_artifacts = code_artifacts_from_manifest_with_reader(manifest_path_ref, read).await?;

    let serialized_artifacts =
        borsh::to_vec(&code_artifacts).map_err(PushError::SerializeArtifactsFailed)?;

    let target_entity_id = signer.public_key().entity_id();

    let account_component_id = GvmComponentId::new(
        target_entity_id,
        GvmComponentHeader::builder()
            .version(ContractVersion::LATEST)
            .index(GvmComponentIndex::ACCOUNT)
            .contract(GvmContract::new(
                target_entity_id,
                GvmComponentIndex::ACCOUNT,
            ))
            .component_code_id(GvmComponentCodeId::new(
                target_entity_id,
                GvmPushIndex::new(0),
                ComponentTypeIndex::ROOT,
            ))
            .build(),
    );
    let header = ExternalActivationHeader::builder()
        .version(EXTERNAL_ACTIVATION_VERSION)
        .chain_id(PLACEHOLDER_EXTERNAL_ACTIVATION_CHAIN_ID)
        .valid_until_block(default_external_activation_valid_until_block())
        .payload_encoding_version(EXTERNAL_ACTIVATION_PAYLOAD_ENCODING_VERSION)
        .build();

    let signable_payload = crate::gen_client::ActivationPayload::builder()
        .component_id(account_component_id)
        .function(ACCOUNT_PUSH_FUNC)
        .args_bytes(serialized_artifacts)
        .build();
    let signable = signable_payload
        .to_signable(
            signer.public_key(),
            header,
            gen_rpc_wire::ActivationTag::ZERO,
        )
        .map_err(SdkError::from)?;
    let payload = signer
        .sign_activation(signable)
        .await
        .map_err(SdkError::from)?;

    // Serialize payload to borsh bytes
    let activation_bytes = borsh::to_vec(&payload).map_err(PushError::SerializeActivationFailed)?;

    Ok(Base64Bytes::from(Bytes::from(activation_bytes)))
}
