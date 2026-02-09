use alloc::string::{String, ToString};
use genie::error_type;

/// Possible errors for CLOB system operations.
#[error_type]
pub enum ClobSystemError {
    /// Base and quote assets are already set for this book.
    #[error("Base and quote assets are already set for this book")]
    AssetsAlreadySet,

    /// Order book is not initialized yet.
    #[error("Order book has not been initialized - set base/quote assets first")]
    BookNotInitialized,

    /// CLOB account must be installed by a component, not an external signer.
    #[error("CLOB account must be installed by a component, not an external signer")]
    InvalidInstaller,

    /// Order not found in account orders.
    #[error("Order {order_id:?} not found")]
    OrderNotFound { order_id: u64 },

    /// Required holder is not installed.
    #[error("{holder_name} holder is not installed")]
    HolderNotInstalled { holder_name: String },

    /// Required asset is not set.
    #[error("{asset_name} asset is not set")]
    AssetNotSet { asset_name: String },

    /// Token holder not set for order - required for asset transfers.
    #[error("Token holder not set for matched order - cannot transfer assets")]
    TokenHolderNotSet,
}
