//! Types for the FundAccount RPC (test-only).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vm_primitives::EntityId;

use crate::Amount;

/// Request for the FundAccount RPC.
///
/// Contains the entity to fund and the amount.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FundAccountRequest {
    entity_id: EntityId,
    amount: Amount,
}

impl FundAccountRequest {
    /// Creates a new FundAccount request.
    pub fn new(entity_id: EntityId, amount: Amount) -> Self {
        Self { entity_id, amount }
    }

    pub fn entity_id(&self) -> EntityId {
        self.entity_id
    }

    pub fn amount(&self) -> Amount {
        self.amount
    }
}
