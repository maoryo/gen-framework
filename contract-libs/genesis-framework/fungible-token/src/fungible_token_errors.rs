extern crate alloc;

use alloc::string::{String, ToString};
use genie::{AmountInSubunits, CallerIdentity, EntityId, error_type};

/// Possible errors for fungible tokens.
#[error_type]
pub enum FungibleTokenError {
    #[error("Operation would result in arithmetic overflow (current: {current}, amount: {amount})")]
    IntegerArithmeticOverflow {
        current: AmountInSubunits,
        amount: AmountInSubunits,
    },
    #[error(
        "Operation would result in arithmetic underflow (current: {current}, amount: {amount})"
    )]
    IntegerArithmeticUnderflow {
        current: AmountInSubunits,
        amount: AmountInSubunits,
    },
    #[error("Insufficient funds (available: {available}, required: {required})")]
    InsufficientFunds {
        available: AmountInSubunits,
        required: AmountInSubunits,
    },
    #[error("Amount must be greater than 0 (got: {amount})")]
    AmountMustBeGreaterThanZero { amount: AmountInSubunits },
    #[error("Amount exceeds current supply")]
    AmountExceedsCurrentSupply,
    #[error("Minting is disabled")]
    MintingDisabled,
    #[error("Maximum supply exceeded (attempted: {attempted}, maximum: {maximum})")]
    MaximumSupplyExceeded {
        attempted: AmountInSubunits,
        maximum: AmountInSubunits,
    },
    #[error("Name too long")]
    NameTooLong,
    #[error("Symbol too long")]
    SymbolTooLong,
    #[error("Decimals too high")]
    DecimalsTooHigh,
    #[error("Icon URI too long")]
    IconUriTooLong,
    #[error("Website URI too long")]
    WebsiteUriTooLong,
    #[error("Invalid system installation argument")]
    InvalidSystemInstallationArgument,
    #[error("Issuer already installed")]
    IssuerAlreadyInstalled,
    #[error("Caller is not the issuer (caller: {caller:?}, issuer: {issuer:?})")]
    CallerIsNotTheIssuer {
        caller: CallerIdentity,
        issuer: CallerIdentity,
    },
    #[error("Caller must be a component (got: {caller:?})")]
    CallerMustBeComponent { caller: CallerIdentity },
    #[error(
        "UndefinedEntity error entity did not match callback target entity (error_entity_id: {error_entity_id:?}, callback_entity_id: {callback_entity_id:?})"
    )]
    UndefinedEntityDidNotMatchCallbackTarget {
        error_entity_id: EntityId,
        callback_entity_id: EntityId,
    },
    #[error(
        "Remote transfer failed and refund also failed (delivery_error: {delivery_error}, refund_error: {refund_error})"
    )]
    TransferFailedWithRefundError {
        delivery_error: String,
        refund_error: String,
    },
    #[error(
        "Mint receive failed and supply revert also failed (delivery_error: {delivery_error}, revert_error: {revert_error})"
    )]
    MintFailedWithSupplyRevertError {
        delivery_error: String,
        revert_error: String,
    },
    #[error(
        "Burn supply update failed and refund also failed (delivery_error: {delivery_error}, refund_error: {refund_error})"
    )]
    BurnFailedWithRefundError {
        delivery_error: String,
        refund_error: String,
    },
}
