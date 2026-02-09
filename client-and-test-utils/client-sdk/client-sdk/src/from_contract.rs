//! Typed-contract construction helpers.
//!
//! This module provides the `FromContract` trait, used by [`crate::Client::at`] to construct
//! typed contract wrappers (typically generated from an ABI) from a generic [`crate::Contract`].

use crate::contract::Contract;
use crate::transport::Transport;

/// Constructs a typed client wrapper from a generic [`Contract`].
///
/// This trait exists to support ergonomics on [`crate::Client`] (e.g. `client.at::<MyContract<_>>(id)`),
/// and is implemented by generated contract clients.
///
/// # Panics
///
/// Implementations must not panic.
pub trait FromContract<T: Transport> {
    /// Creates `Self` from a generic contract handle.
    ///
    /// # Arguments
    ///
    /// * `contract` - A generic contract handle targeting the desired component ID
    ///
    /// # Returns
    ///
    /// Returns an instance of the typed client wrapper.
    fn from_contract(contract: Contract<T>) -> Self;
}
