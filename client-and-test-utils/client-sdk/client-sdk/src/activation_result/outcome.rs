use gen_rpc_client::types::ActivationInfo;

/// Result of waiting for an activation to complete.
///
/// Contains the decoded result and the full activation trace (all activations
/// in the call tree, in BFS traversal order).
///
/// The `terminal` field stores the activation that produced the decoded result,
/// guaranteeing that `result()` and `terminal_info()` always refer to the same
/// activation.
#[derive(Debug, Clone)]
pub struct TraceOutcome<R> {
    result: R,
    trace: Vec<ActivationInfo>,
    terminal: ActivationInfo,
}

impl<R> TraceOutcome<R> {
    /// Creates a new trace outcome.
    ///
    /// # Arguments
    ///
    /// * `result` - The decoded result of the activation
    /// * `trace` - The full activation trace (all activations in BFS order)
    /// * `terminal` - The activation that produced `result`
    pub(crate) fn new(result: R, trace: Vec<ActivationInfo>, terminal: ActivationInfo) -> Self {
        Self {
            result,
            trace,
            terminal,
        }
    }

    /// Returns a reference to the decoded result.
    pub fn result(&self) -> &R {
        &self.result
    }

    /// Returns the terminal activation that produced the decoded result.
    pub fn terminal_info(&self) -> &ActivationInfo {
        &self.terminal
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

    /// Consumes the outcome and returns the terminal activation info.
    pub fn into_terminal_info(self) -> ActivationInfo {
        self.terminal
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
