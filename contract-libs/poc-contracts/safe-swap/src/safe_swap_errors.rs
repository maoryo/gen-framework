extern crate alloc;

use alloc::string::ToString;
use genie::error_type;

/// Possible errors for safe swap.
#[error_type]
pub enum SafeSwapError {
    /// Insufficient funds to perform operation
    #[error("Insufficient funds to perform operation")]
    InsufficientFunds,
    /// Invalid swap parameters
    #[error("Invalid swap parameters")]
    InvalidSwapParameters,
    /// Exchange is already in progress
    #[error("Exchange is already in progress")]
    ExchangeInProgress,
    /// Orders do not match
    #[error("Orders do not match")]
    OrdersDoNotMatch,
    /// No order is set
    #[error("No order is set")]
    NoOrderSet,
    /// Partner does not match expected partner
    #[error("Partner does not match expected partner")]
    PartnerMismatch,
}
