#![no_std]

//! # Balance Manager Implementation
//!
//! This module provides balance management functionality for the Gen Virtual Machine,
//! enabling users to manage their assets by:
//! - Holding fungible tokens in a holder sub-component
//! - Managing a CLOB account sub-component for trading
//! - Providing deposit and withdrawal functionality
//!
//! ## Architecture
//!
//! The Balance Manager is built using a component-based architecture:
//!
//! - **System Component**: Manages Balance Manager configuration and component coordination
//! - **Balance Manager Component**: Handles asset management, deposits, and withdrawals
//!
//! ## Key Features
//!
//! - **Token Management**: Secure holding of fungible tokens via sub-component holders
//! - **CLOB Integration**: Integration with CLOB system for trading operations
//! - **Deposit/Withdraw**: User-friendly deposit and withdrawal operations
//! - **Security**: Comprehensive validation and permission checks
// Metadata-only contract-ref changes do not always invalidate Cargo artifacts on their own.
// Keep this crate source touched when fixture contract identities change so dependent .o files are rebuilt.

extern crate alloc;

/// Error types for the Balance Manager contract
pub mod balance_manager_errors;

/// Asset utilities for token holder resolution
pub mod asset_utils;

/// Order utilities for order parameter handling
pub mod order_utils;

/// Order types for the Balance Manager API
pub mod bm_order_types;

/// Main Balance Manager contract implementation
pub mod balance_manager_contract;

pub use balance_manager_contract::balance_manager;
pub use balance_manager_errors::BalanceManagerError;
