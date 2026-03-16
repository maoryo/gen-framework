use borsh::{BorshDeserialize, BorshSerialize};
use ecalls::types::ComponentCall;
use vm_primitives::gvm::GvmComponentId;

use super::{GvmExternal, component_call_to_target_and_payload};

/// Shared GVM read-only-scope wire operation.
///
/// Read-only operations use the same client-buildable GVM payload shape as
/// external activations but remain a distinct wire type so the scope stays
/// explicit in the canonical payload codec.
#[derive(Clone, Debug, PartialEq, Eq, Hash, BorshSerialize, BorshDeserialize)]
pub struct GvmWireReadOnlyOperation {
    /// Canonical target component for this operation.
    target: GvmComponentId,
    /// Canonical GVM external payload bytes reused by the read-only scope.
    payload: GvmExternal,
}

impl GvmWireReadOnlyOperation {
    /// Creates a GVM read-only-scope wire operation.
    ///
    /// # Arguments
    ///
    /// * `target` - Canonical component target for the operation
    /// * `payload` - Canonical GVM read-only payload
    ///
    /// # Returns
    ///
    /// Returns the shared read-only-scope GVM wire operation.
    pub fn new(target: GvmComponentId, payload: GvmExternal) -> Self {
        Self { target, payload }
    }

    /// Creates a GVM read-only-scope wire operation from a `ComponentCall`.
    ///
    /// # Arguments
    ///
    /// * `component_call` - Client-buildable component call carrying target,
    ///   function-call bytes, and optional metadata
    ///
    /// # Returns
    ///
    /// Returns the shared read-only-scope GVM wire operation.
    pub fn from_component_call(component_call: ComponentCall) -> Self {
        let (target, payload) = component_call_to_target_and_payload(component_call);
        Self::new(target, payload)
    }

    /// Returns the canonical target component.
    pub const fn target(&self) -> GvmComponentId {
        self.target
    }

    /// Returns the canonical GVM payload.
    pub fn payload(&self) -> &GvmExternal {
        &self.payload
    }

    /// Consumes the wire operation and returns its target and payload.
    pub fn into_parts(self) -> (GvmComponentId, GvmExternal) {
        (self.target, self.payload)
    }
}

/// Shared read-only-scope operation enum stored inside canonical
/// `operations_payload` bytes.
#[derive(Clone, Debug, PartialEq, Eq, Hash, BorshSerialize, BorshDeserialize)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
#[non_exhaustive]
pub enum GenWireReadOnlyOperation {
    /// GVM client-buildable read-only operation.
    GvmOperation(Box<GvmWireReadOnlyOperation>) = 0,
}
