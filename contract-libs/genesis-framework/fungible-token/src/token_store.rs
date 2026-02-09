//! Token storage types for the fungible token protocol.
//!
//! This module contains the core data structures used for token state:
//! - [`Metadata`] - Global token configuration stored in the system component
//! - [`TokenStore`] - Per-holder balance storage
//! - [`Decimals`] / [`Uris`] - Supporting types for token configuration

use crate::fungible_token_errors::FungibleTokenError;
use alloc::string::String;
use borsh::{BorshDeserialize, BorshSerialize};
use genie::prelude::Component;
use genie::{AmountInSubunits, CallerIdentity, GvmComponentId, Result, ensure};
// =============================================================================
// Token Configuration Types
// =============================================================================

/// Number of decimal places for the token.
///
/// For example, a token with `Decimals(9)` means 1 token = 1,000,000,000 subunits.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, BorshSerialize, BorshDeserialize)]
pub struct Decimals(u8);

impl Decimals {
    pub fn new(value: u8) -> Self {
        Self(value)
    }

    pub fn value(&self) -> u8 {
        self.0
    }
}

/// Optional URI links associated with a token.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, BorshSerialize, BorshDeserialize)]
pub struct Uris {
    /// URI to the token's icon/logo image
    pub icon_uri: Option<String>,
    /// URI to the token's website
    pub website_uri: Option<String>,
}

impl Uris {
    /// Creates a new `Uris` instance with the given icon and website URIs.
    pub fn new(icon_uri: Option<String>, website_uri: Option<String>) -> Self {
        Self {
            icon_uri,
            website_uri,
        }
    }
}

// =============================================================================
// Metadata (System Component Storage)
// =============================================================================

/// Complete metadata for a fungible token.
///
/// Stored in the system component and provides the "single source of truth"
/// for token configuration and supply tracking.
#[derive(Clone, Debug, BorshSerialize, BorshDeserialize)]
pub struct Metadata {
    /// Human-readable name (e.g., "Gen Token")
    pub name: String,
    /// Short ticker symbol (e.g., "GEN")
    pub symbol: String,
    /// Number of decimal places
    pub decimals: Decimals,
    /// Optional URI to token icon
    pub icon_uri: Option<String>,
    /// Optional URI to token website
    pub website_uri: Option<String>,
    /// Current circulating supply (updated on mint/burn)
    pub current_supply: AmountInSubunits,
    /// Maximum allowed supply (enforced during minting)
    pub maximum_supply: AmountInSubunits,
    /// Whether minting is enabled
    pub mint_capability: bool,
    /// The authorized issuer (set at deploy time: either explicitly or defaults to deployer)
    pub issuer: CallerIdentity,
}

impl Metadata {
    /// Creates new token metadata with the specified configuration.
    ///
    /// # Arguments
    ///
    /// * `name` - Human-readable token name
    /// * `symbol` - Short ticker symbol
    /// * `decimals` - Number of decimal places
    /// * `uris` - Optional icon and website URIs
    /// * `maximum_supply` - Maximum mint-able supply
    /// * `issuer` - Pre-authorized issuer (None = deployer becomes the authorized issuer)
    pub fn new(
        name: String,
        symbol: String,
        decimals: Decimals,
        uris: Uris,
        maximum_supply: AmountInSubunits,
        optional_issuer: Option<GvmComponentId>,
    ) -> Self {
        let issuer = if let Some(optional_issuer) = optional_issuer {
            CallerIdentity::Component(optional_issuer)
        } else {
            Component::current_operation_context().from
        };

        Self {
            name,
            symbol,
            decimals,
            icon_uri: uris.icon_uri,
            website_uri: uris.website_uri,
            current_supply: AmountInSubunits(0),
            maximum_supply,
            mint_capability: true,
            issuer,
        }
    }
}

// =============================================================================
// TokenStore (Holder Component Storage)
// =============================================================================

/// Per-holder token balance storage.
///
/// Each holder component stores one `TokenStore` containing the entity's
/// current balance. All balance operations (credit/debit) go through this type.
#[derive(Clone, Debug, BorshSerialize, BorshDeserialize)]
pub struct TokenStore {
    balance: AmountInSubunits,
}

impl Default for TokenStore {
    fn default() -> Self {
        Self::new()
    }
}

impl TokenStore {
    /// Creates a new token store with zero balance.
    pub fn new() -> Self {
        Self {
            balance: AmountInSubunits(0),
        }
    }

    /// Returns the current balance.
    pub fn balance(&self) -> AmountInSubunits {
        self.balance
    }

    /// Credits (adds) tokens to the balance.
    ///
    /// # Errors
    ///
    /// Returns `FungibleTokenError::IntegerArithmeticOverflow` if the addition
    /// would overflow. In practice, this should never happen as the total supply
    /// is bounded by the system component.
    pub fn credit(&mut self, amount: AmountInSubunits) -> Result<()> {
        let current = self.balance;
        self.balance = current
            .checked_add(amount)
            .ok_or(FungibleTokenError::IntegerArithmeticOverflow { current, amount })?;
        Ok(())
    }

    /// Debits (subtracts) tokens from the balance.
    ///
    /// # Errors
    ///
    /// Returns `FungibleTokenError::InsufficientFunds` if the balance is
    /// less than the requested amount.
    pub fn debit(&mut self, amount: AmountInSubunits) -> Result<()> {
        ensure!(
            amount > 0,
            FungibleTokenError::AmountMustBeGreaterThanZero { amount }
        );
        let current = self.balance;
        self.balance =
            current
                .checked_sub(amount)
                .ok_or(FungibleTokenError::InsufficientFunds {
                    available: current,
                    required: amount,
                })?;
        Ok(())
    }
}
