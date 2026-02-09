//! Error utilities for the CLOB system component
//!
//! This module provides common error creation helpers to reduce boilerplate
//! and ensure consistent error messages throughout the contract.

use crate::ClobSystemError;
use alloc::string::ToString;

/// Creates an error for when base/quote assets are already set
pub fn assets_already_set_error() -> ClobSystemError {
    ClobSystemError::AssetsAlreadySet
}

/// Creates an error for when the order book is not initialized
pub fn book_not_initialized_error() -> ClobSystemError {
    ClobSystemError::BookNotInitialized
}

/// Creates an error for when a CLOB account is installed by a signer instead of a component
pub fn invalid_installer_error() -> ClobSystemError {
    ClobSystemError::InvalidInstaller
}

/// Creates an error for when an order is not found
///
/// # Arguments
///
/// * `order_id` - The order ID that was not found
pub fn order_not_found_error(order_id: u64) -> ClobSystemError {
    ClobSystemError::OrderNotFound { order_id }
}

/// Creates an error for when a holder is not installed
///
/// # Arguments
///
/// * `holder_name` - The name of the holder (e.g., "Base locked assets", "Quote locked assets")
pub fn holder_not_installed_error(holder_name: &str) -> ClobSystemError {
    ClobSystemError::HolderNotInstalled {
        holder_name: holder_name.to_string(),
    }
}

/// Creates an error for when an asset is not set
///
/// # Arguments
///
/// * `asset_name` - The name of the asset (e.g., "Base", "Quote")
pub fn asset_not_set_error(asset_name: &str) -> ClobSystemError {
    ClobSystemError::AssetNotSet {
        asset_name: asset_name.to_string(),
    }
}
