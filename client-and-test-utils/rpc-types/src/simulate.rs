//! Types for the RunTrace RPC.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{Base64Bytes, BlockIndex};

/// Request for the RunTrace RPC.
///
/// Contains the activation payload to dry-run (encoded as base64) and the
/// target block height for point-in-time state reads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RunTraceRequest {
    payload: Base64Bytes,
    block_index: BlockIndex,
}

impl RunTraceRequest {
    pub fn new(payload: Base64Bytes, block_index: BlockIndex) -> Self {
        Self {
            payload,
            block_index,
        }
    }

    pub fn payload(&self) -> &Base64Bytes {
        &self.payload
    }

    pub fn into_payload(self) -> Base64Bytes {
        self.payload
    }

    pub fn block_index(&self) -> &BlockIndex {
        &self.block_index
    }
}
