//! Types for the GetActivation RPC.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vm_primitives::ActivationId;

/// Request for the GetActivation RPC.
///
/// Contains the activation identifier to query.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GetActivationRequest {
    activation_id: ActivationId,
}

impl GetActivationRequest {
    /// Creates a new GetActivation request.
    pub fn new(activation_id: ActivationId) -> Self {
        Self { activation_id }
    }

    pub fn activation_id(&self) -> ActivationId {
        self.activation_id
    }
}
