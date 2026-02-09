//! Runtime-agnostic waiting strategy for polling loops.

use async_trait::async_trait;
use std::time::Duration;
use tokio::time::sleep;

/// Strategy used by SDK polling loops to wait between attempts without depending on a specific
/// async runtime.
#[async_trait(?Send)]
pub trait WaitStrategy {
    /// Sleeps for `duration`.
    ///
    /// # Arguments
    ///
    /// * `duration` - How long to wait before the next attempt
    ///
    /// # Returns
    ///
    /// Returns a future that completes after `duration` has elapsed.
    ///
    /// # Errors
    ///
    /// This method does not return errors. Errors should be surfaced by the polling function that
    /// invokes the wait strategy.
    ///
    /// # Panics
    ///
    /// Implementations should not panic.
    async fn sleep(&self, duration: Duration);
}

/// A wait strategy that sleeps using the Tokio runtime.
#[derive(Debug, Clone, Copy, Default)]
pub struct TokioSleepStrategy;

#[async_trait(?Send)]
impl WaitStrategy for TokioSleepStrategy {
    async fn sleep(&self, duration: Duration) {
        sleep(duration).await
    }
}

/// A wait strategy that never actually sleeps.
///
/// This is useful in unit tests where activation info is immediately available.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoWaitStrategy;

#[async_trait(?Send)]
impl WaitStrategy for NoWaitStrategy {
    async fn sleep(&self, _duration: Duration) {}
}
