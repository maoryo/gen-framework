//! Types for the SimulateActivation RPC.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{Base64Bytes, BlockIndex};

/// Request for the SimulateActivation RPC.
///
/// Contains the activation payload to dry-run (encoded as base64) and an
/// optional block height for point-in-time state reads. When `block_index`
/// is omitted, the server uses the latest finalized block.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SimulateActivationRequest {
    payload: Base64Bytes,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    block_index: Option<BlockIndex>,
}

impl SimulateActivationRequest {
    pub fn new(payload: Base64Bytes, block_index: Option<BlockIndex>) -> Self {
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

    pub fn block_index(&self) -> Option<&BlockIndex> {
        self.block_index.as_ref()
    }
}
