use borsh::{BorshDeserialize, BorshSerialize};
use digest::Digest;
use ecalls::types::{ComponentCall, FunctionCall};
use gen_digest::HashDigest;
use vm_primitives::{UserOperationMetadata, gvm::GvmComponentHeader};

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

    pub fn into_parts(self) -> (FunctionCall, Option<UserOperationMetadata>) {
        (self.function_call, self.metadata)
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
/// The `target_header` carries the canonical component header. The activation
/// target entity is stored once at the activation level, so external
/// operations do not duplicate it here.
#[derive(Clone, Debug, PartialEq, Eq, Hash, BorshSerialize, BorshDeserialize)]
pub struct GvmWireExternalOperation {
    /// Canonical GVM external payload bytes.
    payload: GvmExternal,
    /// Canonical target component header for this operation.
    target_header: GvmComponentHeader,
}

impl GvmWireExternalOperation {
    /// Creates a GVM external-scope wire operation.
    ///
    /// # Arguments
    ///
    /// * `target_header` - Canonical component header for the operation
    /// * `payload` - Canonical GVM external payload
    ///
    /// # Returns
    ///
    /// Returns the shared external-scope GVM wire operation.
    pub fn new(target_header: GvmComponentHeader, payload: GvmExternal) -> Self {
        Self {
            payload,
            target_header,
        }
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
        let (target_header, payload) = super::component_call_to_header_and_payload(component_call);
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
