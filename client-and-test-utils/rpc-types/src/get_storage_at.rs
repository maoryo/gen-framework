//! Types for the GetStorageAt RPC.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vm_primitives::{ComponentId, H256};

/// Request for the GetStorageAt RPC.
///
/// Contains the component identifier and storage key to query.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GetStorageAtRequest {
    component_id: ComponentId,
    key: H256,
}

impl GetStorageAtRequest {
    /// Creates a new GetStorageAt request.
    pub fn new(component_id: ComponentId, key: H256) -> Self {
        Self { component_id, key }
    }

    pub fn component_id(&self) -> &ComponentId {
        &self.component_id
    }

    pub fn key(&self) -> &H256 {
        &self.key
    }

    pub fn into_parts(self) -> (ComponentId, H256) {
        (self.component_id, self.key)
    }
}
