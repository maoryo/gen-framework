//! Shared utilities for validator management.

use gen_rpc_client::{BlockIndex, ClientConfig, GenRpcApiClient as _, new_json_rpc_client};
use rpc_types::GetBlockRequest;
use std::time::{Duration, Instant};
use tokio::time::timeout;
use tonic::transport::Endpoint;
use tonic_health::pb::{
    HealthCheckRequest, health_check_response::ServingStatus, health_client::HealthClient,
};

async fn check_grpc_health(endpoint: &Endpoint, service_name: &str) -> Option<()> {
    let channel = endpoint.connect().await.ok()?;
    let mut client = HealthClient::new(channel);
    let response = client
        .check(HealthCheckRequest {
            service: service_name.to_owned(),
        })
        .await
        .ok()?;
    (response.into_inner().status == ServingStatus::Serving as i32).then_some(())
}

const VALIDATOR_GRPC_HEALTH_SERVICE_NAME: &str = "gen.rpc.v1.GenRpc";

/// Performs a single JSON-RPC readiness probe against the validator.
pub(crate) async fn probe_rpc_ready_once(rpc_url: &str, attempt_timeout: Duration) -> bool {
    if let Ok(client) = new_json_rpc_client(
        ClientConfig::builder()
            .server_url(rpc_url.to_owned())
            .build(),
    ) {
        return matches!(
            timeout(
                attempt_timeout,
                client.get_block(GetBlockRequest::new(BlockIndex::from(0u64))),
            )
            .await,
            Ok(Ok(_))
        );
    }

    false
}

/// Performs a single gRPC readiness probe against the validator health service.
pub(crate) async fn probe_grpc_ready_once(grpc_url: &str, attempt_timeout: Duration) -> bool {
    if let Ok(endpoint) = Endpoint::from_shared(grpc_url.to_owned()) {
        return matches!(
            timeout(
                attempt_timeout,
                check_grpc_health(&endpoint, VALIDATOR_GRPC_HEALTH_SERVICE_NAME),
            )
            .await,
            Ok(Some(()))
        );
    }

    false
}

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
pub async fn wait_for_rpc_ready(rpc_url: &str, timeout_duration: Duration) -> Option<Instant> {
    let start = Instant::now();
    let poll_interval = Duration::from_millis(500);

    eprintln!("Waiting for validator RPC to become ready: {rpc_url}");

    loop {
        let remaining = timeout_duration.saturating_sub(start.elapsed());
        if remaining.is_zero() {
            return None;
        }

        let attempt_timeout = remaining.min(Duration::from_secs(5));
        if probe_rpc_ready_once(rpc_url, attempt_timeout).await {
            return Some(Instant::now());
        }

        tokio::time::sleep(remaining.min(poll_interval)).await;
    }
}

/// Waits for the gRPC endpoint to become reachable and report serving status.
///
/// Uses the standard gRPC health service to verify readiness of the validator
/// RPC service (`gen.rpc.v1.GenRpc`).
///
/// # Arguments
///
/// * `grpc_url` - The URL of the gRPC endpoint to poll
/// * `timeout_duration` - Maximum time to wait for the endpoint to become ready
///
/// # Returns
///
/// * `Some(Instant)` - The instant when the endpoint became ready
/// * `None` - If the timeout was reached before the endpoint became ready
pub async fn wait_for_grpc_ready(grpc_url: &str, timeout_duration: Duration) -> Option<Instant> {
    let start = Instant::now();
    let poll_interval = Duration::from_millis(500);

    eprintln!("Waiting for validator gRPC to become ready: {grpc_url}");

    loop {
        let remaining = timeout_duration.saturating_sub(start.elapsed());
        if remaining.is_zero() {
            return None;
        }

        let attempt_timeout = remaining.min(Duration::from_secs(5));
        if probe_grpc_ready_once(grpc_url, attempt_timeout).await {
            return Some(Instant::now());
        }

        tokio::time::sleep(remaining.min(poll_interval)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use gen_rpc_client::GetBlockResponse;
    use jsonrpsee::RpcModule;
    use jsonrpsee::server::{Server, ServerHandle};
    use jsonrpsee::types::ErrorObjectOwned;
    use jsonrpsee::types::error::METHOD_NOT_FOUND_CODE;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use tokio::net::TcpListener;
    use tokio::task::JoinHandle;
    use tokio_stream::wrappers::TcpListenerStream;
    struct TestHealthServer {
        url: String,
        join_handle: JoinHandle<()>,
    }

    impl Drop for TestHealthServer {
        fn drop(&mut self) {
            self.join_handle.abort();
        }
    }

    struct TestRpcServer {
        url: String,
        handle: ServerHandle,
    }

    impl Drop for TestRpcServer {
        fn drop(&mut self) {
            let _ = self.handle.stop();
        }
    }

    async fn closed_endpoint_url() -> String {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind ephemeral local tcp listener");
        let address = listener
            .local_addr()
            .expect("get ephemeral listener local address");
        drop(listener);
        format!("http://{address}")
    }

    async fn start_test_health_server(
        serving_status: tonic_health::ServingStatus,
    ) -> TestHealthServer {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind test health listener");
        let local_address = listener
            .local_addr()
            .expect("get test health listener local address");
        let (mut health_reporter, health_service) = tonic_health::server::health_reporter();
        health_reporter
            .set_service_status(VALIDATOR_GRPC_HEALTH_SERVICE_NAME, serving_status)
            .await;
        let join_handle = tokio::spawn(async move {
            let _server_result = tonic::transport::Server::builder()
                .add_service(health_service)
                .serve_with_incoming(TcpListenerStream::new(listener))
                .await;
        });

        TestHealthServer {
            url: format!("http://{local_address}"),
            join_handle,
        }
    }

    async fn start_test_rpc_server(ready: Arc<AtomicBool>) -> TestRpcServer {
        let server = Server::builder()
            .build("127.0.0.1:0")
            .await
            .expect("build test rpc server");
        let local_address = server
            .local_addr()
            .expect("get test rpc server local address");
        let rpc_url = format!("http://{local_address}");
        let ready_for_get_block = ready;
        let mut module = RpcModule::new(());
        module
            .register_method("gen_getBlock", move |_params, _ctx, _| {
                if ready_for_get_block.load(Ordering::Relaxed) {
                    Ok(GetBlockResponse::new(BlockIndex::from(0u64), Vec::new()))
                } else {
                    Err(ErrorObjectOwned::owned(
                        METHOD_NOT_FOUND_CODE,
                        "gen_getBlock not ready yet",
                        None::<()>,
                    ))
                }
            })
            .expect("register gen_getBlock handler");
        let handle = server.start(module);
        TestRpcServer {
            url: rpc_url,
            handle,
        }
    }

    #[tokio::test]
    async fn wait_for_rpc_ready_returns_some_when_get_block_succeeds() {
        let ready = Arc::new(AtomicBool::new(true));
        let server = start_test_rpc_server(ready).await;
        let ready_at = wait_for_rpc_ready(&server.url, Duration::from_secs(2)).await;
        assert!(
            ready_at.is_some(),
            "expected JSON-RPC getBlock probe to succeed before timeout"
        );
    }

    #[tokio::test]
    async fn wait_for_rpc_ready_returns_some_after_endpoint_becomes_ready() {
        let ready = Arc::new(AtomicBool::new(false));
        let server = start_test_rpc_server(Arc::clone(&ready)).await;
        let rpc_url = server.url.clone();
        let waiter =
            tokio::spawn(async move { wait_for_rpc_ready(&rpc_url, Duration::from_secs(2)).await });

        tokio::time::sleep(Duration::from_millis(150)).await;
        ready.store(true, Ordering::Relaxed);

        let ready_at = waiter
            .await
            .expect("wait_for_rpc_ready task should complete");
        assert!(
            ready_at.is_some(),
            "expected polling to succeed once gen_getBlock starts responding"
        );
    }

    #[tokio::test]
    async fn wait_for_rpc_ready_returns_none_on_timeout_when_get_block_never_succeeds() {
        let ready = Arc::new(AtomicBool::new(false));
        let server = start_test_rpc_server(ready).await;
        let ready_at = wait_for_rpc_ready(&server.url, Duration::from_millis(150)).await;
        assert!(
            ready_at.is_none(),
            "expected endpoint that never serves gen_getBlock to time out"
        );
    }

    #[tokio::test]
    async fn wait_for_rpc_ready_returns_none_on_transport_failure() {
        let rpc_url = closed_endpoint_url().await;
        let ready_at = wait_for_rpc_ready(&rpc_url, Duration::from_millis(150)).await;
        assert!(
            ready_at.is_none(),
            "expected closed transport endpoint to fail readiness"
        );
    }

    async fn closed_grpc_url() -> String {
        closed_endpoint_url().await
    }

    #[tokio::test]
    async fn wait_for_grpc_ready_returns_some_when_serving() {
        let server = start_test_health_server(tonic_health::ServingStatus::Serving).await;
        let ready_at = wait_for_grpc_ready(&server.url, Duration::from_secs(2)).await;
        assert!(
            ready_at.is_some(),
            "expected SERVING health endpoint to be ready"
        );
    }

    #[tokio::test]
    async fn wait_for_grpc_ready_returns_none_on_timeout_with_non_serving_health() {
        let server = start_test_health_server(tonic_health::ServingStatus::NotServing).await;
        let ready_at = wait_for_grpc_ready(&server.url, Duration::from_millis(150)).await;
        assert!(
            ready_at.is_none(),
            "expected non-serving health endpoint to time out"
        );
    }

    #[tokio::test]
    async fn wait_for_grpc_ready_returns_none_on_transport_failure() {
        let grpc_url = closed_grpc_url().await;
        let ready_at = wait_for_grpc_ready(&grpc_url, Duration::from_millis(150)).await;
        assert!(
            ready_at.is_none(),
            "expected closed transport endpoint to fail readiness"
        );
    }
}
