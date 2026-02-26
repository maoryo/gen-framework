//! Test fixture module used for ABI import resolution tests.
//!
//! These types mimic types defined in another crate module so the ABI
//! generator can attempt to read them via collected `use` statements.

use alloc::string::String;
use borsh::{BorshDeserialize, BorshSerialize};

/// Simple test struct that should be discoverable via `crate::tests::fixtures::token_store::Metadata`.
#[derive(Clone, Debug, BorshSerialize, BorshDeserialize)]
pub struct Metadata {
    pub name: String,
    pub value: u64,
}

/// Another struct to ensure multiple definitions can live in the same fixture.
#[derive(Clone, Debug, BorshSerialize, BorshDeserialize)]
pub struct TokenStore {
    pub balance: u64,
}

/// Test enum that should be discoverable via `crate::tests::fixtures::token_store::TokenStatus`.
#[derive(Clone, Debug, BorshSerialize, BorshDeserialize)]
pub enum TokenStatus {
    Active,
    Frozen,
    Burned,
}

/// Test enum with data variants to verify complex enum resolution.
#[derive(Clone, Debug, BorshSerialize, BorshDeserialize)]
pub enum TokenEvent {
    Transfer { from: u64, to: u64, amount: u64 },
    Mint(u64),
    Burn(u64),
}

/// Type alias that should resolve to u64.
pub type TokenAmount = u64;

/// Type alias that should resolve to String.
pub type TokenName = String;

/// Type alias to an external crate type, used to test unresolved ABI emission.
pub type ExternalSystemTypeAlias = gen_system_types::SystemType;
