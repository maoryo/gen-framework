//! Types for the GetEntity RPC.
//!
//! This module defines the request and response types for the GetEntity RPC,
//! which returns entity information including owner and installed components.

use borsh::{BorshDeserialize, BorshSerialize};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vm_primitives::EntityId;
use vm_primitives::gvm::{DefaultGvmOrigin, GvmComponentId};

/// Request for the GetEntity RPC.
///
/// Contains the entity identifier to query.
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
pub struct GetEntityRequest {
    /// The entity to get information for.
    pub entity_id: EntityId,
}

impl GetEntityRequest {
    /// Creates a new GetEntity request.
    pub fn new(entity_id: EntityId) -> Self {
        Self { entity_id }
    }

    /// Returns the entity being queried.
    pub fn entity_id(&self) -> EntityId {
        self.entity_id
    }
}

/// Response payload returned by the GetEntity RPC.
///
/// Contains the entity owner and installed components.
#[derive(Debug, Clone, BorshSerialize, BorshDeserialize, Serialize, Deserialize, JsonSchema)]
pub struct GetEntityResponse {
    /// Owner of the entity.
    pub owner: DefaultGvmOrigin,
    /// Components installed on the entity.
    pub components: Vec<GvmComponentId>,
}

impl GetEntityResponse {
    /// Creates a new GetEntity response.
    pub fn new(owner: DefaultGvmOrigin, components: Vec<GvmComponentId>) -> Self {
        Self { owner, components }
    }
}
