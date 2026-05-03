//! Events emitted by the fungible token contract.
//!
//! These events are emitted during token operations and can be observed
//! by external systems monitoring the blockchain.

use alloc::string::String;
use genie::{AmountInSubunits, DefaultGvmOrigin, GvmComponentId, GvmContract, event_type};

// =============================================================================
// Minting Events
// =============================================================================

/// Emitted when tokens are successfully minted.
#[event_type]
pub struct MintEvent {
    /// The amount of tokens minted.
    pub amount: AmountInSubunits,
    /// The holder component that received the minted tokens.
    pub destination: GvmComponentId,
    /// The new total supply after minting.
    pub new_total_supply: AmountInSubunits,
}

// =============================================================================
// Transfer Events
// =============================================================================

/// Emitted when a transfer is initiated (tokens debited from sender).
///
/// This event is emitted before the tokens are credited to the recipient.
#[event_type]
pub struct TransferInitiatedEvent {
    /// The amount of tokens being transferred.
    pub amount: AmountInSubunits,
    /// The holder component sending the tokens.
    pub from: GvmComponentId,
    /// The holder component receiving the tokens.
    pub to: GvmComponentId,
}

/// Emitted when a transfer with confirmation completes successfully.
#[event_type]
pub struct TransferCompletedEvent {
    /// The amount of tokens transferred.
    pub amount: AmountInSubunits,
    /// The holder component that sent the tokens.
    pub from: GvmComponentId,
    /// The holder component that received the tokens.
    pub to: GvmComponentId,
}

/// Emitted when tokens are received by a holder.
#[event_type]
pub struct ReceivedEvent {
    /// The amount of tokens received.
    pub amount_received: AmountInSubunits,
    /// The new balance after receiving.
    pub new_balance: AmountInSubunits,
    /// The origin that sent the tokens.
    pub from: DefaultGvmOrigin,
    /// The recipient holder component.
    pub to: GvmComponentId,
}

// =============================================================================
// Burn Events
// =============================================================================

/// Emitted when tokens are burned (permanently removed from circulation).
#[event_type]
pub struct BurnedEvent {
    /// The amount of tokens burned.
    pub amount_burned: AmountInSubunits,
    /// The holder component that burned the tokens.
    pub holder: GvmComponentId,
    /// The holder's new balance after burning.
    pub new_balance: AmountInSubunits,
}

// =============================================================================
// Coin Definition Events
// =============================================================================

/// Emitted when a fungible token contract is deployed, carrying all metadata
/// needed to populate the indexer's `coins` table.
#[event_type]
pub struct TokenDeployEvent {
    pub contract_id: GvmContract,
    pub name: String,
    pub symbol: String,
    pub decimals: u8,
    pub max_supply: AmountInSubunits,
}

// =============================================================================
// Installation Events
// =============================================================================

/// Emitted when an issuer component is successfully installed.
#[event_type]
pub struct IssuerInstalledEvent {
    /// The component ID of the newly installed issuer.
    pub issuer: GvmComponentId,
}

/// Emitted when a holder component is successfully installed.
#[event_type]
pub struct HolderInstalledEvent {
    /// The component ID of the newly installed holder.
    pub holder: GvmComponentId,
}
