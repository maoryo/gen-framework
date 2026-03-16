//! Types for the GetCurrentBlockIndex RPC.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::BlockIndex;

/// Request for the GetCurrentBlockIndex RPC.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GetCurrentBlockIndexRequest {}

impl GetCurrentBlockIndexRequest {
    /// Creates a new GetCurrentBlockIndex request.
    pub fn new() -> Self {
        Self::default()
    }
}

/// Response payload returned by the GetCurrentBlockIndex RPC.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GetCurrentBlockIndexResponse {
    block_index: BlockIndex,
}

impl GetCurrentBlockIndexResponse {
    /// Creates a new GetCurrentBlockIndex response.
    pub fn new(block_index: BlockIndex) -> Self {
        Self { block_index }
    }

    /// Returns the current finalized block index.
    pub fn block_index(&self) -> &BlockIndex {
        &self.block_index
    }
}
