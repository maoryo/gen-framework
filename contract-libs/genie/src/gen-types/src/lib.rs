#![no_std]
//! Core types and traits for the Gen Virtual Machine (GVM) framework.
//!
//! This crate provides types, traits, and utilities used throughout
//! the GVM ecosystem for component and activation development and management.

extern crate alloc;

mod gvm_result;
mod storage_key;
mod typed_callbacks;

pub use storage_key::StorageKey;

pub use ecalls::types::CallbackResult;
pub use gen_errors::gvm_error::GvmError;
pub use gvm_result::{
    CALLBACK_RESULT_TYPE_NAME, ContractRefError, GVM_ERROR_TYPE_NAME, GenieError, RESULT_TYPE_NAME,
    Result, SelfRefError,
};
pub use typed_callbacks::{TypedOnErrorCallback, TypedOnResultCallback, TypedOnSuccessCallback};

pub use vm_primitives::Amount as AmountInSubunits;
pub use vm_primitives::EntityId;
pub use vm_primitives::gvm::ComponentOwner;
pub use vm_primitives::gvm::DefaultGvmOrigin as CallerIdentity;
use vm_primitives::gvm::GvmComponentId;
pub use vm_primitives::gvm::GvmContract;

use alloc::boxed::Box;
use borsh::{BorshDeserialize, BorshSerialize};

/// Re-export permissions from the shared crate
pub use gen_permissions::{CustomPermissionId, Permissions, STANDARD_PERMISSION_VARIANTS};

/// Re-export JSON embedding utilities from the shared crate
pub use gen_permissions::json_embedding;

// Re-export parse_custom_permission_value from the shared crate
pub use gen_permissions::parse_custom_permission_value;

/// Caller of the activation data.
///
/// This struct contains information about the component that initiated an activation,
/// including the source and destination components and the role of the caller.
#[derive(Clone, PartialEq, Eq, Debug, BorshSerialize, BorshDeserialize)]
pub struct CurrentOperationContext {
    /// TODO(GVM-458): For any call, including synchronous calls, this is currently the origin of the *top-level*
    /// activation (the initiator of the overall execution), not the immediate sync-call caller.
    /// This needs to be implemented as well, but is currently waiting for a dedicated feature
    /// in the validator `ExecutionEngine` to surface the operation origin to the VM/kernel.
    pub from: CallerIdentity,
    /// The callee component
    pub to: GvmComponentId,
    /// The caller role
    pub permission: Permissions,
}

impl CurrentOperationContext {
    /// Creates a new `Caller` instance.
    ///
    /// # Arguments
    ///
    /// * `from_component` - The component ID that initiated the call
    /// * `to_component` - The component ID that is the target of the call
    /// * `caller_role` - The permission role of the caller
    ///
    /// # Returns
    ///
    /// Returns a new `Caller` instance.
    pub fn new(from: CallerIdentity, to: GvmComponentId, caller_role: Permissions) -> Self {
        CurrentOperationContext {
            from,
            to,
            permission: caller_role,
        }
    }
}

/// Type alias for async futures returned by macro-generated methods
/// This standardizes the future type across all contract implementations
pub type GenFuture<T> =
    ::core::pin::Pin<Box<dyn ::core::future::Future<Output = Result<T>> + ::core::marker::Send>>;

pub trait GenComponentIdGetter: Send + Sync {
    fn get_gen_component_id(&self) -> GvmComponentId; // Runtime implementation of this dynamically.
}

#[derive(Clone, Copy, Debug)]
pub struct EntryPointName(pub &'static str);
