use borsh::{BorshDeserialize, BorshSerialize};
use ecalls::types::ComponentCall;
use vm_primitives::gvm::GvmComponentHeader;

use super::{GvmExternal, component_call_to_header_and_payload};

/// Shared GVM read-only-scope wire operation.
///
/// Read-only operations use the same client-buildable GVM payload shape as
/// external activations but remain a distinct wire type so the scope stays
/// explicit in the canonical payload codec.
#[derive(Clone, Debug, PartialEq, Eq, Hash, BorshSerialize, BorshDeserialize)]
pub struct GvmWireReadOnlyOperation {
    /// Canonical GVM external payload bytes reused by the read-only scope.
    payload: GvmExternal,
    /// Canonical target component header for this operation.
    target_header: GvmComponentHeader,
}

impl GvmWireReadOnlyOperation {
    /// Creates a GVM read-only-scope wire operation.
    ///
    /// # Arguments
    ///
    /// * `target_header` - Canonical component header for the operation
    /// * `payload` - Canonical GVM read-only payload
    ///
    /// # Returns
    ///
    /// Returns the shared read-only-scope GVM wire operation.
    pub fn new(target_header: GvmComponentHeader, payload: GvmExternal) -> Self {
        Self {
            payload,
            target_header,
        }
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
        let (target_header, payload) = component_call_to_header_and_payload(component_call);
        Self::new(target_header, payload)
    }

    /// Returns the canonical target component header.
    pub const fn target_header(&self) -> GvmComponentHeader {
        self.target_header
    }

    /// Returns the canonical GVM payload.
    pub fn payload(&self) -> &GvmExternal {
        &self.payload
    }

    /// Consumes the wire operation and returns its target header and payload.
    pub fn into_parts(self) -> (GvmComponentHeader, GvmExternal) {
        (self.target_header, self.payload)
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
