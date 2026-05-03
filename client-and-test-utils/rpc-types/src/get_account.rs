//! Types for the GetAccount RPC.
//!
//! This module defines the request and response types for the GetAccount RPC,
//! which returns account information including owner and installed components.

use borsh::{BorshDeserialize, BorshSerialize};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vm_primitives::gvm::{ComponentOwner, GvmAccount, GvmComponentId};

/// Request for the GetAccount RPC.
///
/// Contains the account to query.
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
pub struct GetAccountRequest {
    account: GvmAccount,
}

impl GetAccountRequest {
    /// Creates a new GetAccount request.
    pub fn new(account: GvmAccount) -> Self {
        Self { account }
    }

    /// Returns the account being queried.
    pub fn account(&self) -> GvmAccount {
        self.account
    }
}

/// Response payload returned by the GetAccount RPC.
///
/// Contains the account owner and installed components.
#[derive(Debug, Clone, BorshSerialize, BorshDeserialize, Serialize, Deserialize, JsonSchema)]
pub struct GetAccountResponse {
    /// Owner of the account.
    pub owner: ComponentOwner,
    /// Components installed on the account.
    pub components: Vec<GvmComponentId>,
}

impl GetAccountResponse {
    /// Creates a new GetAccount response.
    pub fn new(owner: ComponentOwner, components: Vec<GvmComponentId>) -> Self {
        Self { owner, components }
    }
}
