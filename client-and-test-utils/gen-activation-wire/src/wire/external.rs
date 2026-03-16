use borsh::{BorshDeserialize, BorshSerialize};
use digest::Digest;
use ecalls::types::{ComponentCall, FunctionCall};
use gen_digest::HashDigest;
use vm_primitives::{UserOperationMetadata, gvm::GvmComponentId};

use super::component_call_to_target_and_payload;

/// Shared GVM external payload bytes for canonical activation wire operations.
///
/// This stays aligned with the existing execution-facing payload shape so
/// backend crates can keep using it through re-exports while SDK and RPC code
/// gain a backend-free source of truth.
#[derive(Clone, Debug, PartialEq, Eq, Hash, BorshSerialize, BorshDeserialize)]
pub struct GvmExternal {
    /// Function entry point and serialized input for the target component call.
    function_call: FunctionCall,
    /// Optional user-provided delegated-access metadata.
    metadata: Option<UserOperationMetadata>,
}

impl GvmExternal {
    /// Creates a GVM external payload from function-call bytes.
    ///
    /// # Arguments
    ///
    /// * `function_call` - Function entry point and serialized input bytes
    ///
    /// # Returns
    ///
    /// Returns the shared GVM external payload without delegated-access
    /// metadata. This type intentionally uses `new()` plus `with_metadata()`
    /// instead of a builder because it has only two fields.
    pub fn new(function_call: FunctionCall) -> Self {
        Self {
            function_call,
            metadata: None,
        }
    }

    /// Returns the function call carried by this payload.
    pub fn function_call(&self) -> &FunctionCall {
        &self.function_call
    }

    /// Consumes the payload and returns its function call.
    pub fn into_function_call(self) -> FunctionCall {
        self.function_call
    }

    /// Returns delegated-access metadata when present.
    pub fn metadata(&self) -> Option<&UserOperationMetadata> {
        self.metadata.as_ref()
    }

    /// Returns this payload with delegated-access metadata attached.
    pub fn with_metadata(self, metadata: UserOperationMetadata) -> Self {
        Self {
            metadata: Some(metadata),
            ..self
        }
    }
}

impl HashDigest for GvmExternal {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        self.function_call.hash_digest(state);
        self.metadata.hash_digest(state);
    }
}

/// Shared GVM external-scope wire operation.
///
/// The `target` carries the canonical component identity needed to rebuild the
/// execution-side operation header later without depending on execution crates.
#[derive(Clone, Debug, PartialEq, Eq, Hash, BorshSerialize, BorshDeserialize)]
pub struct GvmWireExternalOperation {
    /// Canonical target component for this operation.
    target: GvmComponentId,
    /// Canonical GVM external payload bytes.
    payload: GvmExternal,
}

impl GvmWireExternalOperation {
    /// Creates a GVM external-scope wire operation.
    ///
    /// # Arguments
    ///
    /// * `target` - Canonical component target for the operation
    /// * `payload` - Canonical GVM external payload
    ///
    /// # Returns
    ///
    /// Returns the shared external-scope GVM wire operation.
    pub fn new(target: GvmComponentId, payload: GvmExternal) -> Self {
        Self { target, payload }
    }

    /// Creates a GVM external-scope wire operation from a `ComponentCall`.
    ///
    /// # Arguments
    ///
    /// * `component_call` - Client-buildable component call carrying target,
    ///   function-call bytes, and optional metadata
    ///
    /// # Returns
    ///
    /// Returns the shared external-scope GVM wire operation.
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

/// Shared external-scope operation enum stored inside canonical
/// `operations_payload` bytes.
#[derive(Clone, Debug, PartialEq, Eq, Hash, BorshSerialize, BorshDeserialize)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
#[non_exhaustive]
pub enum GenWireExternalOperation {
    /// GVM client-buildable external operation.
    GvmOperation(Box<GvmWireExternalOperation>) = 0,
}
