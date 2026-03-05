//! Types for the GetTrace RPC.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vm_primitives::TransactionId;

/// Request for the GetTrace RPC.
///
/// Contains the trace (transaction) identifier to query.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GetTraceRequest {
    trace_id: TransactionId,
}

impl GetTraceRequest {
    /// Creates a new GetTrace request.
    pub fn new(trace_id: TransactionId) -> Self {
        Self { trace_id }
    }

    pub fn trace_id(&self) -> TransactionId {
        self.trace_id
    }
}
