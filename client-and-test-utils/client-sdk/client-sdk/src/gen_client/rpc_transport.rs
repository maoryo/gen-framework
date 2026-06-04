//! Transport-level RPC dispatch shared by JSON-RPC and gRPC backends.
//!
//! # `inner` on transport adapters
//!
//! [`JsonRpcTransport`] and [`GrpcTransport`] wrap a concrete RPC client in a private `inner`
//! field. That name only means “the client this adapter forwards to”; it is **not** the internal
//! validator API.
//!
//! # Public vs internal validator APIs
//!
//! | Surface | JSON-RPC | gRPC (via [`GrpcClient`]) |
//! |---------|----------|---------------------------|
//! | **Public** | [`GenRpcApiClient`] on `inner` [`HttpClient`] | `GenRpc` stub in `GrpcClient::inner` |
//! | **Internal** | [`gen_rpc::InternalGenRpcApiClient`] on the **same** `HttpClient` | `InternalGenRpc` stub in `GrpcClient::internal` |
//!
//! [`GenClientRpcTransport`] covers public APIs plus the two internal calls required by
//! load-testing (`internal_submit_activation`, `gci_get_balance`), so upper layers avoid
//! transport-specific branching.

use crate::errors::{Result, SdkError, ServerError};
use async_trait::async_trait;
use gen_rpc_client::internal_api::InternalGenRpcApiClient;
use gen_rpc_client::types::{
    ActivationId, ActivationInfo, Amount, Base64Bytes, ClosedBlock, SimulateActivationResponse,
    TraceInfo, ViewResult,
};
use gen_rpc_client::{GenRpcApiClient, GrpcClient, HttpClient};
use rpc_types::{
    GetAbiByContractCodeIdRequest, GetAbiByContractCodeIdResponse, GetAbiByContractIdRequest,
    GetAbiByContractIdResponse, GetAccountRequest, GetAccountResponse, GetActivationRequest,
    GetBalanceRequest, GetBalancesRequest, GetBalancesResponse, GetBlockRequest,
    GetComponentRequest, GetComponentResponse, GetContractRequest, GetContractResponse,
    GetCurrentBlockIndexRequest, GetCurrentBlockIndexResponse, GetStorageAtRequest,
    GetTraceRequest, GetVersionRequest, GetVersionResponse, SimulateActivationRequest,
    SubmitActivationRequest, ViewRequest,
};
use tonic::Code;
use vm_primitives::EntityId;

/// Returns true when `error` is the JSON-RPC shape used for a missing activation lookup.
fn is_activation_missing_jsonrpc_error(error: &SdkError) -> bool {
    matches!(
        error,
        SdkError::Server(ServerError::JsonRpc {
            data: Some(data),
            ..
        }) if data.is_activation_not_found()
    )
}

/// Normalized async RPC surface shared by JSON-RPC and gRPC transports.
///
/// Each implementation applies transport-specific normalization (for example JSON-RPC
/// `GetBlockResponse` aggregation vs gRPC `ClosedBlock`, or missing-activation error shapes)
/// so [`GenClient`] can delegate through a transport type parameter without
/// per-transport `match`es in the SDK.
#[async_trait]
pub trait GenClientRpcTransport {
    /// Fetches release and RPC protocol versions from the node.
    ///
    /// # Arguments
    ///
    /// This method takes no arguments beyond the receiver.
    ///
    /// # Returns
    ///
    /// The node's reported version metadata.
    ///
    /// # Errors
    ///
    /// Returns [`SdkError`] when the RPC fails or the response cannot be decoded.
    async fn rpc_get_version(&self) -> Result<GetVersionResponse>;

    /// Executes a read-only view call.
    ///
    /// # Arguments
    ///
    /// * `request` - Serialized view request payload.
    ///
    /// # Returns
    ///
    /// The view execution result including raw return bytes.
    ///
    /// # Errors
    ///
    /// Returns [`SdkError`] when the RPC fails or the response cannot be decoded.
    async fn rpc_view(&self, request: ViewRequest) -> Result<ViewResult>;

    /// Simulates an activation without committing it on-chain.
    ///
    /// # Arguments
    ///
    /// * `request` - Wire activation payload and optional block anchor.
    ///
    /// # Returns
    ///
    /// Simulation output for the activation tree.
    ///
    /// # Errors
    ///
    /// Returns [`SdkError`] when the RPC fails or the response cannot be decoded.
    async fn rpc_simulate_activation(
        &self,
        request: SimulateActivationRequest,
    ) -> Result<SimulateActivationResponse>;

    /// Submits a signed activation.
    ///
    /// # Arguments
    ///
    /// * `request` - Wire-encoded signed activation.
    ///
    /// # Returns
    ///
    /// The assigned activation identifier.
    ///
    /// # Errors
    ///
    /// Returns [`SdkError`] when the RPC fails or the response cannot be decoded.
    async fn rpc_submit_activation(&self, request: SubmitActivationRequest)
    -> Result<ActivationId>;

    /// Looks up an activation by id, returning [`None`] when the node reports it as missing.
    ///
    /// # Arguments
    ///
    /// * `activation_id` - Activation identifier to resolve.
    ///
    /// # Returns
    ///
    /// `Some` when found, [`None`] when absent per that transport's not-found signals.
    ///
    /// # Errors
    ///
    /// Returns [`SdkError`] for RPC failures other than a resolved "not found".
    async fn rpc_get_activation(
        &self,
        activation_id: ActivationId,
    ) -> Result<Option<ActivationInfo>>;

    /// Loads an aggregated closed block for the given request.
    ///
    /// # Arguments
    ///
    /// * `request` - Block index wrapped in a [`GetBlockRequest`].
    ///
    /// # Returns
    ///
    /// The aggregated [`ClosedBlock`] for JSON-RPC and gRPC backends.
    ///
    /// # Errors
    ///
    /// Returns [`SdkError`] when the RPC fails or the response cannot be decoded.
    async fn rpc_get_block(&self, request: GetBlockRequest) -> Result<ClosedBlock>;

    /// Loads on-chain account metadata.
    ///
    /// # Arguments
    ///
    /// * `request` - Target GVM account.
    ///
    /// # Returns
    ///
    /// Account owner and installed components.
    ///
    /// # Errors
    ///
    /// Returns [`SdkError`] when the RPC fails or the response cannot be decoded.
    async fn rpc_get_account(&self, request: GetAccountRequest) -> Result<GetAccountResponse>;

    /// Resolves a single token balance.
    ///
    /// # Arguments
    ///
    /// * `request` - Account and optional contract override.
    ///
    /// # Returns
    ///
    /// The balance amount in the node's wire representation.
    ///
    /// # Errors
    ///
    /// Returns [`SdkError`] when the RPC fails or the response cannot be decoded.
    async fn rpc_get_balance(&self, request: GetBalanceRequest) -> Result<Amount>;

    /// Resolves all tracked fungible balances for an account.
    ///
    /// # Arguments
    ///
    /// * `request` - Target GVM account.
    ///
    /// # Returns
    ///
    /// Balances keyed by contract.
    ///
    /// # Errors
    ///
    /// Returns [`SdkError`] when the RPC fails or the response cannot be decoded.
    async fn rpc_get_balances(&self, request: GetBalancesRequest) -> Result<GetBalancesResponse>;

    /// Returns the latest finalized block index known to the node.
    ///
    /// # Arguments
    ///
    /// This method takes no arguments beyond the receiver.
    ///
    /// # Returns
    ///
    /// The current finalized block index response.
    ///
    /// # Errors
    ///
    /// Returns [`SdkError`] when the RPC fails or the response cannot be decoded.
    async fn rpc_get_current_block_index(&self) -> Result<GetCurrentBlockIndexResponse>;

    /// Loads component metadata including ABI.
    ///
    /// # Arguments
    ///
    /// * `request` - Target component identifier.
    ///
    /// # Returns
    ///
    /// Component metadata and ABI payload.
    ///
    /// # Errors
    ///
    /// Returns [`SdkError`] when the RPC fails or the response cannot be decoded.
    async fn rpc_get_component(&self, request: GetComponentRequest)
    -> Result<GetComponentResponse>;

    /// Reads a single storage slot for a component.
    ///
    /// # Arguments
    ///
    /// * `request` - Component id and storage key.
    ///
    /// # Returns
    ///
    /// Base64-encoded value bytes when present.
    ///
    /// # Errors
    ///
    /// Returns [`SdkError`] when the RPC fails or the response cannot be decoded.
    async fn rpc_get_storage_at(&self, request: GetStorageAtRequest)
    -> Result<Option<Base64Bytes>>;

    /// Loads contract metadata and ABIs.
    ///
    /// # Arguments
    ///
    /// * `request` - Target contract identifier.
    ///
    /// # Returns
    ///
    /// Contract metadata and component ABIs.
    ///
    /// # Errors
    ///
    /// Returns [`SdkError`] when the RPC fails or the response cannot be decoded.
    async fn rpc_get_contract(&self, request: GetContractRequest) -> Result<GetContractResponse>;

    /// Loads ABIs for a contract instance.
    ///
    /// # Arguments
    ///
    /// * `request` - Target contract identifier.
    ///
    /// # Returns
    ///
    /// ABI payloads for each component.
    ///
    /// # Errors
    ///
    /// Returns [`SdkError`] when the RPC fails or the response cannot be decoded.
    async fn rpc_get_abi_by_contract_id(
        &self,
        request: GetAbiByContractIdRequest,
    ) -> Result<GetAbiByContractIdResponse>;

    /// Loads ABIs for a contract code id.
    ///
    /// # Arguments
    ///
    /// * `request` - Target contract code identifier.
    ///
    /// # Returns
    ///
    /// ABI payloads for each component in the code bundle.
    ///
    /// # Errors
    ///
    /// Returns [`SdkError`] when the RPC fails or the response cannot be decoded.
    async fn rpc_get_abi_by_contract_code_id(
        &self,
        request: GetAbiByContractCodeIdRequest,
    ) -> Result<GetAbiByContractCodeIdResponse>;

    /// Loads trace metadata for a transaction id.
    ///
    /// # Arguments
    ///
    /// * `request` - Trace identifier.
    ///
    /// # Returns
    ///
    /// Parsed trace info for the activation tree.
    ///
    /// # Errors
    ///
    /// Returns [`SdkError`] when the RPC fails or the response cannot be decoded.
    async fn rpc_get_trace(&self, request: GetTraceRequest) -> Result<TraceInfo>;

    /// Submits a legacy payload through the internal RPC API.
    async fn rpc_internal_submit_activation(&self, payload: Base64Bytes) -> Result<ActivationId>;

    /// Returns native-token balance via the internal RPC API.
    async fn rpc_gci_get_balance(&self, entity_id: EntityId) -> Result<Amount>;
}

/// JSON-RPC transport adapter for [`GenClientRpcTransport`].
///
/// `inner` is the jsonrpsee [`HttpClient`]. That one connection implements both the public
/// `gen_*` namespace and the internal `gen_internal_*` namespace; this adapter only forwards
/// public [`GenRpcApiClient`] methods.
#[derive(Clone)]
pub struct JsonRpcTransport {
    inner: HttpClient,
}

impl JsonRpcTransport {
    pub fn new(inner: HttpClient) -> Self {
        Self { inner }
    }
}

/// gRPC transport adapter for [`GenClientRpcTransport`].
///
/// `inner` is a [`GrpcClient`] façade. Public RPCs use `GrpcClient::inner` (tonic `GenRpc`);
/// internal RPCs use `GrpcClient::internal` (tonic `InternalGenRpc`) and are outside this trait.
#[derive(Clone)]
pub struct GrpcTransport {
    inner: GrpcClient,
}

impl GrpcTransport {
    pub fn new(inner: GrpcClient) -> Self {
        Self { inner }
    }
}

trait HasRpcBackend {
    type Backend: RpcBackend + Send + Sync;

    fn backend(&self) -> &Self::Backend;
}

impl HasRpcBackend for JsonRpcTransport {
    type Backend = HttpClient;

    fn backend(&self) -> &Self::Backend {
        &self.inner
    }
}

impl HasRpcBackend for GrpcTransport {
    type Backend = GrpcClient;

    fn backend(&self) -> &Self::Backend {
        &self.inner
    }
}

impl<T> HasRpcBackend for Box<T>
where
    T: HasRpcBackend + ?Sized,
{
    type Backend = T::Backend;

    fn backend(&self) -> &Self::Backend {
        self.as_ref().backend()
    }
}

#[async_trait]
trait RpcBackend {
    async fn rpc_get_version(&self) -> Result<GetVersionResponse>;
    async fn rpc_view(&self, request: ViewRequest) -> Result<ViewResult>;
    async fn rpc_simulate_activation(
        &self,
        request: SimulateActivationRequest,
    ) -> Result<SimulateActivationResponse>;
    async fn rpc_submit_activation(&self, request: SubmitActivationRequest)
    -> Result<ActivationId>;
    async fn rpc_get_activation(
        &self,
        activation_id: ActivationId,
    ) -> Result<Option<ActivationInfo>>;
    async fn rpc_get_block(&self, request: GetBlockRequest) -> Result<ClosedBlock>;
    async fn rpc_get_account(&self, request: GetAccountRequest) -> Result<GetAccountResponse>;
    async fn rpc_get_balance(&self, request: GetBalanceRequest) -> Result<Amount>;
    async fn rpc_get_balances(&self, request: GetBalancesRequest) -> Result<GetBalancesResponse>;
    async fn rpc_get_current_block_index(&self) -> Result<GetCurrentBlockIndexResponse>;
    async fn rpc_get_component(&self, request: GetComponentRequest)
    -> Result<GetComponentResponse>;
    async fn rpc_get_storage_at(&self, request: GetStorageAtRequest)
    -> Result<Option<Base64Bytes>>;
    async fn rpc_get_contract(&self, request: GetContractRequest) -> Result<GetContractResponse>;
    async fn rpc_get_abi_by_contract_id(
        &self,
        request: GetAbiByContractIdRequest,
    ) -> Result<GetAbiByContractIdResponse>;
    async fn rpc_get_abi_by_contract_code_id(
        &self,
        request: GetAbiByContractCodeIdRequest,
    ) -> Result<GetAbiByContractCodeIdResponse>;
    async fn rpc_get_trace(&self, request: GetTraceRequest) -> Result<TraceInfo>;
    async fn rpc_internal_submit_activation(&self, payload: Base64Bytes) -> Result<ActivationId>;
    async fn rpc_gci_get_balance(&self, entity_id: EntityId) -> Result<Amount>;
}

#[async_trait]
impl RpcBackend for HttpClient {
    async fn rpc_get_version(&self) -> Result<GetVersionResponse> {
        GenRpcApiClient::get_version(self, GetVersionRequest::new())
            .await
            .map_err(SdkError::from)
    }

    async fn rpc_view(&self, request: ViewRequest) -> Result<ViewResult> {
        GenRpcApiClient::view(self, request)
            .await
            .map_err(SdkError::from)
    }

    async fn rpc_simulate_activation(
        &self,
        request: SimulateActivationRequest,
    ) -> Result<SimulateActivationResponse> {
        GenRpcApiClient::simulate_activation(self, request)
            .await
            .map_err(SdkError::from)
    }

    async fn rpc_submit_activation(
        &self,
        request: SubmitActivationRequest,
    ) -> Result<ActivationId> {
        GenRpcApiClient::submit_activation(self, request)
            .await
            .map_err(SdkError::from)
    }

    async fn rpc_get_activation(
        &self,
        activation_id: ActivationId,
    ) -> Result<Option<ActivationInfo>> {
        match GenRpcApiClient::get_activation(self, GetActivationRequest::new(activation_id)).await
        {
            Ok(response) => Ok(Some(response.into())),
            Err(error) => {
                let sdk_error = SdkError::from(error);
                if is_activation_missing_jsonrpc_error(&sdk_error) {
                    return Ok(None);
                }
                Err(sdk_error)
            }
        }
    }

    async fn rpc_get_block(&self, request: GetBlockRequest) -> Result<ClosedBlock> {
        GenRpcApiClient::get_block(self, request)
            .await
            .map(|response| response.into_closed_block())
            .map_err(SdkError::from)
    }

    async fn rpc_get_account(&self, request: GetAccountRequest) -> Result<GetAccountResponse> {
        GenRpcApiClient::get_account(self, request)
            .await
            .map_err(SdkError::from)
    }

    async fn rpc_get_balance(&self, request: GetBalanceRequest) -> Result<Amount> {
        GenRpcApiClient::get_balance(self, request)
            .await
            .map_err(SdkError::from)
    }

    async fn rpc_get_balances(&self, request: GetBalancesRequest) -> Result<GetBalancesResponse> {
        GenRpcApiClient::get_balances(self, request)
            .await
            .map_err(SdkError::from)
    }

    async fn rpc_get_current_block_index(&self) -> Result<GetCurrentBlockIndexResponse> {
        GenRpcApiClient::get_current_block_index(self, GetCurrentBlockIndexRequest::new())
            .await
            .map_err(SdkError::from)
    }

    async fn rpc_get_component(
        &self,
        request: GetComponentRequest,
    ) -> Result<GetComponentResponse> {
        GenRpcApiClient::get_component(self, request)
            .await
            .map_err(SdkError::from)
    }

    async fn rpc_get_storage_at(
        &self,
        request: GetStorageAtRequest,
    ) -> Result<Option<Base64Bytes>> {
        GenRpcApiClient::get_storage_at(self, request)
            .await
            .map_err(SdkError::from)
    }

    async fn rpc_get_contract(&self, request: GetContractRequest) -> Result<GetContractResponse> {
        GenRpcApiClient::get_contract(self, request)
            .await
            .map_err(SdkError::from)
    }

    async fn rpc_get_abi_by_contract_id(
        &self,
        request: GetAbiByContractIdRequest,
    ) -> Result<GetAbiByContractIdResponse> {
        GenRpcApiClient::get_abi_by_contract_id(self, request)
            .await
            .map_err(SdkError::from)
    }

    async fn rpc_get_abi_by_contract_code_id(
        &self,
        request: GetAbiByContractCodeIdRequest,
    ) -> Result<GetAbiByContractCodeIdResponse> {
        GenRpcApiClient::get_abi_by_contract_code_id(self, request)
            .await
            .map_err(SdkError::from)
    }

    async fn rpc_get_trace(&self, request: GetTraceRequest) -> Result<TraceInfo> {
        GenRpcApiClient::get_trace(self, request)
            .await
            .map(|response| response.into_trace_info())
            .map_err(SdkError::from)
    }

    async fn rpc_internal_submit_activation(&self, payload: Base64Bytes) -> Result<ActivationId> {
        InternalGenRpcApiClient::internal_submit_activation(self, payload)
            .await
            .map_err(SdkError::from)
    }

    async fn rpc_gci_get_balance(&self, entity_id: EntityId) -> Result<Amount> {
        InternalGenRpcApiClient::gci_get_balance(self, entity_id)
            .await
            .map_err(SdkError::from)
    }
}

#[async_trait]
impl RpcBackend for GrpcClient {
    async fn rpc_get_version(&self) -> Result<GetVersionResponse> {
        self.get_version(GetVersionRequest::new())
            .await
            .map_err(SdkError::from)
    }

    async fn rpc_view(&self, request: ViewRequest) -> Result<ViewResult> {
        self.view(request).await.map_err(SdkError::from)
    }

    async fn rpc_simulate_activation(
        &self,
        request: SimulateActivationRequest,
    ) -> Result<SimulateActivationResponse> {
        self.simulate_activation(request)
            .await
            .map_err(SdkError::from)
    }

    async fn rpc_submit_activation(
        &self,
        request: SubmitActivationRequest,
    ) -> Result<ActivationId> {
        self.submit_activation(request)
            .await
            .map_err(SdkError::from)
    }

    async fn rpc_get_activation(
        &self,
        activation_id: ActivationId,
    ) -> Result<Option<ActivationInfo>> {
        match self
            .get_activation(GetActivationRequest::new(activation_id))
            .await
        {
            Ok(response) => Ok(Some(response.into())),
            Err(error) => {
                if error.code() == Code::NotFound {
                    return Ok(None);
                }
                Err(SdkError::from(error))
            }
        }
    }

    async fn rpc_get_block(&self, request: GetBlockRequest) -> Result<ClosedBlock> {
        self.get_block(request).await.map_err(SdkError::from)
    }

    async fn rpc_get_account(&self, request: GetAccountRequest) -> Result<GetAccountResponse> {
        self.get_account(request).await.map_err(SdkError::from)
    }

    async fn rpc_get_balance(&self, request: GetBalanceRequest) -> Result<Amount> {
        self.get_balance(request).await.map_err(SdkError::from)
    }

    async fn rpc_get_balances(&self, request: GetBalancesRequest) -> Result<GetBalancesResponse> {
        self.get_balances(request).await.map_err(SdkError::from)
    }

    async fn rpc_get_current_block_index(&self) -> Result<GetCurrentBlockIndexResponse> {
        self.get_current_block_index(GetCurrentBlockIndexRequest::new())
            .await
            .map_err(SdkError::from)
    }

    async fn rpc_get_component(
        &self,
        request: GetComponentRequest,
    ) -> Result<GetComponentResponse> {
        self.get_component(request).await.map_err(SdkError::from)
    }

    async fn rpc_get_storage_at(
        &self,
        request: GetStorageAtRequest,
    ) -> Result<Option<Base64Bytes>> {
        self.get_storage_at(request).await.map_err(SdkError::from)
    }

    async fn rpc_get_contract(&self, request: GetContractRequest) -> Result<GetContractResponse> {
        self.get_contract(request).await.map_err(SdkError::from)
    }

    async fn rpc_get_abi_by_contract_id(
        &self,
        request: GetAbiByContractIdRequest,
    ) -> Result<GetAbiByContractIdResponse> {
        self.get_abi_by_contract_id(request)
            .await
            .map_err(SdkError::from)
    }

    async fn rpc_get_abi_by_contract_code_id(
        &self,
        request: GetAbiByContractCodeIdRequest,
    ) -> Result<GetAbiByContractCodeIdResponse> {
        self.get_abi_by_contract_code_id(request)
            .await
            .map_err(SdkError::from)
    }

    async fn rpc_get_trace(&self, request: GetTraceRequest) -> Result<TraceInfo> {
        self.get_trace(request)
            .await
            .map(|response| response.into_trace_info())
            .map_err(SdkError::from)
    }

    async fn rpc_internal_submit_activation(&self, payload: Base64Bytes) -> Result<ActivationId> {
        self.internal_submit_activation(payload)
            .await
            .map_err(SdkError::from)
    }

    async fn rpc_gci_get_balance(&self, entity_id: EntityId) -> Result<Amount> {
        self.gci_get_balance(entity_id)
            .await
            .map_err(SdkError::from)
    }
}

#[async_trait]
impl<T> GenClientRpcTransport for T
where
    T: HasRpcBackend + Send + Sync,
{
    async fn rpc_get_version(&self) -> Result<GetVersionResponse> {
        self.backend().rpc_get_version().await
    }

    async fn rpc_view(&self, request: ViewRequest) -> Result<ViewResult> {
        self.backend().rpc_view(request).await
    }

    async fn rpc_simulate_activation(
        &self,
        request: SimulateActivationRequest,
    ) -> Result<SimulateActivationResponse> {
        self.backend().rpc_simulate_activation(request).await
    }

    async fn rpc_submit_activation(
        &self,
        request: SubmitActivationRequest,
    ) -> Result<ActivationId> {
        self.backend().rpc_submit_activation(request).await
    }

    async fn rpc_get_activation(
        &self,
        activation_id: ActivationId,
    ) -> Result<Option<ActivationInfo>> {
        self.backend().rpc_get_activation(activation_id).await
    }

    async fn rpc_get_block(&self, request: GetBlockRequest) -> Result<ClosedBlock> {
        self.backend().rpc_get_block(request).await
    }

    async fn rpc_get_account(&self, request: GetAccountRequest) -> Result<GetAccountResponse> {
        self.backend().rpc_get_account(request).await
    }

    async fn rpc_get_balance(&self, request: GetBalanceRequest) -> Result<Amount> {
        self.backend().rpc_get_balance(request).await
    }

    async fn rpc_get_balances(&self, request: GetBalancesRequest) -> Result<GetBalancesResponse> {
        self.backend().rpc_get_balances(request).await
    }

    async fn rpc_get_current_block_index(&self) -> Result<GetCurrentBlockIndexResponse> {
        self.backend().rpc_get_current_block_index().await
    }

    async fn rpc_get_component(
        &self,
        request: GetComponentRequest,
    ) -> Result<GetComponentResponse> {
        self.backend().rpc_get_component(request).await
    }

    async fn rpc_get_storage_at(
        &self,
        request: GetStorageAtRequest,
    ) -> Result<Option<Base64Bytes>> {
        self.backend().rpc_get_storage_at(request).await
    }

    async fn rpc_get_contract(&self, request: GetContractRequest) -> Result<GetContractResponse> {
        self.backend().rpc_get_contract(request).await
    }

    async fn rpc_get_abi_by_contract_id(
        &self,
        request: GetAbiByContractIdRequest,
    ) -> Result<GetAbiByContractIdResponse> {
        self.backend().rpc_get_abi_by_contract_id(request).await
    }

    async fn rpc_get_abi_by_contract_code_id(
        &self,
        request: GetAbiByContractCodeIdRequest,
    ) -> Result<GetAbiByContractCodeIdResponse> {
        self.backend()
            .rpc_get_abi_by_contract_code_id(request)
            .await
    }

    async fn rpc_get_trace(&self, request: GetTraceRequest) -> Result<TraceInfo> {
        self.backend().rpc_get_trace(request).await
    }

    async fn rpc_internal_submit_activation(&self, payload: Base64Bytes) -> Result<ActivationId> {
        self.backend().rpc_internal_submit_activation(payload).await
    }

    async fn rpc_gci_get_balance(&self, entity_id: EntityId) -> Result<Amount> {
        self.backend().rpc_gci_get_balance(entity_id).await
    }
}
