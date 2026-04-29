#![no_std]

//! # Fungible Token Implementation
//!
//! This module provides a complete fungible token implementation compatible with standard
//! token interfaces, featuring a component-based architecture that separates concerns
//! between system management, token issuance, and token holding.
//!
//! ## Architecture
//!
//! The fungible token is implemented using three main components:
//!
//! - **System Component**: Manages global token metadata, supply tracking, and component installation
//! - **Issuer Component**: Handles token minting operations with proper authorization
//! - **Holder Component**: Manages individual token balances and transfer operations
//!
//! ## Key Features
//!
//! - **Metadata Management**: Complete token information including name, symbol, decimals, and URIs
//! - **Supply Control**: Configurable maximum supply with overflow protection
//! - **Minting Control**: Authorized minting with capability management
//! - **Transfer Operations**: Both local (same-entity) and remote (cross-entity) transfers
//! - **Burning Capability**: Token destruction with supply adjustment
//! - **Security**: Comprehensive permission checks and arithmetic safety
//!
//! Integration tests may pin contract-ref metadata for this contract to explicit
//! fixture signer keys so mocked-runtime deployments stay stable across runs.

extern crate alloc;

/// Error types for fungible token operations
pub mod fungible_token_errors;

/// Events emitted by the fungible token contract
pub mod fungible_token_events;

/// Token storage utilities
pub mod token_store;

/// Main fungible token contract implementation
pub mod fungible_token_contract;

// Re-export for convenience
pub use fungible_token_contract::fungible_token::FungibleTokenClient;

// re-export errors for convenience
pub use fungible_token_errors::FungibleTokenError;
