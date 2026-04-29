use vm_primitives::gvm::{GvmComponentId, GvmContract};

/// Trait implemented by typed component clients that are anchored to a `GvmComponentId`.
///
/// This trait allows generic lifecycle helpers to construct typed clients from decoded
/// component identifiers returned by deploy and install flows.
pub trait FromComponentId: Sized {
    /// Constructs a typed client for the given component identifier.
    fn at(component_id: GvmComponentId) -> Self;

    /// Returns the component identifier associated with this client.
    fn component_id(&self) -> &GvmComponentId;

    /// Returns the `GvmContract` that owns this component.
    fn gvm_contract(&self) -> GvmContract {
        self.component_id().to_gvm_contract()
    }
}
