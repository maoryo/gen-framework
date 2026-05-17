//! Mock RPC service for testing GenClient and CLI commands.
//!
//! Provides a queue-based mock that implements `GenRpcApiServer` with:
//! - Per-method response queues
//! - Request recording for verification
//! - Convenience methods for common test setups

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use gen_rpc_client::{
    ClientConfig, GenRpcApiServer, HttpClient, activation_not_found_error_object,
    types::{
        ActivationId, ActivationInfo, Amount, Base64Bytes, GetActivationResponse, GetBlockResponse,
        GetTraceResponse, SimulateActivationResponse, TraceId, TraceInfo, ViewResult,
    },
};
use jsonrpsee::{
    core::RpcResult,
    server::{Server, ServerHandle},
    types::ErrorObjectOwned,
};
use rpc_types::{
    GetAbiByContractCodeIdRequest, GetAbiByContractCodeIdResponse, GetAbiByContractIdRequest,
    GetAbiByContractIdResponse, GetAccountRequest, GetAccountResponse, GetActivationRequest,
    GetBalanceRequest, GetBalancesRequest, GetBalancesResponse, GetBlockRequest,
    GetComponentRequest, GetComponentResponse, GetContractRequest, GetContractResponse,
    GetCurrentBlockIndexRequest, GetCurrentBlockIndexResponse, GetStorageAtRequest,
    GetTraceRequest, GetVersionRequest, GetVersionResponse, RPC_PROTOCOL_VERSION,
    SimulateActivationRequest, SubmitActivationRequest, ViewRequest,
};
use tokio::sync::Mutex;
use vm_primitives::EntityId;

use super::fixtures::{create_activation_id, test_view_result};
use crate::activation_info_polling::ActivationInfoPollConfig;
use crate::gen_client::GenClient;
#[cfg(feature = "http")]
use crate::gen_signer::GenSigner;
use crate::wait_strategy::NoWaitStrategy;

/// Default address for the mock server (uses port 0 for OS-assigned port).
pub const MOCK_SERVER_ADDRESS: &str = "127.0.0.1:0";

/// Error code returned when no response is queued for a method.
pub const MOCK_SERVER_UNQUEUED_ERROR_CODE: i32 = -32_099;

/// Zero poll interval for tests that don't need delays.
pub const ZERO_POLL_INTERVAL: Duration = Duration::from_millis(0);

type ResponseQueue<T> = Arc<Mutex<VecDeque<RpcResult<T>>>>;
type RequestLog<T> = Arc<Mutex<Vec<T>>>;

fn method_not_queued() -> ErrorObjectOwned {
    ErrorObjectOwned::owned(
        MOCK_SERVER_UNQUEUED_ERROR_CODE,
        "mock: no queued response for this method",
        None::<()>,
    )
}

/// A single RPC method's mock state: queued responses and recorded requests.
///
/// Use `push_response` to queue responses (consumed FIFO), and `take_request`
/// or `take_all_requests` to verify what was sent.
#[derive(Clone)]
pub struct MockRpcMethod<TRequest, TResponse> {
    requests: RequestLog<TRequest>,
    responses: ResponseQueue<TResponse>,
}

impl<TRequest, TResponse> Default for MockRpcMethod<TRequest, TResponse> {
    fn default() -> Self {
        Self {
            requests: Arc::new(Mutex::new(Vec::new())),
            responses: Arc::new(Mutex::new(VecDeque::new())),
        }
    }
}

impl<TRequest, TResponse> MockRpcMethod<TRequest, TResponse> {
    /// Queues a response to be returned on the next call to this method.
    ///
    /// Responses are consumed in FIFO order. If no response is queued when
    /// the method is called, an error is returned.
    pub async fn push_response(&self, response: RpcResult<TResponse>) {
        self.responses.lock().await.push_back(response);
    }

    /// Takes all recorded requests, clearing the log.
    ///
    /// Use this for methods called multiple times (e.g., polling).
    pub async fn take_all_requests(&self) -> Vec<TRequest> {
        let mut requests = self.requests.lock().await;
        requests.drain(..).collect()
    }

    /// Takes the single recorded request.
    ///
    /// # Panics
    ///
    /// Panics if there is not exactly one request recorded.
    pub async fn take_request(&self) -> TRequest {
        let mut requests = self.requests.lock().await;
        assert_eq!(requests.len(), 1, "expected exactly one request");
        requests.pop().expect("request should be present")
    }

    /// Returns the number of recorded requests without consuming them.
    pub async fn request_count(&self) -> usize {
        self.requests.lock().await.len()
    }

    async fn record_request(&self, request: TRequest) {
        self.requests.lock().await.push(request);
    }

    async fn take_queued_response(&self) -> Option<RpcResult<TResponse>> {
        self.responses.lock().await.pop_front()
    }

    async fn record_and_respond(&self, request: TRequest) -> RpcResult<TResponse> {
        self.record_request(request).await;
        self.take_queued_response()
            .await
            .unwrap_or(Err(method_not_queued()))
    }
}

#[derive(Clone, Default)]
struct CliCompatState {
    entities_by_id: Arc<Mutex<HashMap<EntityId, GetAccountResponse>>>,
    traces_by_activation_id: Arc<Mutex<HashMap<ActivationId, TraceInfo>>>,
    activations_by_id: Arc<Mutex<HashMap<ActivationId, ActivationInfo>>>,
}

/// Mock RPC service implementing `GenRpcApiServer`.
///
/// Each RPC method has its own [`MockRpcMethod`] for independent control.
/// Use the queue-based API (`push_response`, `take_request`) for fine-grained
/// control, or the CLI-style convenience methods (`add_entity_rpc`,
/// `add_activation_rpc`) for
/// simpler state-based testing.
#[derive(Clone)]
pub struct MockRpcService {
    /// Mock for `submit_activation` RPC.
    pub submit_activation: MockRpcMethod<SubmitActivationRequest, ActivationId>,
    /// Mock for `view` RPC.
    pub view: MockRpcMethod<ViewRequest, ViewResult>,
    /// Mock for `simulate_activation` RPC.
    pub simulate_activation: MockRpcMethod<SimulateActivationRequest, SimulateActivationResponse>,
    /// Mock for `get_activation` RPC.
    pub get_activation: MockRpcMethod<GetActivationRequest, GetActivationResponse>,
    /// Mock for `get_account` RPC.
    pub get_account: MockRpcMethod<GetAccountRequest, GetAccountResponse>,
    /// Mock for `get_balance` RPC.
    pub get_balance: MockRpcMethod<GetBalanceRequest, Amount>,
    /// Mock for `get_balances` RPC.
    pub get_balances: MockRpcMethod<GetBalancesRequest, GetBalancesResponse>,
    /// Mock for `get_current_block_index` RPC.
    pub get_current_block_index:
        MockRpcMethod<GetCurrentBlockIndexRequest, GetCurrentBlockIndexResponse>,
    /// Mock for `get_version` RPC.
    pub get_version: MockRpcMethod<GetVersionRequest, GetVersionResponse>,
    /// Mock for `get_block` RPC.
    pub get_block: MockRpcMethod<GetBlockRequest, GetBlockResponse>,
    /// Mock for `get_component` RPC.
    pub get_component: MockRpcMethod<GetComponentRequest, GetComponentResponse>,
    /// Mock for `get_storage_at` RPC.
    pub get_storage_at: MockRpcMethod<GetStorageAtRequest, Option<Base64Bytes>>,
    /// Mock for `get_contract` RPC.
    pub get_contract: MockRpcMethod<GetContractRequest, GetContractResponse>,
    /// Mock for `get_abi_by_contract_id` RPC.
    pub get_abi_by_contract_id:
        MockRpcMethod<GetAbiByContractIdRequest, GetAbiByContractIdResponse>,
    /// Mock for `get_abi_by_contract_code_id` RPC.
    pub get_abi_by_contract_code_id:
        MockRpcMethod<GetAbiByContractCodeIdRequest, GetAbiByContractCodeIdResponse>,
    /// Mock for `get_trace` RPC.
    pub get_trace: MockRpcMethod<GetTraceRequest, GetTraceResponse>,
    cli_compat_state: CliCompatState,
    cli_compat_enabled: bool,
}

impl MockRpcService {
    /// Creates a new mock service with empty queues.
    pub fn new() -> Self {
        Self {
            submit_activation: MockRpcMethod::default(),
            view: MockRpcMethod::default(),
            simulate_activation: MockRpcMethod::default(),
            get_activation: MockRpcMethod::default(),
            get_account: MockRpcMethod::default(),
            get_balance: MockRpcMethod::default(),
            get_balances: MockRpcMethod::default(),
            get_current_block_index: MockRpcMethod::default(),
            get_version: MockRpcMethod::default(),
            get_block: MockRpcMethod::default(),
            get_component: MockRpcMethod::default(),
            get_storage_at: MockRpcMethod::default(),
            get_contract: MockRpcMethod::default(),
            get_abi_by_contract_id: MockRpcMethod::default(),
            get_abi_by_contract_code_id: MockRpcMethod::default(),
            get_trace: MockRpcMethod::default(),
            cli_compat_state: CliCompatState::default(),
            cli_compat_enabled: false,
        }
    }

    /// Creates a new mock service with CLI-compatible fallback behavior.
    ///
    /// When enabled, methods can fall back to stateful responses keyed by request
    /// identifiers, matching the CLI mock behavior.
    pub fn with_cli_compat() -> Self {
        let mut service = Self::new();
        service.cli_compat_enabled = true;
        service
    }

    // -------------------------------------------------------------------------
    // Convenience methods for CLI-style state-based testing
    // -------------------------------------------------------------------------

    /// Stores a trace response keyed by trace ID for CLI-compatible lookups.
    pub async fn add_trace_rpc(&self, id: &TraceId, trace: TraceInfo) {
        self.cli_compat_state
            .traces_by_activation_id
            .lock()
            .await
            .insert(*id.activation_id(), trace);
    }

    /// Stores an account response keyed by entity ID for CLI-compatible lookups.
    pub async fn add_entity_rpc(&self, id: &EntityId, entity: GetAccountResponse) {
        self.cli_compat_state
            .entities_by_id
            .lock()
            .await
            .insert(*id, entity);
    }

    /// Stores an activation response keyed by activation ID for CLI-compatible lookups.
    pub async fn add_activation_rpc(&self, id: &ActivationId, activation: ActivationInfo) {
        self.cli_compat_state
            .activations_by_id
            .lock()
            .await
            .insert(*id, activation);
    }
}

impl Default for MockRpcService {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl GenRpcApiServer for MockRpcService {
    async fn submit_activation(&self, request: SubmitActivationRequest) -> RpcResult<ActivationId> {
        self.submit_activation.record_request(request).await;
        if let Some(response) = self.submit_activation.take_queued_response().await {
            return response;
        }
        if self.cli_compat_enabled {
            return Ok(create_activation_id());
        }
        Err(method_not_queued())
    }

    async fn view(&self, request: ViewRequest) -> RpcResult<ViewResult> {
        self.view.record_request(request).await;
        if let Some(response) = self.view.take_queued_response().await {
            return response;
        }
        if self.cli_compat_enabled {
            return Ok(test_view_result());
        }
        Err(method_not_queued())
    }

    async fn get_component(&self, request: GetComponentRequest) -> RpcResult<GetComponentResponse> {
        self.get_component.record_request(request).await;
        if let Some(response) = self.get_component.take_queued_response().await {
            return response;
        }
        Err(method_not_queued())
    }

    async fn get_balance(&self, request: GetBalanceRequest) -> RpcResult<Amount> {
        self.get_balance.record_and_respond(request).await
    }

    async fn get_balances(&self, request: GetBalancesRequest) -> RpcResult<GetBalancesResponse> {
        self.get_balances.record_and_respond(request).await
    }

    async fn get_storage_at(&self, request: GetStorageAtRequest) -> RpcResult<Option<Base64Bytes>> {
        self.get_storage_at.record_request(request).await;
        if let Some(response) = self.get_storage_at.take_queued_response().await {
            return response;
        }
        if self.cli_compat_enabled {
            return Ok(None);
        }
        Err(method_not_queued())
    }

    async fn get_block(&self, request: GetBlockRequest) -> RpcResult<GetBlockResponse> {
        self.get_block.record_and_respond(request).await
    }

    async fn get_current_block_index(
        &self,
        request: GetCurrentBlockIndexRequest,
    ) -> RpcResult<GetCurrentBlockIndexResponse> {
        self.get_current_block_index
            .record_and_respond(request)
            .await
    }

    async fn get_version(&self, request: GetVersionRequest) -> RpcResult<GetVersionResponse> {
        self.get_version.record_request(request).await;
        if let Some(response) = self.get_version.take_queued_response().await {
            return response;
        }
        Ok(GetVersionResponse::new(
            "dev".to_owned(),
            RPC_PROTOCOL_VERSION.to_owned(),
        ))
    }

    async fn get_contract(&self, request: GetContractRequest) -> RpcResult<GetContractResponse> {
        self.get_contract.record_and_respond(request).await
    }

    async fn get_abi_by_contract_id(
        &self,
        request: GetAbiByContractIdRequest,
    ) -> RpcResult<GetAbiByContractIdResponse> {
        self.get_abi_by_contract_id
            .record_and_respond(request)
            .await
    }

    async fn get_abi_by_contract_code_id(
        &self,
        request: GetAbiByContractCodeIdRequest,
    ) -> RpcResult<GetAbiByContractCodeIdResponse> {
        self.get_abi_by_contract_code_id
            .record_and_respond(request)
            .await
    }

    async fn get_trace(&self, request: GetTraceRequest) -> RpcResult<GetTraceResponse> {
        let activation_id = *request.trace_id().activation_id();
        self.get_trace.record_request(request).await;
        if let Some(response) = self.get_trace.take_queued_response().await {
            return response;
        }
        if self.cli_compat_enabled {
            let stored = self
                .cli_compat_state
                .traces_by_activation_id
                .lock()
                .await
                .get(&activation_id)
                .cloned();
            return stored.map(GetTraceResponse::from).ok_or_else(|| {
                ErrorObjectOwned::owned(
                    -32000,
                    format!("Trace not found: {activation_id}"),
                    None::<()>,
                )
            });
        }
        Err(method_not_queued())
    }

    async fn get_account(&self, request: GetAccountRequest) -> RpcResult<GetAccountResponse> {
        let entity_id = request.account().entity_id();
        self.get_account.record_request(request).await;
        if let Some(response) = self.get_account.take_queued_response().await {
            return response;
        }
        if self.cli_compat_enabled {
            let stored = self
                .cli_compat_state
                .entities_by_id
                .lock()
                .await
                .get(&entity_id)
                .cloned();
            return stored.ok_or_else(|| {
                ErrorObjectOwned::owned(
                    -32000,
                    format!("Account not found: {entity_id}"),
                    None::<()>,
                )
            });
        }
        Err(method_not_queued())
    }

    async fn get_activation(
        &self,
        request: GetActivationRequest,
    ) -> RpcResult<GetActivationResponse> {
        let activation_id = request.activation_id();
        self.get_activation.record_request(request).await;
        if let Some(response) = self.get_activation.take_queued_response().await {
            return response;
        }
        if self.cli_compat_enabled {
            let stored_activation_response = self
                .cli_compat_state
                .activations_by_id
                .lock()
                .await
                .get(&activation_id)
                .cloned();
            let Some(stored_activation) = stored_activation_response else {
                return Err(activation_not_found_error_object(format!(
                    "Activation not found: {activation_id}"
                )));
            };
            return Ok(stored_activation.into());
        }
        Err(method_not_queued())
    }

    async fn simulate_activation(
        &self,
        request: SimulateActivationRequest,
    ) -> RpcResult<SimulateActivationResponse> {
        self.simulate_activation.record_and_respond(request).await
    }
}

/// A running mock server with its service and a connected client.
pub struct MockServer {
    /// The mock service for configuring responses and inspecting requests.
    pub service: MockRpcService,
    /// A GenClient connected to this mock server.
    pub client: GenClient,
    /// A raw JSON-RPC client connected to this mock server.
    pub json_rpc_client: HttpClient,
    /// The server URL (e.g., "http://127.0.0.1:12345").
    pub server_url: String,
    handle: ServerHandle,
}

impl Drop for MockServer {
    fn drop(&mut self) {
        let _ = self.handle.stop();
    }
}

/// Starts a mock RPC server with default poll configuration.
///
/// The server listens on a random available port. Returns a `MockServer`
/// containing the service (for configuration) and a connected `GenClient`.
pub async fn start_mock() -> MockServer {
    start_mock_with_poll_config(ActivationInfoPollConfig::new(ZERO_POLL_INTERVAL, 1)).await
}

/// Starts a CLI-compatible mock and returns the associated test runtime handle.
pub async fn create_test_client() -> MockServer {
    start_mock_with_service(
        MockRpcService::with_cli_compat(),
        ActivationInfoPollConfig::new(ZERO_POLL_INTERVAL, 1),
    )
    .await
}

/// Creates a deterministic test signer from a repeated-byte private key.
#[cfg(feature = "http")]
pub fn create_test_signer(seed: u8) -> GenSigner {
    GenSigner::from_private_key_bytes(&[seed; 32]).expect("failed to create test signer")
}

/// Small test-only runtime bundle used by CLI tests.
#[cfg(feature = "http")]
pub struct TestClientRuntime {
    gen_client: GenClient,
    signer: GenSigner,
}

#[cfg(feature = "http")]
impl TestClientRuntime {
    pub fn gen_client(&self) -> GenClient {
        self.gen_client.clone()
    }

    pub fn signer(&self) -> &GenSigner {
        &self.signer
    }
}

/// Creates a `GenClient` for tests.
#[cfg(feature = "http")]
pub fn create_test_gen_client(server_url: &str) -> GenClient {
    GenClient::new_json_rpc(server_url).expect("failed to create test gen client")
}

/// Creates a small CLI-style runtime bundle for tests.
#[cfg(feature = "http")]
pub fn create_test_runtime(server_url: &str, signer: GenSigner) -> TestClientRuntime {
    let gen_client = create_test_gen_client(server_url);
    TestClientRuntime { gen_client, signer }
}

/// Starts a mock RPC server with custom poll configuration.
///
/// Use this when testing polling behavior (e.g., `wait`, `submit_activation_and_wait`).
pub async fn start_mock_with_poll_config(poll_config: ActivationInfoPollConfig) -> MockServer {
    start_mock_with_service(MockRpcService::new(), poll_config).await
}

async fn start_mock_with_service(
    service: MockRpcService,
    poll_config: ActivationInfoPollConfig,
) -> MockServer {
    let server = Server::builder()
        .build(MOCK_SERVER_ADDRESS)
        .await
        .expect("start mock server");
    let addr = server.local_addr().expect("local addr");
    let handle = server.start(service.clone().into_rpc());
    let url = format!("http://{addr}");

    let json_rpc_client = gen_rpc_client::new_json_rpc_client(
        ClientConfig::builder().server_url(url.clone()).build(),
    )
    .expect("JSON-RPC client");
    let client = GenClient::builder()
        .client(json_rpc_client.clone())
        .wait_strategy(Arc::new(NoWaitStrategy))
        .poll_config(poll_config)
        .build();

    MockServer {
        service,
        client,
        json_rpc_client,
        server_url: url,
        handle,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn mock_returns_queued_response() {
        let mock = start_mock().await;
        let entity_id = EntityId::from_bytes([42; 32]);

        // Queue a response
        let expected = GetAccountResponse::new(
            vm_primitives::gvm::ComponentOwner::signer(vm_primitives::EntityIdSigner::from(
                entity_id,
            )),
            vec![],
        );
        mock.service
            .get_account
            .push_response(Ok(expected.clone()))
            .await;

        // Call the RPC
        let result = mock
            .client
            .get_account(entity_id.into())
            .await
            .expect("get_account");

        // Verify response - compare owner values
        assert_eq!(result.owner, expected.owner);

        // Verify request was recorded
        let request = mock.service.get_account.take_request().await;
        assert_eq!(request.account().entity_id(), entity_id);
    }

    #[tokio::test]
    async fn mock_returns_error_when_no_response_queued() {
        let mock = start_mock().await;
        let entity_id = EntityId::from_bytes([42; 32]);

        // Don't queue any response
        let result = mock.client.get_account(entity_id.into()).await;

        // Should fail with "no queued response" error
        assert!(result.is_err());
    }
}
