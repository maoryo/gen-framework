use alloc::format;
use alloc::string::{String, ToString as _};
use alloc::vec::Vec;
use borsh::{BorshDeserialize, BorshSerialize};
use digest::Digest;
use gen_digest::HashDigest;
use gen_errors::gvm_error::{GvmError, GvmErrorDetails};
use gen_types_macros::GvmErrorType;
use serde::{Deserialize, Serialize};
use strum_macros::EnumDiscriminants;
use thiserror::Error;
pub use vm_primitives::VmComponentIndex;
pub use vm_primitives::gvm::{
    ComponentTypeIndex, GvmComponentCodeId, GvmComponentHeader, GvmComponentIndex, GvmContract,
    GvmContractCodeId, GvmContractVersion, GvmPushIndex, UserEvent,
};
use vm_primitives::gvm::{DefaultGvmOrigin, GvmComponentId};
pub use vm_primitives::{
    UserDelegatedAccessModifier, UserDelegatedAccessModifierContainer, UserOperationMetadata,
};

pub type StorageKeyType = [u8; 32];
pub type StorageValueType = Vec<u8>;

// Allows a chain of modifications to the key-value storage

#[derive(Debug, BorshSerialize, BorshDeserialize)]
pub enum StorageModification {
    // Note that an empty ValueType is equivalent to StorageDelete of the key (just more wasteful)
    StorageSet(StorageKeyType, StorageValueType),
    StorageDelete(StorageKeyType),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, BorshDeserialize, BorshSerialize)]
pub struct ComponentCall {
    pub target: GvmComponentId,
    pub call_data: FunctionCall,
    pub metadata: Option<UserOperationMetadata>,
}

impl ComponentCall {
    pub fn new(target: GvmComponentId, entry_point: &str, input: Vec<u8>) -> Self {
        Self {
            target,
            call_data: FunctionCall::new(entry_point, input),
            metadata: None,
        }
    }

    pub fn with_metadata(mut self, metadata: UserOperationMetadata) -> Self {
        self.metadata = Some(metadata);
        self
    }
}

impl HashDigest for ComponentCall {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        self.target.hash_digest(state);
        self.call_data.hash_digest(state);
        if let Some(ref metadata) = self.metadata {
            state.update([1u8]);
            metadata.hash_digest(state);
        } else {
            state.update([0u8]);
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, BorshDeserialize, BorshSerialize)]
pub struct SameEntityComponentCall {
    pub component_header: GvmComponentHeader,
    pub call_data: FunctionCall,
    pub metadata: Option<UserOperationMetadata>,
}

impl SameEntityComponentCall {
    pub fn new(component_header: GvmComponentHeader, entry_point: &str, input: Vec<u8>) -> Self {
        Self {
            component_header,
            call_data: FunctionCall::new(entry_point, input),
            metadata: None,
        }
    }

    pub fn new_from_function_call(
        component_header: GvmComponentHeader,
        function_call: FunctionCall,
    ) -> Self {
        Self {
            component_header,
            call_data: function_call,
            metadata: None,
        }
    }

    pub fn with_metadata(mut self, metadata: UserOperationMetadata) -> Self {
        self.metadata = Some(metadata);
        self
    }
}

impl HashDigest for SameEntityComponentCall {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        self.component_header.hash_digest(state);
        self.call_data.hash_digest(state);
        if let Some(ref metadata) = self.metadata {
            state.update([1u8]);
            metadata.hash_digest(state);
        } else {
            state.update([0u8]);
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, BorshDeserialize, BorshSerialize)]
pub struct FunctionCall {
    pub entry_point: String,
    pub input: Vec<u8>,
}

impl FunctionCall {
    pub fn new(entry_point: &str, input: Vec<u8>) -> Self {
        Self {
            entry_point: entry_point.to_string(),
            input,
        }
    }
}

impl HashDigest for FunctionCall {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        state.update(self.entry_point.as_bytes());
        state.update(&self.input);
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, BorshDeserialize, BorshSerialize)]
/// Specifies how (and whether) a callback should be scheduled once a spawned
/// component call completes.
///
/// The callback entry points (when provided) refer to functions on the caller
/// component. If no callback is specified, the spawn completes silently.
pub enum SpawnCallbackSpec {
    /// Do not schedule any callback when the spawned call completes.
    None,
    /// Always schedule the given callback entry point, regardless of whether
    /// the spawned call completed with success or error.
    Simple(String),
    /// Schedule callbacks based on the result of the spawned call.
    ///
    /// - `success`: callback to invoke on success (`None` means no success callback)
    /// - `error`: callback to invoke on error (`None` means no error callback)
    ResultBased {
        success: Option<String>,
        error: Option<String>,
    },
}

impl HashDigest for SpawnCallbackSpec {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        match self {
            SpawnCallbackSpec::None => {
                state.update([0u8]);
            }
            SpawnCallbackSpec::Simple(entry_point) => {
                state.update([1u8]);
                state.update(entry_point.as_bytes());
            }
            SpawnCallbackSpec::ResultBased { success, error } => {
                state.update([2u8]);
                if let Some(s) = success {
                    state.update([1u8]);
                    state.update(s.as_bytes());
                } else {
                    state.update([0u8]);
                }
                if let Some(e) = error {
                    state.update([2u8]);
                    state.update(e.as_bytes());
                } else {
                    state.update([0u8]);
                }
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, BorshDeserialize, BorshSerialize)]
pub struct InstallCall {
    pub new_component_index: GvmComponentIndex,
    pub input: Vec<u8>,
    pub install_entry_point: String,
}

impl InstallCall {
    pub fn new(
        new_component_index: GvmComponentIndex,
        input: Vec<u8>,
        install_entry_point: String,
    ) -> Self {
        Self {
            new_component_index,
            input,
            install_entry_point,
        }
    }
}

impl HashDigest for InstallCall {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        self.new_component_index.hash_digest(state);
        state.update(&self.input);
        state.update(self.install_entry_point.as_bytes());
    }
}

// Represents a single asynchronous spawn request
#[derive(Debug, Clone, BorshSerialize, BorshDeserialize)]
pub struct SpawnComponentCall {
    pub component_call: ComponentCall,
    pub callback: SpawnCallbackSpec,
}

#[derive(Debug, Clone, BorshSerialize, BorshDeserialize, EnumDiscriminants)]
#[strum_discriminants(name(NextExecutionStepDiscriminant))]
#[strum_discriminants(derive(BorshSerialize, BorshDeserialize, Serialize, Deserialize))]
pub enum NextExecutionStep {
    /// Synchronous call an internal component of the same entity, without releasing the lock
    SyncCall {
        component_call: SameEntityComponentCall,
    },
    /// Asynchronous request to another component, wait for response
    AsyncRequest { component_call: ComponentCall },
    /// Finish execution of the current activation with either a return value or an error
    Finish { call_result: ComponentCallResult },
}

impl NextExecutionStep {
    /// Returns true if this step suspends execution (AsyncRequest or SyncCall).
    ///
    /// Steps that suspend require the VM thread to be kept alive so execution can resume
    /// when the async response or sync call result arrives.
    pub fn suspends(&self) -> bool {
        matches!(self, Self::AsyncRequest { .. } | Self::SyncCall { .. })
    }
}

#[derive(
    Error, Debug, Clone, PartialEq, Eq, Hash, BorshDeserialize, BorshSerialize, GvmErrorType,
)]
pub enum ExecutionError {
    #[error("Application error: {0}")]
    ApplicationError(GvmErrorDetails),
    #[error("Unhandled panic: {0}")]
    UnhandledPanic(String),
    #[error("Out of gas")]
    OutOfGas,
    #[error("Out of funds")]
    OutOfFunds,
    #[error("Invalid access: {0}")]
    InvalidAccess(String),
    #[error("Bad parameters: {0}")]
    BadParameters(String),
    #[error("Unknown component: {0}")]
    UnknownComponent(String),
    #[error("Serialization error: {0}")]
    SerializationError(String),
    #[error("Install error: {0}")]
    InstallError(String),
    #[error("Unexpected user code exit with code {0}")]
    UnexpectedUserCodeExit(i32),
    #[error("System panic")]
    SystemPanic,
    #[error("Entity manager error: {0}")]
    EntityManagerError(String),
    #[error("Illegal opcode")]
    IllegalOpcode,
    #[error("Application system error: {0}")]
    ApplicationSystemError(GvmErrorDetails),
    #[error("Create entity error: {0}")]
    CreateEntityError(String),
}

// Note: code(), name(), and From<ExecutionError> for GvmErrorDetails are generated by GvmErrorType macro

impl From<ExecutionError> for GvmError {
    /// Converts an `ExecutionError` to `GvmError`.
    ///
    /// For `ApplicationError` and `ApplicationSystemError`, extracts the inner
    /// `GvmErrorDetails` directly to avoid double-wrapping the error message.
    fn from(val: ExecutionError) -> Self {
        match val {
            ExecutionError::ApplicationError(details) => GvmError::ExecutionError(details),
            ExecutionError::ApplicationSystemError(details) => GvmError::ExecutionError(details),
            other => GvmError::ExecutionError(other.into()),
        }
    }
}

impl TryFrom<GvmError> for ExecutionError {
    type Error = String;
    fn try_from(value: GvmError) -> Result<Self, Self::Error> {
        match value {
            GvmError::ExecutionError(details) => {
                if let Some(serialized_data) = details.serialized_data {
                    borsh::from_slice(&serialized_data)
                        .map_err(|_| "Failed to deserialize from serialized_data".to_string())
                } else {
                    Err(
                        "ExecutionError variant missing serialized_data: cannot reconstruct ExecutionError from GvmError".to_string(),
                    )
                }
            }
            GvmError::KernelError(_) => Err(format!(
                "Cannot convert KernelError '{value:?}' to ExecutionError"
            )),
            GvmError::EcallError(_) => Err(format!(
                "Cannot convert EcallError '{value:?}' to ExecutionError"
            )),
            GvmError::DeserializationError(_) => Err(format!(
                "Cannot convert DeserializationError '{value:?}' to ExecutionError"
            )),
            GvmError::OutOfGas(_) => Err(format!(
                "Cannot convert OutOfGas '{value:?}' to ExecutionError"
            )),
        }
    }
}

impl HashDigest for ExecutionError {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        state.update(self.code().to_le_bytes());
        state.update(self.name().as_bytes());
        state.update(self.to_string().as_bytes());
    }
}

// Represents the result of a single component call, both sync and async (internal engine type)
pub type ComponentCallResult = Result<Vec<u8>, GvmError>;

/// Result type used for spawn callbacks in user-space (contracts).
/// Uses `GvmError` since it needs to capture all possible errors.
pub type CallbackResult<T> = Result<T, GvmError>;

#[derive(Debug, Default, BorshSerialize, BorshDeserialize)]
// Pending changes to be aggregated until the end of the current synchronous activation step
pub struct PendingChanges {
    // Spawn component calls
    pub spawn_calls: Vec<SpawnComponentCall>,
    // Changes to storage (set/delete)
    pub storage_changes: Vec<StorageModification>,
    // User-emitted events from contract code
    pub emitted_events: Vec<UserEvent>,
}

#[derive(Clone, Debug, BorshSerialize, BorshDeserialize)]
pub struct NewComponent {
    pub new_component_index: GvmComponentIndex,
    pub owner: DefaultGvmOrigin,
    pub install_result: Vec<u8>,
    pub component_code_id: GvmComponentCodeId,
}

#[derive(Clone, Debug, BorshSerialize, BorshDeserialize)]
pub struct ConstExecutionMetadata {
    pub gvm_component_info: GvmComponentId,
    /// TODO(GVM-458): For any call, including synchronous calls, this is currently the origin of the *top-level*
    /// activation (the initiator of the overall execution), not the immediate sync-call caller.
    /// This needs to be implemented as well, but is currently waiting for a dedicated feature
    /// in the validator `ExecutionEngine` to surface the operation origin to the VM/kernel.
    pub origin: DefaultGvmOrigin,
    /// The owner of the currently executing component, if exists/known.
    /// This is the `DefaultGvmOrigin` that owns/controls this component.
    pub owner: Option<DefaultGvmOrigin>,
}

// Entity Manager entry point constants.
// These match the interface defined in entity_manager_interface.rs.
// TODO: Consider migrating to use the generated constants from builtin_component_macros.
pub const ENTITY_MANAGER_PUSH_FUNC: &str = "push";
pub const ENTITY_MANAGER_DEPLOY_FUNC: &str = "deploy";
pub const ENTITY_MANAGER_INSTALL_FUNC: &str = "install";
pub const ENTITY_MANAGER_CREATE_ENTITY_FUNC: &str = "create_entity";
pub const ENTITY_MANAGER_GET_ENTITY_INFO_FUNC: &str = "get_entity_info";
pub const ENTITY_MANAGER_GET_INSTALLED_COMPONENT_FUNC: &str = "get_installed_component";
pub const ENTITY_MANAGER_SET_DEFAULT_ROUTE_FUNC: &str = "set_default_route";
pub const ENTITY_MANAGER_GET_DEFAULT_ROUTE_FUNC: &str = "get_default_route";
pub const ENTITY_MANAGER_REMOVE_DEFAULT_ROUTE_FUNC: &str = "remove_default_route";
// Re-export lifecycle method constants from gen-contract-metadata for consistency.
pub use gen_contract_metadata::lifecycle::{
    DEPLOY_METHOD as DEPLOY_FUNC, INSTALL_METHOD as INSTALL_FUNC,
    INSTALLATION_REQUEST_METHOD as INSTALLATION_REQUEST_FUNC,
};
