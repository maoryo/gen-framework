#![no_std]

//! # Escrow Implementation
//!
//! This module provides secure multi-party escrow functionality for the Gen Virtual Machine,
//! enabling temporary token holding with configurable release conditions and multiple
//! operation modes.
//!
//! ## Architecture
//!
//! The escrow system is built using a component-based architecture with three main components:
//!
//! - **System Component**: Manages escrow configuration and component coordination
//! - **Local Escrow Component**: Handles same-entity escrow operations (synchronous)
//! - **Remote Escrow Component**: Manages cross-entity escrow operations (asynchronous)
//!
//! ## Key Features
//!
//! - **Dual Operation Modes**: Support for both local and remote escrow operations
//! - **Configurable Funding**: Flexible funding source configuration and validation
//! - **Token Lifecycle Management**: Complete control over escrowed token lifecycle
//! - **Rebate Mechanisms**: Built-in support for partial or full rebates with optional burning
//! - **Security**: Comprehensive validation and permission checks

extern crate alloc;

/// Error types for escrow operations
pub mod escrow_errors;

/// Escrow utilities and helpers
pub mod escrow_utils;

/// Main escrow contract implementation
pub mod escrow_contract;

// Re-export for convenience
pub use escrow_errors::EscrowError;

pub use escrow_contract::escrow;
