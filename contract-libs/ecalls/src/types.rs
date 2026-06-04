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
use vm_primitives::EntityId;
pub use vm_primitives::VmComponentIndex;
use vm_primitives::gvm::{ComponentOwner, DefaultGvmOrigin, GvmComponentId};
pub use vm_primitives::gvm::{
    ComponentTypeIndex, ContractVersion, GvmComponentCodeId, GvmComponentHeader, GvmComponentIndex,
    GvmContract, GvmContractCodeId, GvmPushIndex, UserEvent, VmBytes,
};
pub use vm_primitives::{
    CallOptions, ComponentCall, DelegatedAccessScopeTarget, FunctionCall, SameEntityComponentCall,
    UserDelegatedAccessModifier, UserDelegatedAccessModifierContainer, UserOperationMetadata,
};

pub type StorageKeyType = [u8; 32];

// Allows a chain of modifications to the key-value storage

#[derive(Debug, BorshSerialize, BorshDeserialize)]
pub enum StorageModification {
    // Note that an empty ValueType is equivalent to StorageDelete of the key (just more wasteful)
    StorageSet(StorageKeyType, VmBytes),
    StorageDelete(StorageKeyType),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, BorshDeserialize, BorshSerialize)]
/// Callback behavior for spawned component calls.
pub enum SpawnCallbackSpec {
    /// Do not schedule a callback.
    None,
    /// Always schedule the given callback entry point.
    Simple(String),
    /// Schedule separate callbacks for success and error outcomes.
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
    pub input: VmBytes,
    pub install_entry_point: String,
}

impl InstallCall {
    pub fn new(
        new_component_index: GvmComponentIndex,
        input: impl Into<VmBytes>,
        install_entry_point: String,
    ) -> Self {
        Self {
            new_component_index,
            input: input.into(),
            install_entry_point,
        }
    }
}

impl HashDigest for InstallCall {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        self.new_component_index.hash_digest(state);
        state.update(self.input.as_ref());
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

#[cfg(not(target_arch = "riscv32"))]
impl defmt::Format for NextExecutionStep {
    fn format(&self, f: defmt::Formatter<'_>) {
        match self {
            Self::SyncCall { .. } => {
                defmt::write!(f, "NextExecutionStep::SyncCall");
            }
            Self::AsyncRequest { .. } => {
                defmt::write!(f, "NextExecutionStep::AsyncRequest");
            }
            Self::Finish { call_result } => {
                defmt::write!(
                    f,
                    "NextExecutionStep::Finish(is_ok={})",
                    call_result.is_ok()
                );
            }
        }
    }
}

impl NextExecutionStep {
    /// Returns true if this step suspends execution (AsyncRequest or SyncCall).
    pub fn is_suspend(&self) -> bool {
        matches!(self, Self::AsyncRequest { .. } | Self::SyncCall { .. })
    }

    /// Returns true for AsyncRequest that needs to captures the current [`DataSnapshot`].
    pub fn should_capture(&self) -> bool {
        matches!(self, Self::AsyncRequest { .. })
    }
}

/// Explains why a requested component could not be resolved or validated.
#[derive(Error, Debug, Clone, PartialEq, Eq, Hash, BorshDeserialize, BorshSerialize)]
pub enum UnknownComponentReason {
    /// Free-form context for unknown-component failures.
    #[error("{0}")]
    Message(String),
    /// No default route exists for the requested contract and target component.
    #[error(
        "No route defined for contract {requested_contract:?} targeting component {target_component_index:?}"
    )]
    NoDefaultRoute {
        requested_contract: GvmContract,
        target_component_index: VmComponentIndex,
    },
    /// The installed component contract does not match the requested one.
    #[error("Wrong contract: expected {expected:?}, got {actual:?}")]
    WrongContract {
        expected: GvmContract,
        actual: GvmContract,
    },
    /// The installed component type index does not match the requested one.
    #[error("Wrong component type index: expected {expected:?}, got {actual:?}")]
    WrongComponentTypeIndex {
        expected: ComponentTypeIndex,
        actual: ComponentTypeIndex,
    },
    /// The installed component code ID does not match the requested one.
    #[error("Wrong component code ID: expected {expected:?}, got {actual:?}")]
    WrongComponentCodeId {
        expected: GvmComponentCodeId,
        actual: GvmComponentCodeId,
    },
}

impl From<String> for UnknownComponentReason {
    fn from(value: String) -> Self {
        Self::Message(value)
    }
}

impl From<&str> for UnknownComponentReason {
    fn from(value: &str) -> Self {
        Self::Message(value.to_string())
    }
}

#[derive(
    Error, Debug, Clone, PartialEq, Eq, Hash, BorshDeserialize, BorshSerialize, GvmErrorType,
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum AccountError {
    #[error("Auto-installation queue is at max capacity: {0}")]
    AutoInstallationAtMaxCapacity(String) = 0,
    #[error("Auto-installation queue length overflowed: {0}")]
    AutoInstallationQueueLengthOverflow(String) = 1,
}

#[derive(
    Error, Debug, Clone, PartialEq, Eq, Hash, BorshDeserialize, BorshSerialize, GvmErrorType,
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum ExecutionError {
    #[error("Application error: {0}")]
    ApplicationError(GvmErrorDetails) = 0,
    #[error("Unhandled panic: {0}")]
    UnhandledPanic(String) = 1,
    #[error("Out of gas")]
    OutOfGas = 2,
    #[error("Out of funds")]
    OutOfFunds = 3,
    #[error("Access denied: {0}")]
    AccessDenied(String) = 4,
    #[error("Bad parameters: {0}")]
    BadParameters(String) = 5,
    #[error("Undefined component: {0}")]
    UndefinedComponent(String) = 6,
    #[error("Unknown component: {0}")]
    UnknownComponent(UnknownComponentReason) = 7,
    #[error("Serialization error: {0}")]
    SerializationError(String) = 8,
    #[error("Install error: {0}")]
    InstallError(String) = 9,
    #[error("Unexpected user code exit with code {0}")]
    UnexpectedUserCodeExit(i32) = 10,
    #[error("System panic")]
    SystemPanic = 11,
    #[error("Account error: {0}")]
    AccountError(AccountError) = 12,
    #[error("Illegal opcode")]
    IllegalOpcode = 13,
    #[error("Application system error: {0}")]
    ApplicationSystemError(GvmErrorDetails) = 14,
    #[error("Create entity error: {0}")]
    CreateEntityError(String) = 15,
    #[error("Undefined entity: {0}")]
    UndefinedEntity(EntityId) = 16,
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
pub type ComponentCallResult = Result<VmBytes, GvmError>;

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

#[derive(Clone, Debug, BorshSerialize, BorshDeserialize, bon::Builder)]
pub struct NewComponent {
    pub new_component_index: GvmComponentIndex,
    pub owner: ComponentOwner,
    pub install_result: VmBytes,
    pub component_code_id: GvmComponentCodeId,
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;
    use borsh::{from_slice, to_vec};
    use vm_primitives::{AbacAttribute, AbacAttributes, GrantScope};

    fn make_entity_id(byte: u8) -> EntityId {
        let mut bytes = [0u8; 32];
        bytes[0] = byte;
        EntityId::from_bytes(bytes)
    }

    fn make_component_id(entity_byte: u8, index: u32) -> GvmComponentId {
        let entity_id = make_entity_id(entity_byte);
        let root = GvmContract::new(entity_id, GvmComponentIndex::default());
        let code_id =
            GvmComponentCodeId::new(entity_id, GvmPushIndex::new(0), ComponentTypeIndex::new(0));

        GvmComponentId::new(
            entity_id,
            GvmComponentHeader::builder()
                .version(ContractVersion::LATEST)
                .index(GvmComponentIndex::specified(VmComponentIndex::new(index)))
                .contract(root)
                .component_code_id(code_id)
                .build(),
        )
    }

    fn delegated_owner_metadata(
        granter: DefaultGvmOrigin,
        scope: GvmComponentId,
    ) -> UserOperationMetadata {
        UserOperationMetadata::default().with_delegated_access(
            UserDelegatedAccessModifierContainer::from_single(UserDelegatedAccessModifier::new(
                granter,
                GrantScope::Specific(scope),
                AbacAttributes::from_single(AbacAttribute::Owner),
            )),
        )
    }

    #[test]
    fn pending_changes_and_finish_step_roundtrip_with_bytes_payloads() {
        let pending_changes = PendingChanges {
            spawn_calls: Vec::new(),
            storage_changes: vec![StorageModification::StorageSet(
                [7u8; 32],
                VmBytes::from_static(b"storage"),
            )],
            emitted_events: vec![UserEvent::new(
                "event".to_string(),
                VmBytes::from_static(b"payload"),
            )],
        };
        let next_step = NextExecutionStep::Finish {
            call_result: Ok(VmBytes::from_static(b"result")),
        };

        let serialized =
            to_vec(&(pending_changes, next_step.clone())).expect("serialize yield arguments");
        let (roundtrip_changes, roundtrip_step): (PendingChanges, NextExecutionStep) =
            from_slice(&serialized).expect("deserialize yield arguments");

        assert_eq!(roundtrip_changes.storage_changes.len(), 1);
        assert_eq!(roundtrip_changes.emitted_events.len(), 1);
        assert_eq!(
            roundtrip_changes.emitted_events[0]
                .serialized_data()
                .as_ref(),
            b"payload"
        );
        match roundtrip_step {
            NextExecutionStep::Finish { call_result } => {
                let bytes = call_result.expect("finish result should stay ok");
                assert_eq!(bytes.as_ref(), b"result");
            }
            other => panic!("unexpected roundtrip step: {other:?}"),
        }
    }

    #[test]
    fn component_call_with_options_merges_metadata() {
        let target = make_component_id(1, 1);
        let scope_a = make_component_id(2, 2);
        let scope_b = make_component_id(3, 3);

        let component_call = ComponentCall::new(target, "entry", VmBytes::from_static(b"input"))
            .with_options(
                UserOperationMetadata::default()
                    .with_delegated_access(UserDelegatedAccessModifierContainer::from_single(
                        UserDelegatedAccessModifier::new(
                            DefaultGvmOrigin::Component(target),
                            GrantScope::Specific(scope_a),
                            AbacAttributes::from_single(AbacAttribute::Owner),
                        ),
                    ))
                    .into(),
            );

        let configured_call = component_call.with_options(
            CallOptions::new().with_delegated_owner(DefaultGvmOrigin::Component(target), scope_b),
        );

        assert_eq!(
            configured_call
                .metadata
                .as_ref()
                .and_then(|metadata| metadata.delegated_access())
                .map(|delegated_access| delegated_access.len()),
            Some(2)
        );
    }

    #[test]
    fn same_entity_component_call_with_options_merges_metadata() {
        let target = make_component_id(1, 1);
        let scope_a = make_component_id(2, 2);
        let scope_b = make_component_id(3, 3);

        let component_call =
            SameEntityComponentCall::new(*target.header(), "entry", VmBytes::from_static(b"input"))
                .with_options(
                    UserOperationMetadata::default()
                        .with_delegated_access(UserDelegatedAccessModifierContainer::from_single(
                            UserDelegatedAccessModifier::new(
                                DefaultGvmOrigin::Component(target),
                                GrantScope::Specific(scope_a),
                                AbacAttributes::from_single(AbacAttribute::Owner),
                            ),
                        ))
                        .into(),
                );

        let configured_call = component_call.with_options(
            CallOptions::new().with_delegated_owner(DefaultGvmOrigin::Component(target), scope_b),
        );

        assert_eq!(
            configured_call
                .metadata
                .as_ref()
                .and_then(|metadata| metadata.delegated_access())
                .map(|delegated_access| delegated_access.len()),
            Some(2)
        );
    }

    #[test]
    fn call_options_with_delegated_owner_deduplicates_identical_grants() {
        let granter = DefaultGvmOrigin::Component(make_component_id(1, 1));
        let scope = make_component_id(2, 2);

        let metadata = CallOptions::new()
            .with_delegated_owner(granter, scope)
            .with_delegated_owner(granter, scope)
            .into_metadata()
            .expect("duplicate delegated owner grants should still produce metadata");

        assert_eq!(
            metadata
                .delegated_access()
                .map(UserDelegatedAccessModifierContainer::len),
            Some(1)
        );
    }

    #[test]
    fn call_options_with_delegated_owner_matches_manual_metadata() {
        let granter = DefaultGvmOrigin::Component(make_component_id(1, 1));
        let scope = make_component_id(2, 2);

        let shorthand_metadata = CallOptions::new()
            .with_delegated_owner(granter, scope)
            .into_metadata();

        let manual_metadata = Some(delegated_owner_metadata(granter, scope));

        assert_eq!(shorthand_metadata, manual_metadata);
    }
}

#[derive(Clone, Debug, BorshSerialize, BorshDeserialize)]
pub struct ConstExecutionMetadata {
    pub gvm_component_info: GvmComponentId,
    /// The caller of the currently executing component
    pub origin: DefaultGvmOrigin,
    /// The owner of the currently executing component, if exists/known.
    /// This is the `ComponentOwner` that owns/controls this component.
    pub owner: Option<ComponentOwner>,
}

// Account entry point constants.
// These match the interface defined in account_interface.rs.
// TODO: Consider migrating to use the generated constants from builtin_component_macros.
pub const ACCOUNT_PUSH_FUNC: &str = "push";
pub const ACCOUNT_DEPLOY_FUNC: &str = "deploy";
pub const ACCOUNT_INSTALL_FUNC: &str = "install";
pub const ACCOUNT_CREATE_ENTITY_FUNC: &str = "create_entity";
pub const ACCOUNT_CREATE_ENTITY_WITH_ID_FUNC: &str = "create_entity_with_id";
pub const ACCOUNT_GET_INSTALLED_COMPONENT_FUNC: &str = "get_installed_component";
pub const ACCOUNT_SET_DEFAULT_ROUTE_FUNC: &str = "set_default_route";
pub const ACCOUNT_GET_DEFAULT_ROUTE_FUNC: &str = "get_default_route";
pub const ACCOUNT_REMOVE_DEFAULT_ROUTE_FUNC: &str = "remove_default_route";
// Re-export lifecycle method constants from gen-contract-metadata for consistency.
pub use gen_contract_metadata::lifecycle::{
    DEPLOY_METHOD as DEPLOY_FUNC, INSTALL_METHOD as INSTALL_FUNC,
    INSTALLATION_REQUEST_METHOD as INSTALLATION_REQUEST_FUNC,
};
