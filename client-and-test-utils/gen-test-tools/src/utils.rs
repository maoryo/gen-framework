//! Shared utilities for validator management.

use gen_rpc_client::{BlockIndex, ClientConfig, GenRpcApiClient as _, new_http_client};
use rpc_types::GetBlockRequest;
use std::time::{Duration, Instant};
use tokio::time::timeout;

/// Waits for the RPC endpoint to become reachable.
///
/// Polls the RPC endpoint until a successful response is received or the timeout is reached.
///
/// # Arguments
///
/// * `rpc_url` - The URL of the RPC endpoint to poll
/// * `timeout_duration` - Maximum time to wait for the endpoint to become ready
///
/// # Returns
///
/// * `Some(Instant)` - The instant when the endpoint became ready
/// * `None` - If the timeout was reached before the endpoint became ready
pub(crate) async fn wait_for_rpc_ready(
    rpc_url: &str,
    timeout_duration: Duration,
) -> Option<Instant> {
    let start = Instant::now();
    let poll_interval = Duration::from_millis(500);

    eprintln!("Waiting for validator RPC to become ready: {rpc_url}");

    loop {
        let remaining = timeout_duration.saturating_sub(start.elapsed());
        if remaining.is_zero() {
            return None;
        }

        // Try to create a client and call a simple RPC method
        if let Ok(client) = new_http_client(
            ClientConfig::builder()
                .server_url(rpc_url.to_owned())
                .build(),
        ) {
            // Try to get block 0 - if the validator is ready, this should work
            let attempt_timeout = remaining.min(Duration::from_secs(5));
            if let Ok(Ok(_)) = timeout(
                attempt_timeout,
                client.get_block(GetBlockRequest::new(BlockIndex::from(0u64))),
            )
            .await
            {
                return Some(Instant::now());
            }
        }

        tokio::time::sleep(remaining.min(poll_interval)).await;
    }
}
