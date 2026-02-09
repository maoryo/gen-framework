//! Spawn utilities for asynchronous component calls.
//!
//! This module provides the `spawn` function for executing component calls
//! asynchronously with optional callbacks.

use crate::prelude::{ComponentCallFuture, SpawnHandle};
use borsh::BorshDeserialize;

/// Spawns a component call future for asynchronous execution.
///
/// This is the idiomatic way to spawn fire-and-forget calls or calls with callbacks.
/// It's equivalent to calling `.spawn()` on the future directly, but reads more
/// naturally in Rust code.
///
/// # Examples
///
/// ```ignore
/// // Fire-and-forget
/// genie::spawn(client.holder.remote.receive(amount));
///
/// // With error callback
/// genie::spawn(client.holder.remote.receive(amount))
///     .on_error(self.callbacks().handle_error);
///
/// // With both success and error callbacks
/// genie::spawn(client.holder.remote.receive(amount))
///     .on_error(self.callbacks().handle_error)
///     .on_success(self.callbacks().handle_success);
/// ```
pub fn spawn<T, Args>(future: ComponentCallFuture<T, Args>) -> SpawnHandle<T, Args>
where
    T: BorshDeserialize,
{
    future.spawn()
}
