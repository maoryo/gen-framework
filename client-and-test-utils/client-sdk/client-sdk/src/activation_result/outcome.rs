use borsh::BorshDeserialize;
use gen_rpc_client::types::ActivationInfo;

use super::{ActivationResultError, decode_ok_bytes};

/// Result of waiting for an activation to complete.
///
/// Contains the raw result bytes and the full activation trace (all activations
/// in the call tree, in BFS traversal order).
///
/// The `terminal` field stores the activation that produced the result bytes,
/// guaranteeing that `result_bytes()` and `terminal_info()` always refer to the same
/// activation.
#[derive(Debug, Clone)]
pub struct TraceOutcome {
    result_bytes: Vec<u8>,
    trace: Vec<ActivationInfo>,
    terminal: ActivationInfo,
}

impl TraceOutcome {
    /// Creates a new trace outcome.
    ///
    /// # Arguments
    ///
    /// * `result_bytes` - The raw result bytes of the activation
    /// * `trace` - The full activation trace (all activations in BFS order)
    /// * `terminal` - The activation that produced `result_bytes`
    pub fn new(
        result_bytes: Vec<u8>,
        trace: Vec<ActivationInfo>,
        terminal: ActivationInfo,
    ) -> Self {
        Self {
            result_bytes,
            trace,
            terminal,
        }
    }

    /// Returns the raw activation result bytes.
    pub fn result_bytes(&self) -> &[u8] {
        &self.result_bytes
    }

    /// Explicitly decodes the raw result bytes into the requested type.
    pub fn result<R: BorshDeserialize>(&self) -> Result<R, ActivationResultError> {
        decode_ok_bytes(self.result_bytes())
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

    /// Consumes the outcome and returns the raw result bytes.
    pub fn into_result_bytes(self) -> Vec<u8> {
        self.result_bytes
    }

    /// Consumes the outcome and explicitly decodes the raw result bytes.
    pub fn into_result<R: BorshDeserialize>(self) -> Result<R, ActivationResultError> {
        decode_ok_bytes(&self.result_bytes)
    }

    /// Consumes the outcome and returns the terminal activation info.
    pub fn into_terminal_info(self) -> ActivationInfo {
        self.terminal
    }

    /// Consumes the outcome and returns the full activation trace.
    pub fn into_trace(self) -> Vec<ActivationInfo> {
        self.trace
    }

    /// Consumes the outcome and returns the decoded result and full trace.
    pub fn into_parts<R: BorshDeserialize>(
        self,
    ) -> Result<(R, Vec<ActivationInfo>), ActivationResultError> {
        let trace = self.trace;
        let result = decode_ok_bytes(&self.result_bytes)?;
        Ok((result, trace))
    }
}
