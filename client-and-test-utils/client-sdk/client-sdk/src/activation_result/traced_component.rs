//! Result type for install/deploy operations that provides both the component and trace.

use gen_rpc_client::types::ActivationInfo;

/// Result of an install or deploy operation containing both the component client and activation trace.
///
/// This type allows access to events emitted during installation/deployment while still
/// providing convenient access to the resulting component client.
///
/// # Example
///
/// ```ignore
/// let result = my_protocol::install_issuer(account, &client, contract).await?;
///
/// // Access events from the installation
/// for info in result.trace() {
///     // Process activation info and events
/// }
///
/// // Get the component client for subsequent calls
/// let issuer = result.into_component();
/// issuer.mint(...).await?;
/// ```
#[derive(Debug, Clone)]
pub struct TracedComponent<C> {
    component: C,
    trace: Vec<ActivationInfo>,
}

impl<C> TracedComponent<C> {
    /// Creates a new traced component with the given component and trace.
    pub fn new(component: C, trace: Vec<ActivationInfo>) -> Self {
        Self { component, trace }
    }

    /// Returns a reference to the component client.
    pub fn component(&self) -> &C {
        &self.component
    }

    /// Returns the full activation trace.
    ///
    /// The trace contains all activations in BFS traversal order, starting from
    /// the root activation. This allows access to events emitted at any point
    /// during the install/deploy operation.
    pub fn trace(&self) -> &[ActivationInfo] {
        &self.trace
    }

    /// Consumes the result and returns just the component client.
    ///
    /// Use this when you don't need access to the trace.
    pub fn into_component(self) -> C {
        self.component
    }

    /// Consumes the result and returns both the component client and trace.
    pub fn into_parts(self) -> (C, Vec<ActivationInfo>) {
        (self.component, self.trace)
    }
}
