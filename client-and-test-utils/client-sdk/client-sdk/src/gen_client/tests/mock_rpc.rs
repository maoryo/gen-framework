use async_trait::async_trait;
use gen_rpc_client::ValidatorRpcApiServer;
use jsonrpsee::core::RpcResult;
use jsonrpsee::server::{Server, ServerHandle};
use jsonrpsee::types::ErrorObjectOwned;

use super::super::*;
use super::fixtures::{MOCK_SERVER_ADDRESS, MOCK_SERVER_UNQUEUED_ERROR_CODE, ZERO_POLL_INTERVAL};
use crate::wait_strategy::NoWaitStrategy;

type ResponseQueue<T> = Arc<tokio::sync::Mutex<VecDeque<RpcResult<T>>>>;
type RequestLog<T> = Arc<tokio::sync::Mutex<Vec<T>>>;

fn method_not_queued() -> ErrorObjectOwned {
    ErrorObjectOwned::owned(
        MOCK_SERVER_UNQUEUED_ERROR_CODE,
        "mock: no queued response for this method",
        None::<()>,
    )
}

#[derive(Clone)]
pub(super) struct MockRpcMethod<TRequest, TResponse> {
    requests: RequestLog<TRequest>,
    responses: ResponseQueue<TResponse>,
}

impl<TRequest, TResponse> Default for MockRpcMethod<TRequest, TResponse> {
    fn default() -> Self {
        Self {
            requests: Arc::new(tokio::sync::Mutex::new(Vec::new())),
            responses: Arc::new(tokio::sync::Mutex::new(VecDeque::new())),
        }
    }
}

impl<TRequest, TResponse> MockRpcMethod<TRequest, TResponse> {
    pub(super) async fn push_response(&self, response: RpcResult<TResponse>) {
        self.responses.lock().await.push_back(response);
    }

    pub(super) async fn take_all_requests(&self) -> Vec<TRequest> {
        let mut requests = self.requests.lock().await;
        requests.drain(..).collect()
    }

    pub(super) async fn take_request(&self) -> TRequest {
        let mut requests = self.requests.lock().await;
        assert_eq!(requests.len(), 1, "expected exactly one request");
        requests.pop().expect("request should be present")
    }

    async fn record_and_respond(&self, request: TRequest) -> RpcResult<TResponse> {
        self.requests.lock().await.push(request);
        self.responses
            .lock()
            .await
            .pop_front()
            .unwrap_or(Err(method_not_queued()))
    }
}

#[derive(Clone)]
pub(super) struct MockRpcService {
    pub(super) submit_activation: MockRpcMethod<SubmitActivationRequest, ActivationId>,
    pub(super) view: MockRpcMethod<ViewRequest, ViewResult>,
    pub(super) simulate_activation:
        MockRpcMethod<SimulateActivationRequest, SimulateActivationResponse>,
    pub(super) get_activation: MockRpcMethod<GetActivationRequest, Option<ActivationInfo>>,
    pub(super) get_entity: MockRpcMethod<GetEntityRequest, GetEntityResponse>,
    pub(super) get_current_block_index:
        MockRpcMethod<GetCurrentBlockIndexRequest, GetCurrentBlockIndexResponse>,
    pub(super) get_block: MockRpcMethod<GetBlockRequest, ClosedBlock>,
    pub(super) get_component: MockRpcMethod<GetComponentRequest, GetComponentResponse>,
    pub(super) get_storage_at: MockRpcMethod<GetStorageAtRequest, Option<Base64Bytes>>,
    pub(super) get_contract: MockRpcMethod<GetContractRequest, GetContractResponse>,
    pub(super) get_abi_by_contract_id:
        MockRpcMethod<GetAbiByContractIdRequest, GetAbiByContractIdResponse>,
    pub(super) get_abi_by_contract_code_id:
        MockRpcMethod<GetAbiByContractCodeIdRequest, GetAbiByContractCodeIdResponse>,
    pub(super) get_trace: MockRpcMethod<GetTraceRequest, TraceInfo>,
    pub(super) entity_faucet: MockRpcMethod<EntityFaucetRequest, ActivationId>,
    pub(super) fund_account: MockRpcMethod<FundAccountRequest, bool>,
    pub(super) reset_state: MockRpcMethod<(), bool>,
}

impl MockRpcService {
    fn new() -> Self {
        Self {
            submit_activation: MockRpcMethod::default(),
            view: MockRpcMethod::default(),
            simulate_activation: MockRpcMethod::default(),
            get_activation: MockRpcMethod::default(),
            get_entity: MockRpcMethod::default(),
            get_current_block_index: MockRpcMethod::default(),
            get_block: MockRpcMethod::default(),
            get_component: MockRpcMethod::default(),
            get_storage_at: MockRpcMethod::default(),
            get_contract: MockRpcMethod::default(),
            get_abi_by_contract_id: MockRpcMethod::default(),
            get_abi_by_contract_code_id: MockRpcMethod::default(),
            get_trace: MockRpcMethod::default(),
            entity_faucet: MockRpcMethod::default(),
            fund_account: MockRpcMethod::default(),
            reset_state: MockRpcMethod::default(),
        }
    }
}

#[async_trait]
impl ValidatorRpcApiServer for MockRpcService {
    async fn submit_activation(&self, request: SubmitActivationRequest) -> RpcResult<ActivationId> {
        self.submit_activation.record_and_respond(request).await
    }

    async fn view(&self, request: ViewRequest) -> RpcResult<ViewResult> {
        self.view.record_and_respond(request).await
    }

    async fn get_component(&self, request: GetComponentRequest) -> RpcResult<GetComponentResponse> {
        self.get_component.record_and_respond(request).await
    }

    async fn get_storage_at(&self, request: GetStorageAtRequest) -> RpcResult<Option<Base64Bytes>> {
        self.get_storage_at.record_and_respond(request).await
    }

    async fn get_block(&self, request: GetBlockRequest) -> RpcResult<ClosedBlock> {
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

    async fn get_trace(&self, request: GetTraceRequest) -> RpcResult<TraceInfo> {
        self.get_trace.record_and_respond(request).await
    }

    async fn get_entity(&self, request: GetEntityRequest) -> RpcResult<GetEntityResponse> {
        self.get_entity.record_and_respond(request).await
    }

    async fn get_activation(
        &self,
        request: GetActivationRequest,
    ) -> RpcResult<Option<ActivationInfo>> {
        self.get_activation.record_and_respond(request).await
    }

    async fn simulate_activation(
        &self,
        request: SimulateActivationRequest,
    ) -> RpcResult<SimulateActivationResponse> {
        self.simulate_activation.record_and_respond(request).await
    }

    async fn fund_account(&self, request: FundAccountRequest) -> RpcResult<bool> {
        self.fund_account.record_and_respond(request).await
    }

    async fn entity_faucet(&self, request: EntityFaucetRequest) -> RpcResult<ActivationId> {
        self.entity_faucet.record_and_respond(request).await
    }

    async fn reset_state(&self) -> RpcResult<bool> {
        self.reset_state.record_and_respond(()).await
    }
}

pub(super) struct MockServer {
    pub(super) service: MockRpcService,
    pub(super) client: GenClient,
    handle: ServerHandle,
}

impl Drop for MockServer {
    fn drop(&mut self) {
        let _ = self.handle.stop();
    }
}

pub(super) async fn start_mock() -> MockServer {
    start_mock_with_poll_config(ActivationInfoPollConfig::new(ZERO_POLL_INTERVAL, 1)).await
}

pub(super) async fn start_mock_with_poll_config(
    poll_config: ActivationInfoPollConfig,
) -> MockServer {
    let service = MockRpcService::new();
    let server = Server::builder()
        .build(MOCK_SERVER_ADDRESS)
        .await
        .expect("start mock server");
    let addr = server.local_addr().expect("local addr");
    let handle = server.start(service.clone().into_rpc());
    let url = format!("http://{addr}");

    let http = gen_rpc_client::new_http_client(&url, ClientConfig::builder().build())
        .expect("http client");
    let client = GenClient::builder()
        .client(http)
        .wait_strategy(Arc::new(NoWaitStrategy))
        .poll_config(poll_config)
        .build();

    MockServer {
        service,
        client,
        handle,
    }
}
