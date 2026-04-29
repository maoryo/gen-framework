//! Types for the GetBalance RPC.
//!
//! This module defines the request type for the GEN token balance RPC.

use borsh::{BorshDeserialize, BorshSerialize};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vm_primitives::{EntityId, gvm::GvmContract};

/// Request for the GetBalance RPC.
///
/// Contains the entity identifier being queried and an optional contract override.
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    Serialize,
    Deserialize,
    JsonSchema,
)]
pub struct GetBalanceRequest {
    entity_id: EntityId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    gvm_contract: Option<GvmContract>,
}

impl GetBalanceRequest {
    /// Creates a new GetBalance request.
    pub fn new(entity_id: EntityId) -> Self {
        Self {
            entity_id,
            gvm_contract: None,
        }
    }

    /// Creates a new GetBalance request targeting a specific contract.
    pub fn with_contract(entity_id: EntityId, gvm_contract: GvmContract) -> Self {
        Self {
            entity_id,
            gvm_contract: Some(gvm_contract),
        }
    }

    /// Returns the entity being queried.
    pub fn entity_id(&self) -> EntityId {
        self.entity_id
    }

    /// Returns the explicitly requested contract, if any.
    pub fn gvm_contract(&self) -> Option<GvmContract> {
        self.gvm_contract
    }
}
