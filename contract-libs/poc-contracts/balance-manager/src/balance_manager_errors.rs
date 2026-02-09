//! Error types for the Balance Manager contract.
//!
//! This module defines all possible errors that can occur during Balance Manager operations.

extern crate alloc;

use alloc::string::{String, ToString};
use genie::{AmountInSubunits, GvmContract, error_type};

/// Possible errors for the Balance Manager contract.
#[error_type]
pub enum BalanceManagerError {
    /// Asset (base or quote) is not configured.
    #[error("{asset_name} asset is not set")]
    AssetNotSet { asset_name: String },

    /// Token holder component is not installed.
    #[error("{holder_name} holder is not installed")]
    HolderNotInstalled { holder_name: String },

    /// Required component is not installed.
    #[error("{component_name} is not installed")]
    ComponentNotInstalled { component_name: String },

    /// Required component is not set/configured.
    #[error("{component_name} is not set")]
    ComponentNotSet { component_name: String },

    /// Arithmetic overflow during collateral calculation.
    #[error("Collateral calculation overflow")]
    CollateralOverflow,

    /// Invalid asset contract provided.
    #[error("Invalid asset contract: {asset_contract:?}. Must be base or quote asset")]
    InvalidAsset { asset_contract: GvmContract },

    /// Insufficient balance for the requested operation.
    #[error("Insufficient balance: available={available:?}, required={required:?}")]
    InsufficientBalance {
        available: AmountInSubunits,
        required: AmountInSubunits,
    },

    /// Insufficient collateral to place the order.
    #[error("Insufficient collateral: available={available}, required={required}")]
    InsufficientCollateral { available: u64, required: u64 },

    /// Cancel order is missing the order ID to cancel.
    #[error("Cancel order requires an order_id_to_cancel")]
    MissingOrderIdToCancel,

    /// Order ID counter has overflowed.
    #[error("Order ID counter overflow - maximum number of orders reached")]
    OrderIdOverflow,
}
