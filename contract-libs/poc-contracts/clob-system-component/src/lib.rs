#![no_std]

//! # CLOB System Component Implementation
//!
//! This module provides a Central Limit Order Book (CLOB) system implementation for the Gen Virtual Machine,
//! enabling decentralized order matching and trading functionality.
//!
//! ## Architecture
//!
//! The CLOB system is built using a component-based architecture with the following components:
//!
//! - **System Component**: Manages CLOB configuration, order book state, and component coordination
//! - **Order Management**: Handles order placement, cancellation, and matching operations
//! - **Balance Management**: Manages trader balances and asset transfers
//!
//! ## Key Features
//!
//! - **Order Matching**: Efficient matching of buy and sell orders
//! - **Order Types**: Support for limit orders, market orders, and other order types
//! - **Balance Management**: Secure asset management for traders
//! - **Price-Time Priority**: Orders matched by price and time priority
//! - **Security**: Comprehensive validation and permission checks
// Metadata-only contract-ref changes do not always invalidate Cargo artifacts on their own.
// Keep this crate source touched when fixture contract identities change so dependent .o files are rebuilt.

extern crate alloc;

/// Error types for CLOB system operations
pub mod clob_system_errors;

/// Error utilities for consistent error handling
pub mod error_utils;

/// Order types for the CLOB system
pub mod order_types;

// Re-export order types for convenience
pub use order_types::{
    BookNotification, EnhancedOrderType, OrderId, OrderOption, OrderRequest, OrderType, Price,
    Quantity, Side,
};

/// Order book implementation
pub mod order_book_impl;

/// Account orders storage
pub mod account_orders;

/// Book notification utilities
pub mod book_notification_utils;

/// Account notification utilities
pub mod account_notification_utils;

/// Main CLOB system contract implementation
pub mod clob_system_contract;

// Re-export for convenience
pub use clob_system_errors::ClobSystemError;

pub use clob_system_contract::clob_system;
