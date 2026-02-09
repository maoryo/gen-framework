use gen_rpc_client::types::ActivationInfo;

/// Result of waiting for an activation to complete.
///
/// Contains the decoded result and the full activation trace (all activations
/// in the call tree, in BFS traversal order).
///
/// The `last` field stores a clone of the last activation info, guaranteeing
/// access without runtime checks. This duplicates the last element but avoids
/// runtime assertions.
#[derive(Debug, Clone)]
pub struct TraceOutcome<R> {
    result: R,
    trace: Vec<ActivationInfo>,
    last: ActivationInfo,
}

impl<R> TraceOutcome<R> {
    /// Creates a new trace outcome.
    ///
    /// # Arguments
    ///
    /// * `result` - The decoded result of the activation
    /// * `trace` - The full activation trace (all activations in BFS order)
    /// * `last` - The last activation info (should be a clone of the last element in trace)
    pub(crate) fn new(result: R, trace: Vec<ActivationInfo>, last: ActivationInfo) -> Self {
        Self {
            result,
            trace,
            last,
        }
    }

    /// Returns a reference to the decoded result.
    pub fn result(&self) -> &R {
        &self.result
    }

    /// Returns the last activation info in the trace (the terminal activation).
    ///
    /// This is typically the activation that produced the decoded result.
    pub fn last_info(&self) -> &ActivationInfo {
        &self.last
    }

    /// Returns the full activation trace.
    ///
    /// The trace contains all activations in BFS traversal order, starting from
    /// the root activation. This allows access to events emitted at any point
    /// in the call tree.
    pub fn trace(&self) -> &[ActivationInfo] {
        &self.trace
    }

    /// Consumes the outcome and returns the decoded result.
    pub fn into_result(self) -> R {
        self.result
    }

    /// Consumes the outcome and returns the last activation info.
    pub fn into_last_info(self) -> ActivationInfo {
        self.last
    }

    /// Consumes the outcome and returns the full activation trace.
    pub fn into_trace(self) -> Vec<ActivationInfo> {
        self.trace
    }

    /// Consumes the outcome and returns the result and full trace.
    pub fn into_parts(self) -> (R, Vec<ActivationInfo>) {
        (self.result, self.trace)
    }
}
