//! SDK-internal helpers for polling activation info.
//!
//! `Transport::get_activation_info` is intentionally one-shot and non-blocking.
//! This module provides the polling used by receipt waiting APIs.

use std::time::Duration;

use gen_rpc_client::types::{ActivationId, ActivationInfo};

use crate::wait_strategy::WaitStrategy;
use crate::{
    errors::{ActivationPollingError, Result, SdkError},
    transport::Transport,
};

pub const ACTIVATION_STATUS_PENDING: &str = "pending";
pub const ACTIVATION_STATUS_RUNNING: &str = "running";
const DEFAULT_POLL_INTERVAL: Duration = Duration::from_millis(500);
const DEFAULT_MAX_ATTEMPTS: usize = 10;

pub fn is_terminal_status(status: &str) -> bool {
    // TODO: change this when https://linear.app/genlabs/issue/CORE-376/refactor-activationinfo-to-use-status-based-enum-with-type-safe-field is merged
    status != ACTIVATION_STATUS_PENDING && status != ACTIVATION_STATUS_RUNNING
}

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

/// Polls [`Transport::get_activation_info`] until the activation becomes terminal.
///
/// Terminal means the activation status is neither `"pending"` nor `"running"`.
///
/// # Errors
///
/// Returns [`SdkError::ActivationPolling`] if the activation does not become terminal within
/// `config.max_attempts()` attempts, or if the underlying transport returns an error.
pub(crate) async fn poll_activation_info_until_terminal_with_config<T: Transport>(
    transport: &T,
    activation_id: ActivationId,
    config: ActivationInfoPollConfig,
    wait_strategy: &dyn WaitStrategy,
) -> Result<ActivationInfo> {
    if config.max_attempts == 0 {
        return Err(SdkError::ActivationPolling(
            ActivationPollingError::MaxAttemptsZero,
        ));
    }

    let mut saw_any_info: bool = false;

    for attempt in 0..config.max_attempts {
        if let Some(info) = transport.get_activation_info(activation_id).await? {
            saw_any_info = true;
            if is_terminal_status(&info.status) {
                return Ok(info);
            }
        }

        if attempt.saturating_add(1) < config.max_attempts {
            wait_strategy.sleep(config.poll_interval).await;
        }
    }

    if !saw_any_info {
        return Err(SdkError::ActivationPolling(
            ActivationPollingError::ActivationInfoNotAvailable {
                activation_id: activation_id.to_string(),
                max_attempts: config.max_attempts,
            },
        ));
    }

    Err(SdkError::ActivationPolling(
        ActivationPollingError::ActivationNotTerminal {
            activation_id: activation_id.to_string(),
            max_attempts: config.max_attempts,
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gen_rpc_client::types::ACTIVATION_TYPE_GVM;
    use gen_rpc_client::types::{BlockIndex, ConsumedGas, Event};
    use vm_primitives::{EntityId as VmEntityId, H256};

    use crate::{MockTransport, NoWaitStrategy};

    fn info_with(status: &str, events: Vec<Event>) -> ActivationInfo {
        let zero = vm_primitives::EntityId::from_bytes([0; 32]);
        ActivationInfo {
            from: zero,
            to: zero,
            gas_used: ConsumedGas::default(),
            parent_activation: None,
            continuations: Vec::new(),
            start_block: BlockIndex::from(0u64),
            end_block: BlockIndex::from(0u64),
            status: status.to_string(),
            activation: serde_json::json!({}),
            activation_type: ACTIVATION_TYPE_GVM.to_string(),
            events,
        }
    }

    #[tokio::test]
    async fn wait_activation_info_returns_terminal_info_even_if_result_event_is_missing() {
        let transport = MockTransport::new();

        // Terminal status but missing activation result event -> polling returns the activation info.
        transport.push_activation_info_response(Ok(Some(info_with("success", Vec::new()))));

        let id = ActivationId::new(H256::from_bytes([1; 32]), VmEntityId::from_bytes([2; 32]));
        let got = poll_activation_info_until_terminal_with_config(
            &transport,
            id,
            ActivationInfoPollConfig::new(Duration::from_millis(0), 3),
            &NoWaitStrategy,
        )
        .await
        .expect("poll activation info");
        assert_eq!(got.status, "success");
        assert_eq!(got.events.len(), 0);
    }
}
