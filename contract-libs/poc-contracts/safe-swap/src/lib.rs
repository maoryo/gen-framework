#![no_std]

//! # Safe Swap Protocol
//!
//! A Safe Swap Protocol that allows users to create atomic token swaps with guaranteed execution.
//! The protocol ensures that either both tokens are exchanged or neither, preventing partial swaps.
//! It allows bidirectional swaps between any two parties.

extern crate alloc;

/// Error types for safe swap operations
pub mod safe_swap_errors;

/// Safe swap utilities and helpers
pub mod safe_swap_utils;

/// Main safe swap contract implementation
pub mod safe_swap_contract;

// Re-export for convenience
pub use safe_swap_errors::SafeSwapError;
pub use safe_swap_utils::OrderState;

pub use safe_swap_contract::safe_swap;
