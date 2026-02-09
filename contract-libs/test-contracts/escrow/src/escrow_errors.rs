extern crate alloc;

use alloc::string::ToString;
use genie::error_type;

/// Possible errors for escrow.
#[error_type]
pub enum EscrowError {
    /// Integer overflow encountered
    #[error("Operation would result in arithmetic overflow")]
    IntegerArithmeticOverflow,
    /// Funding source is not on the same entity as the holder
    #[error("Funding source is located on the wrong entity")]
    FundingSourceMisconfiguration,
    /// No funding source is set
    #[error("No funding source is set")]
    NoFundingSourceIsSet,
    /// Insufficient funds to perform operation
    #[error("Insufficient funds to perform operation")]
    InsufficientFunds,
    /// Holder systems mismatch
    #[error("Holder systems mismatch")]
    HolderSystemsMismatch,
}
