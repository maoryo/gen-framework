//! Types for the GetBlock RPC.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::BlockIndex;

/// Request for the GetBlock RPC.
///
/// Contains the block index to query.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GetBlockRequest {
    block_index: BlockIndex,
}

impl GetBlockRequest {
    /// Creates a new GetBlock request.
    pub fn new(block_index: BlockIndex) -> Self {
        Self { block_index }
    }

    pub fn block_index(&self) -> &BlockIndex {
        &self.block_index
    }
}
