//! Activation polling and assertion utilities for integration tests.

use gen_rpc_client::{
    ActivationId, ActivationInfo, BlockIndex, BlockOrderEventKind, ClosedBlock,
    GenRpcApiClient as _, HttpClient,
};
use rpc_types::{GetActivationRequest, GetBlockRequest};
use std::time::{Duration, Instant};
use tokio_retry2::{Retry, RetryError, strategy::ExponentialFactorBackoff};

const GET_BLOCK_TIMEOUT: Duration = Duration::from_secs(5);
const POLL_SLEEP: Duration = Duration::from_millis(100);
const GET_BLOCK_SCAN_TIMEOUT: Duration = Duration::from_secs(40);
const GET_BLOCK_ATTEMPTS_PER_SCAN: usize = 3;
const GET_BLOCK_RETRY_GROWTH_FACTOR: f64 = 1.5;

/// Asserts that `getBlock` eventually observes an `ActivationStart` order event for each
/// activation ID in `activation_ids`.
///
/// # Arguments
///
/// * `rpc_client` - RPC client used to call `getBlock`
/// * `ready_at` - Timestamp captured when the validator harness became ready; used as the shared
///   poll start for all activation IDs, so the timeout budget is shared across the loop
/// * `activation_ids` - Activation IDs to locate in `getBlock` results
pub async fn assert_get_block_observes_activation_starts(
    rpc_client: &HttpClient,
    ready_at: Instant,
    activation_ids: &[ActivationId],
) {
    for activation_id in activation_ids {
        let activation_blocks = poll_activation_blocks(rpc_client, activation_id, ready_at)
            .await
            .unwrap_or_else(|err| {
                panic!(
                    "getActivation({activation_id}) did not return start/end blocks within {GET_BLOCK_SCAN_TIMEOUT:?}: {err}"
                )
            });
        let start_block = activation_blocks.start_block;
        let end_block = activation_blocks.end_block;

        let start_block_data = get_block_with_retry(rpc_client, start_block)
            .await
            .unwrap_or_else(|err| {
                panic!(
                    "getBlock({}) failed after start_block was observed: {}",
                    start_block.value(),
                    err
                )
            });

        let matched_start_events = start_block_data
            .order_events
            .iter()
            .filter(|event| {
                matches!(event.kind, BlockOrderEventKind::ActivationStart(_))
                    && event.activation_id == *activation_id
            })
            .count();

        if matched_start_events != 1 {
            panic!(
                "ActivationStart should appear exactly once in getBlock({}). activation_id={activation_id} matched_events={matched_start_events}",
                start_block.value(),
            );
        }

        let end_block_data = get_block_with_retry(rpc_client, end_block)
            .await
            .unwrap_or_else(|err| {
                panic!(
                    "getBlock({}) failed after end_block was observed: {}",
                    end_block.value(),
                    err
                )
            });

        let matched_end_events = end_block_data
            .order_events
            .iter()
            .filter(|event| {
                matches!(event.kind, BlockOrderEventKind::ActivationEnd(_))
                    && event.activation_id == *activation_id
            })
            .count();

        if matched_end_events != 1 {
            panic!(
                "ActivationEnd should appear exactly once in getBlock({}). activation_id={activation_id} matched_events={matched_end_events}",
                end_block.value(),
            );
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct ActivationBlockSpan {
    start_block: BlockIndex,
    end_block: BlockIndex,
}

async fn get_block_with_retry(
    rpc_client: &HttpClient,
    block_index: BlockIndex,
) -> Result<ClosedBlock, String> {
    let client_clone = rpc_client.clone();
    let poll_sleep_millis = match u64::try_from(POLL_SLEEP.as_millis()) {
        Ok(0) | Err(_) => 1,
        Ok(v) => v,
    };
    let retry_strategy =
        ExponentialFactorBackoff::from_millis(poll_sleep_millis, GET_BLOCK_RETRY_GROWTH_FACTOR)
            .max_delay(POLL_SLEEP)
            .take(GET_BLOCK_ATTEMPTS_PER_SCAN);

    Retry::spawn(retry_strategy, move || {
        let resolved_rpc_client = client_clone.clone();
        async move {
            match tokio::time::timeout(
                GET_BLOCK_TIMEOUT,
                resolved_rpc_client.get_block(GetBlockRequest::new(block_index)),
            )
            .await
            {
                Ok(Ok(response)) => Ok(response.into_closed_block()),
                Ok(Err(err)) => Err(RetryError::transient(err.to_string())),
                Err(_) => Err(RetryError::transient("timeout".to_owned())),
            }
        }
    })
    .await
}

/// Polls `getActivation` until the activation and all its continuations are committed.
pub async fn poll_activation_completed(
    rpc_client: &HttpClient,
    activation_id: ActivationId,
) -> Result<(), String> {
    let poll_start = Instant::now();
    poll_activation_blocks(rpc_client, &activation_id, poll_start).await?;
    poll_continuations_completed(rpc_client, activation_id, poll_start).await
}

/// Follows all continuations BFS-style and waits for each to be committed.
async fn poll_continuations_completed(
    rpc_client: &HttpClient,
    root_activation_id: ActivationId,
    poll_start: Instant,
) -> Result<(), String> {
    let mut pending = std::collections::VecDeque::from([root_activation_id]);
    let mut visited = std::collections::HashSet::new();

    while let Some(current) = pending.pop_front() {
        if !visited.insert(current) {
            continue;
        }
        let info = poll_activation_info(rpc_client, &current, poll_start).await?;
        for continuation in info.continuations {
            pending.push_back(continuation);
        }
    }
    Ok(())
}

fn is_terminal_status(status: &str) -> bool {
    client_sdk::is_terminal_status(status)
}

async fn poll_activation_info_once(
    rpc_client: &HttpClient,
    activation_id: ActivationId,
    poll_start: Instant,
) -> Result<ActivationInfo, RetryError<String>> {
    if poll_start.elapsed() >= GET_BLOCK_SCAN_TIMEOUT {
        return Err(RetryError::permanent(format!(
            "timeout waiting for activation {activation_id}"
        )));
    }

    let activation_response = tokio::time::timeout(
        GET_BLOCK_TIMEOUT,
        rpc_client.get_activation(GetActivationRequest::new(activation_id)),
    )
    .await;

    match activation_response {
        Ok(Ok(get_activation_response))
            if get_activation_response.activation().status == "success" =>
        {
            Ok(get_activation_response.into())
        }
        Ok(Ok(get_activation_response))
            if is_terminal_status(&get_activation_response.activation().status) =>
        {
            let info: ActivationInfo = get_activation_response.into();
            Err(RetryError::permanent(format!(
                "activation {activation_id} reached terminal status '{}' (not success)",
                info.status,
            )))
        }
        Ok(Ok(_response)) => Err(RetryError::transient(
            "activation still running".to_string(),
        )),
        Ok(Err(err)) => Err(RetryError::transient(err.to_string())),
        Err(_) => Err(RetryError::transient("timeout".to_string())),
    }
}

async fn poll_activation_info(
    rpc_client: &HttpClient,
    activation_id: &ActivationId,
    poll_start: Instant,
) -> Result<ActivationInfo, String> {
    let poll_sleep_millis = match u64::try_from(POLL_SLEEP.as_millis()) {
        Ok(0) | Err(_) => 1,
        Ok(v) => v,
    };
    let max_attempts = GET_BLOCK_SCAN_TIMEOUT
        .as_millis()
        .checked_div(u128::from(poll_sleep_millis))
        .and_then(|v| usize::try_from(v).ok())
        .unwrap_or(1)
        .max(1);
    let retry_strategy =
        ExponentialFactorBackoff::from_millis(poll_sleep_millis, GET_BLOCK_RETRY_GROWTH_FACTOR)
            .max_delay(POLL_SLEEP)
            .take(max_attempts);

    let id = *activation_id;
    Retry::spawn(retry_strategy, || {
        poll_activation_info_once(rpc_client, id, poll_start)
    })
    .await
}

async fn poll_activation_blocks(
    rpc_client: &HttpClient,
    activation_id: &ActivationId,
    poll_start: Instant,
) -> Result<ActivationBlockSpan, String> {
    let poll_sleep_millis = match u64::try_from(POLL_SLEEP.as_millis()) {
        Ok(0) | Err(_) => 1,
        Ok(v) => v,
    };
    let max_attempts = GET_BLOCK_SCAN_TIMEOUT
        .as_millis()
        .checked_div(u128::from(poll_sleep_millis))
        .and_then(|v| usize::try_from(v).ok())
        .unwrap_or(1)
        .max(1);
    let retry_strategy =
        ExponentialFactorBackoff::from_millis(poll_sleep_millis, GET_BLOCK_RETRY_GROWTH_FACTOR)
            .max_delay(POLL_SLEEP)
            .take(max_attempts);

    Retry::spawn(retry_strategy, async || {
        if poll_start.elapsed() >= GET_BLOCK_SCAN_TIMEOUT {
            return Err(RetryError::permanent(
                "timeout waiting for start_block".to_string(),
            ));
        }

        let activation_response = tokio::time::timeout(
            GET_BLOCK_TIMEOUT,
            rpc_client.get_activation(GetActivationRequest::new(*activation_id)),
        )
        .await;

        match activation_response {
            Ok(Ok(get_activation_response)) => {
                let info: ActivationInfo = get_activation_response.into();
                Ok(ActivationBlockSpan {
                    start_block: info.start_block,
                    end_block: info.end_block,
                })
            }
            Ok(Err(err)) => Err(RetryError::transient(err.to_string())),
            Err(_) => Err(RetryError::transient("timeout".to_string())),
        }
    })
    .await
}
