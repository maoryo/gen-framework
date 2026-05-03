//! Types for the GetBalance RPC.
//!
//! This module defines the request type for the GEN token balance RPC.

use borsh::{BorshDeserialize, BorshSerialize};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vm_primitives::gvm::{GvmAccount, GvmContract};

/// Request for the GetBalance RPC.
///
/// Contains the account being queried and an optional contract override.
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
    account: GvmAccount,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    gvm_contract: Option<GvmContract>,
}

impl GetBalanceRequest {
    /// Creates a new GetBalance request.
    pub fn new(account: GvmAccount) -> Self {
        Self {
            account,
            gvm_contract: None,
        }
    }

    /// Creates a new GetBalance request targeting a specific contract.
    pub fn with_contract(account: GvmAccount, gvm_contract: GvmContract) -> Self {
        Self {
            account,
            gvm_contract: Some(gvm_contract),
        }
    }

    /// Returns the account being queried.
    pub fn account(&self) -> GvmAccount {
        self.account
    }

    /// Returns the explicitly requested contract, if any.
    pub fn gvm_contract(&self) -> Option<GvmContract> {
        self.gvm_contract
    }
}
