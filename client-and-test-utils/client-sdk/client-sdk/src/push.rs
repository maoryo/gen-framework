//! Push contract code artifacts to the Entity Manager.
//!
//! This module provides functionality to read contract artifacts from a manifest file
//! and create an activation payload for pushing code to the Entity Manager.

use bytes::Bytes;
use ecalls::types::{ComponentCall, ENTITY_MANAGER_PUSH_FUNC};
use gen_contract_metadata::artifacts_manifest::ContractArtifactsManifest;
use gen_riscv_artifact::RiscvCodeArtifact;
use gen_rpc_client::errors::HexValidationError;
use gen_rpc_client::types::Base64Bytes;
use gen_rpc_client::validations::validate_hex_id_str;
use hex::decode;
use std::path::{Path, PathBuf};
use thiserror::Error;
use tokio::fs::read;
use vm_primitives::{
    BlockIndex, EntityId, EntityNonce,
    gvm::{
        ComponentTypeIndex, GvmComponentCodeId, GvmComponentHeader, GvmComponentId,
        GvmComponentIndex, GvmContract, GvmContractCodeId, GvmContractVersion, GvmPushIndex,
    },
};

use crate::abi_verification::{AbiVerificationError, verify_embedded_abi_from_bytes};
use crate::entity_manager::EntityManagerClient;
use crate::errors::{Result, SdkError};
use crate::{Transport, errors::TracePollingError};
use gen_rpc_wire::ExternalActivation;

/// Entity ID string length: 64 hex characters (32 bytes) + 2 for "0x" = 66 total length
const ENTITY_ID_STR_LENGTH: usize = 66;

/// Error type for push operations.
#[derive(Debug, Error)]
pub enum PushError {
    /// File does not exist.
    #[error(
        "file does not exist: {0}\nhelp: check the path and ensure the file is generated (e.g. via cargo-genie build)\nhelp: if this is a manifest path from a generated protocol module, verify `MANIFEST_PATH` is correct for the crate"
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
        "failed to parse manifest JSON from {0}: {1}\nhelp: regenerate the manifest (e.g. with cargo-genie build) or fix the file contents"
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

    /// Failed to serialize code artifacts.
    #[error("failed to serialize code artifacts: {0}")]
    SerializeArtifactsFailed(borsh::io::Error),

    /// Invalid entity ID format.
    #[error("invalid entity ID: {0}")]
    InvalidEntityId(HexValidationError),

    /// Failed to decode hex string for entity ID.
    #[error("failed to decode hex string for entity ID: {0}")]
    DecodeHexFailed(String),

    /// Failed to serialize external activation.
    #[error("failed to serialize external activation: {0}")]
    SerializeActivationFailed(borsh::io::Error),

    /// Wrong number of Code IDs returned.
    #[error("wrong number of code IDs returned: expected {expected}, got {actual}")]
    WrongNumberOfCodeIds { expected: usize, actual: usize },

    /// Failed to read ABI file.
    #[error(
        "failed to read ABI file '{abi_path}' for module '{module_name}': {source}\n\
         help: rebuild the contract with `cargo genie build`"
    )]
    ReadAbiFileFailed {
        module_name: String,
        abi_path: PathBuf,
        source: std::io::Error,
    },

    /// ABI file is not valid UTF-8.
    #[error(
        "ABI file '{abi_path}' for module '{module_name}' is not valid UTF-8: {source}\n\
         help: regenerate the ABI file with `cargo genie build`"
    )]
    AbiFileNotUtf8 {
        module_name: String,
        abi_path: PathBuf,
        source: std::string::FromUtf8Error,
    },

    /// ABI mismatch between embedded ABI and ABI file.
    #[error(
        "ABI verification failed for module '{module_name}' (object: {object_path}, abi: {abi_path}): {source}\n\
         help: rebuild the contract with `cargo genie build`"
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
    let manifest_path = manifest_path.as_ref();

    // Validate file path exists
    if !manifest_path.exists() {
        return Err(PushError::FileNotFound(manifest_path.to_path_buf()));
    }

    // Validate file is actually a file (not a directory)
    if !manifest_path.is_file() {
        return Err(PushError::NotAFile(manifest_path.to_path_buf()));
    }

    let json_bytes = read_file(manifest_path.to_path_buf())
        .await
        .map_err(|e| PushError::ReadManifestFailed(manifest_path.to_path_buf(), e))?;
    let json_content = String::from_utf8(json_bytes)
        .map_err(|e| PushError::ManifestNotUtf8(manifest_path.to_path_buf(), e))?;

    // Parse JSON as ContractArtifactsManifest (matches cargo-genie manifest format)
    let manifest: ContractArtifactsManifest = serde_json::from_str(&json_content)
        .map_err(|e| PushError::ParseManifestFailed(manifest_path.to_path_buf(), e))?;

    let modules = manifest.modules();
    if modules.is_empty() {
        return Err(PushError::EmptyManifest);
    }

    // Get the directory of the manifest file to resolve relative ELF file paths
    let manifest_dir = manifest_path
        .parent()
        .ok_or_else(|| PushError::CannotDetermineManifestDir(manifest_path.to_path_buf()))?;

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
        let artifact = RiscvCodeArtifact::new_with_abi(elf_bytes)
            .map_err(|e| PushError::CreateArtifactFailed(elf_path, e))?;

        code_artifacts.push(artifact);
    }

    Ok(code_artifacts)
}

/// Push all contract artifacts described by a cargo-genie artifacts manifest via the entity-manager.
///
/// This is runtime-agnostic: the caller provides the async file reader.
///
/// # Arguments
///
/// * `entity_manager` - Entity-manager client scoped to the pushing entity.
/// * `manifest_path` - Path to the `ContractArtifactsManifest` JSON file.
/// * `read_file` - Async file reader (Tokio, MonoIO, etc.) that returns the file bytes.
///
/// # Returns
///
/// Returns the resulting `GvmPushIndex` if the entity-manager push succeeds.
///
/// # Errors
///
/// - Returns `SdkError::Transport` if loading artifacts from the manifest fails.
/// - Returns `SdkError::TracePolling` if the activation trace does not produce exactly one
///   terminal activation-result event.
pub async fn push_from_manifest_with_reader<T, ReadFile, ReadFut>(
    entity_manager: &EntityManagerClient<T>,
    manifest_path: &Path,
    read_file: ReadFile,
) -> PushResult<GvmContractCodeId>
where
    T: Transport,
    ReadFile: Fn(PathBuf) -> ReadFut,
    ReadFut: Future<Output = std::io::Result<Vec<u8>>>,
{
    let artifacts = code_artifacts_from_manifest_with_reader(manifest_path, read_file).await?;
    let expected_artifacts = artifacts.len();

    let push_receipt = entity_manager.push(artifacts).await?;
    let code_ids: Vec<GvmComponentCodeId> = push_receipt.wait_for_outcome().await?.into_result();

    if code_ids.len() != expected_artifacts {
        return Err(PushError::WrongNumberOfCodeIds {
            expected: expected_artifacts,
            actual: code_ids.len(),
        });
    }

    // Get the first code ID (root component type, push index 0) and return a contract code id.
    let first = code_ids
        .first()
        .ok_or_else(|| SdkError::TracePolling(TracePollingError::NoRootActivationResult))?;
    let push_index = first.push_index();
    let pusher_entity = *entity_manager.component_id().component_entity_id();
    Ok(GvmContractCodeId::new(pusher_entity, push_index))
}

/// Creates a push activation payload and signature from a contract artifacts manifest.
///
/// This function reads the manifest file, loads all ELF files referenced in the manifest,
/// converts them to RiscvCodeArtifact, and creates an external activation payload for
/// pushing the code to the Entity Manager.
///
/// # Arguments
///
/// * `manifest_path` - Path to the ContractArtifactsManifest JSON file
/// * `entity_id` - Entity ID to push to (as a hex string with 0x prefix)
///
/// # Returns
///
/// Returns `Ok((payload, signature))` where:
/// - `payload` - Base64-encoded activation payload
/// - `signature` - Base64-encoded signature (currently a dummy signature for testing)
///
/// # Errors
///
/// Returns `PushError` if any step fails (file I/O, parsing, validation, etc.)
pub async fn push_payload_from_manifest(
    manifest_path: impl AsRef<Path>,
    entity_id: &str,
) -> PushResult<(Base64Bytes, Base64Bytes)> {
    let manifest_path = manifest_path.as_ref();
    let code_artifacts = code_artifacts_from_manifest_with_reader(manifest_path, read).await?;

    // Serialize code artifacts using borsh
    let serialized_artifacts =
        borsh::to_vec(&code_artifacts).map_err(PushError::SerializeArtifactsFailed)?;

    // Validate entity ID format: 64 hex characters (32 bytes) + 2 for "0x" = 66 total length
    validate_hex_id_str(entity_id, Some(ENTITY_ID_STR_LENGTH))
        .map_err(PushError::InvalidEntityId)?;

    // Decode hex string to bytes (EntityId::from_str_id only copies ASCII bytes, not hex-decoded)
    // Since we validated the length above, we know it's exactly 64 hex chars = 32 bytes
    let hex_without_prefix = entity_id.strip_prefix("0x").unwrap_or(entity_id);
    let decoded_bytes =
        decode(hex_without_prefix).map_err(|e| PushError::DecodeHexFailed(format!("{e}")))?;

    if decoded_bytes.len() != 32 {
        return Err(PushError::DecodeHexFailed(format!(
            "decoded hex length is not 32 bytes (got {} bytes)",
            decoded_bytes.len()
        )));
    }

    let mut entity_id_bytes = [0u8; 32];
    entity_id_bytes.copy_from_slice(&decoded_bytes);
    let entity_id = EntityId::from_bytes(entity_id_bytes);

    // Convert RPC EntityId to blockchain-core EntityId
    let entity_manager_component_id = GvmComponentId::new(
        entity_id,
        GvmComponentHeader::builder()
            .version(GvmContractVersion::Latest)
            .index(GvmComponentIndex::ENTITY_MANAGER)
            .contract(GvmContract::new(
                entity_id,
                GvmComponentIndex::ENTITY_MANAGER,
            ))
            .component_code_id(GvmComponentCodeId::new(
                entity_id,
                GvmPushIndex::new(0),
                ComponentTypeIndex::ROOT,
            ))
            .build(),
    );

    // Build component call for Entity Manager push
    let component_call = ComponentCall::new(
        entity_manager_component_id,
        ENTITY_MANAGER_PUSH_FUNC,
        serialized_artifacts,
    );

    // Build activation payload (server will convert to GenExternalActivation)
    let payload = ExternalActivation::builder()
        .component_call(component_call)
        .sender_entity_id(entity_id)
        .nonce(EntityNonce::new(0)) // TODO(DVNV-96): Get actual nonce from entity state
        .max_block(BlockIndex::new(u128::MAX))
        .build();

    // Serialize payload to borsh bytes
    let activation_bytes = borsh::to_vec(&payload).map_err(PushError::SerializeActivationFailed)?;

    // Wrap in Base64Bytes
    let payload = Base64Bytes::from(Bytes::from(activation_bytes));

    // Create dummy signature (non-empty to satisfy RPC validation)
    // TODO: NET-52 Replace with real signature over the payload in production
    // For now, using a dummy signature for testing purposes
    let signature = Base64Bytes::from(Bytes::from_static(b"dummy_signature_for_testing_only"));

    Ok((payload, signature))
}
