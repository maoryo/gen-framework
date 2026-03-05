//! Types for the EntityFaucet RPC (test-only).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vm_primitives::EntityId;

/// Request for the EntityFaucet RPC.
///
/// Contains the entity to create via the faucet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct EntityFaucetRequest {
    entity_id: EntityId,
}

impl EntityFaucetRequest {
    /// Creates a new EntityFaucet request.
    pub fn new(entity_id: EntityId) -> Self {
        Self { entity_id }
    }

    pub fn entity_id(&self) -> EntityId {
        self.entity_id
    }
}
