//! Types for the GetComponent RPC.
//!
//! This module defines the request and response types for the GetComponent RPC,
//! which returns component ABI and metadata for a deployed component. Supports
//! the default route path when the component index is unspecified.

use borsh::{BorshDeserialize, BorshSerialize};
use gen_contract_metadata::abi::Abi;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vm_primitives::EntityId;
use vm_primitives::gvm::{DefaultGvmOrigin, GvmComponentId};

/// Request for the GetComponent RPC.
///
/// Contains the component identifier to query. When the component index is
/// unspecified (entity manager), the handler resolves via the default route table.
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
pub struct GetComponentRequest {
    /// The component to get information for.
    pub component_id: GvmComponentId,
}

impl GetComponentRequest {
    /// Creates a new GetComponent request.
    pub fn new(component_id: GvmComponentId) -> Self {
        Self { component_id }
    }

    /// Returns the component being queried.
    pub fn component_id(&self) -> &GvmComponentId {
        &self.component_id
    }

    /// Returns the entity ID (component entity) from the component id.
    pub fn entity_id(&self) -> EntityId {
        *self.component_id.component_entity_id()
    }
}

/// Response payload returned by the GetComponent RPC.
///
/// Contains the component ABI, resolved component id, and owner.
#[derive(Debug, Clone, BorshSerialize, BorshDeserialize, Serialize, Deserialize, JsonSchema)]
pub struct GetComponentResponse {
    /// ABI for the component.
    pub abi: Abi,
    /// Resolved component identifier (includes index when resolved via default route).
    pub component_id: GvmComponentId,
    /// Owner of the component.
    pub owner: DefaultGvmOrigin,
}

impl GetComponentResponse {
    /// Creates a new GetComponent response.
    pub fn new(abi: Abi, component_id: GvmComponentId, owner: DefaultGvmOrigin) -> Self {
        Self {
            abi,
            component_id,
            owner,
        }
    }
}
