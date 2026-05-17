//! Shared activation polling configuration.

use std::time::Duration;

const DEFAULT_POLL_INTERVAL: Duration = Duration::from_millis(500);
const DEFAULT_MAX_ATTEMPTS: usize = 10;

/// Polling configuration used by receipt waiters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActivationInfoPollConfig {
    poll_interval: Duration,
    max_attempts: usize,
}

impl ActivationInfoPollConfig {
    /// Creates a new polling configuration.
    ///
    /// # Arguments
    ///
    /// * `poll_interval` - Delay between attempts
    /// * `max_attempts` - Total number of fetch attempts before giving up (0 means "no attempts")
    pub fn new(poll_interval: Duration, max_attempts: usize) -> Self {
        Self {
            poll_interval,
            max_attempts,
        }
    }

    pub fn poll_interval(&self) -> Duration {
        self.poll_interval
    }

    pub fn max_attempts(&self) -> usize {
        self.max_attempts
    }
}

impl Default for ActivationInfoPollConfig {
    fn default() -> Self {
        Self {
            poll_interval: DEFAULT_POLL_INTERVAL,
            max_attempts: DEFAULT_MAX_ATTEMPTS,
        }
    }
}
