//! Types for the GetBalances RPC.
//!
//! This module defines the request and response types for querying all
//! fungible balances owned by an account.

use crate::Amount;
use borsh::{BorshDeserialize, BorshSerialize};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use vm_primitives::gvm::{GvmAccount, GvmContract};

/// Request for the GetBalances RPC.
///
/// Contains the account whose balances are being queried.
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
    account: GvmAccount,
}

impl GetBalancesRequest {
    /// Creates a new GetBalances request.
    pub fn new(account: GvmAccount) -> Self {
        Self { account }
    }

    /// Returns the account being queried.
    pub fn account(&self) -> GvmAccount {
        self.account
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
