//! Types for the GetBalances RPC.
//!
//! This module defines the request and response types for querying all
//! fungible balances owned by an entity.

use crate::Amount;
use borsh::{BorshDeserialize, BorshSerialize};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use vm_primitives::EntityId;
use vm_primitives::gvm::GvmContract;

/// Request for the GetBalances RPC.
///
/// Contains the entity identifier whose balances are being queried.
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
pub struct GetBalancesRequest {
    entity_id: EntityId,
}

impl GetBalancesRequest {
    /// Creates a new GetBalances request.
    pub fn new(entity_id: EntityId) -> Self {
        Self { entity_id }
    }

    /// Returns the entity being queried.
    pub fn entity_id(&self) -> EntityId {
        self.entity_id
    }
}

/// Response payload returned by the GetBalances RPC.
///
/// Contains the balances keyed by contract.
///
/// A `BTreeMap` is used so responses have a stable key order across runs and
/// serialization formats.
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
pub struct GetBalancesResponse {
    pub balances: BTreeMap<GvmContract, Amount>,
}

impl GetBalancesResponse {
    /// Creates a new GetBalances response.
    pub fn new(balances: BTreeMap<GvmContract, Amount>) -> Self {
        Self { balances }
    }
}
