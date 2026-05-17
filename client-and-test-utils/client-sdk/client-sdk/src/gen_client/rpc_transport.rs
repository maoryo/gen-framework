//! Transport-level RPC dispatch shared by JSON-RPC and gRPC backends.

use crate::errors::{Result, SdkError, ServerError};
use async_trait::async_trait;
use enum_dispatch::enum_dispatch;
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

/// Async RPC surface shared by JSON-RPC and gRPC transports, with errors mapped to [`SdkError`].
///
/// Each implementation applies transport-specific normalization (for example JSON-RPC
/// `GetBlockResponse` aggregation vs gRPC `ClosedBlock`, or missing-activation error shapes)
/// so [`super::GenClient`] can call through [`enum_dispatch`] without transport `match`es.
#[async_trait]
#[enum_dispatch]
pub(super) trait GenClientRpcTransport {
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
}

#[async_trait]
impl GenClientRpcTransport for Box<HttpClient> {
    async fn rpc_get_version(&self) -> Result<GetVersionResponse> {
        GenRpcApiClient::get_version(self.as_ref(), GetVersionRequest::new())
            .await
            .map_err(SdkError::from)
    }

    async fn rpc_view(&self, request: ViewRequest) -> Result<ViewResult> {
        GenRpcApiClient::view(self.as_ref(), request)
            .await
            .map_err(SdkError::from)
    }

    async fn rpc_simulate_activation(
        &self,
        request: SimulateActivationRequest,
    ) -> Result<SimulateActivationResponse> {
        GenRpcApiClient::simulate_activation(self.as_ref(), request)
            .await
            .map_err(SdkError::from)
    }

    async fn rpc_submit_activation(
        &self,
        request: SubmitActivationRequest,
    ) -> Result<ActivationId> {
        GenRpcApiClient::submit_activation(self.as_ref(), request)
            .await
            .map_err(SdkError::from)
    }

    async fn rpc_get_activation(
        &self,
        activation_id: ActivationId,
    ) -> Result<Option<ActivationInfo>> {
        match GenRpcApiClient::get_activation(
            self.as_ref(),
            GetActivationRequest::new(activation_id),
        )
        .await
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
        GenRpcApiClient::get_block(self.as_ref(), request)
            .await
            .map(|response| response.into_closed_block())
            .map_err(SdkError::from)
    }

    async fn rpc_get_account(&self, request: GetAccountRequest) -> Result<GetAccountResponse> {
        GenRpcApiClient::get_account(self.as_ref(), request)
            .await
            .map_err(SdkError::from)
    }

    async fn rpc_get_balance(&self, request: GetBalanceRequest) -> Result<Amount> {
        GenRpcApiClient::get_balance(self.as_ref(), request)
            .await
            .map_err(SdkError::from)
    }

    async fn rpc_get_balances(&self, request: GetBalancesRequest) -> Result<GetBalancesResponse> {
        GenRpcApiClient::get_balances(self.as_ref(), request)
            .await
            .map_err(SdkError::from)
    }

    async fn rpc_get_current_block_index(&self) -> Result<GetCurrentBlockIndexResponse> {
        GenRpcApiClient::get_current_block_index(self.as_ref(), GetCurrentBlockIndexRequest::new())
            .await
            .map_err(SdkError::from)
    }

    async fn rpc_get_component(
        &self,
        request: GetComponentRequest,
    ) -> Result<GetComponentResponse> {
        GenRpcApiClient::get_component(self.as_ref(), request)
            .await
            .map_err(SdkError::from)
    }

    async fn rpc_get_storage_at(
        &self,
        request: GetStorageAtRequest,
    ) -> Result<Option<Base64Bytes>> {
        GenRpcApiClient::get_storage_at(self.as_ref(), request)
            .await
            .map_err(SdkError::from)
    }

    async fn rpc_get_contract(&self, request: GetContractRequest) -> Result<GetContractResponse> {
        GenRpcApiClient::get_contract(self.as_ref(), request)
            .await
            .map_err(SdkError::from)
    }

    async fn rpc_get_abi_by_contract_id(
        &self,
        request: GetAbiByContractIdRequest,
    ) -> Result<GetAbiByContractIdResponse> {
        GenRpcApiClient::get_abi_by_contract_id(self.as_ref(), request)
            .await
            .map_err(SdkError::from)
    }

    async fn rpc_get_abi_by_contract_code_id(
        &self,
        request: GetAbiByContractCodeIdRequest,
    ) -> Result<GetAbiByContractCodeIdResponse> {
        GenRpcApiClient::get_abi_by_contract_code_id(self.as_ref(), request)
            .await
            .map_err(SdkError::from)
    }

    async fn rpc_get_trace(&self, request: GetTraceRequest) -> Result<TraceInfo> {
        GenRpcApiClient::get_trace(self.as_ref(), request)
            .await
            .map(|response| response.into_trace_info())
            .map_err(SdkError::from)
    }
}

#[async_trait]
impl GenClientRpcTransport for Box<GrpcClient> {
    async fn rpc_get_version(&self) -> Result<GetVersionResponse> {
        self.as_ref()
            .get_version(GetVersionRequest::new())
            .await
            .map_err(SdkError::from)
    }

    async fn rpc_view(&self, request: ViewRequest) -> Result<ViewResult> {
        self.as_ref().view(request).await.map_err(SdkError::from)
    }

    async fn rpc_simulate_activation(
        &self,
        request: SimulateActivationRequest,
    ) -> Result<SimulateActivationResponse> {
        self.as_ref()
            .simulate_activation(request)
            .await
            .map_err(SdkError::from)
    }

    async fn rpc_submit_activation(
        &self,
        request: SubmitActivationRequest,
    ) -> Result<ActivationId> {
        self.as_ref()
            .submit_activation(request)
            .await
            .map_err(SdkError::from)
    }

    async fn rpc_get_activation(
        &self,
        activation_id: ActivationId,
    ) -> Result<Option<ActivationInfo>> {
        match self
            .as_ref()
            .get_activation(GetActivationRequest::new(activation_id))
            .await
        {
            Ok(response) => Ok(Some(response.into())),
            Err(error) => {
                if error.code() == Code::NotFound {
                    return Ok(None);
                }
                let sdk_error = SdkError::from(*error);
                if is_activation_missing_jsonrpc_error(&sdk_error) {
                    return Ok(None);
                }
                Err(sdk_error)
            }
        }
    }

    async fn rpc_get_block(&self, request: GetBlockRequest) -> Result<ClosedBlock> {
        self.as_ref()
            .get_block(request)
            .await
            .map_err(SdkError::from)
    }

    async fn rpc_get_account(&self, request: GetAccountRequest) -> Result<GetAccountResponse> {
        self.as_ref()
            .get_account(request)
            .await
            .map_err(SdkError::from)
    }

    async fn rpc_get_balance(&self, request: GetBalanceRequest) -> Result<Amount> {
        self.as_ref()
            .get_balance(request)
            .await
            .map_err(SdkError::from)
    }

    async fn rpc_get_balances(&self, request: GetBalancesRequest) -> Result<GetBalancesResponse> {
        self.as_ref()
            .get_balances(request)
            .await
            .map_err(SdkError::from)
    }

    async fn rpc_get_current_block_index(&self) -> Result<GetCurrentBlockIndexResponse> {
        self.as_ref()
            .get_current_block_index(GetCurrentBlockIndexRequest::new())
            .await
            .map_err(SdkError::from)
    }

    async fn rpc_get_component(
        &self,
        request: GetComponentRequest,
    ) -> Result<GetComponentResponse> {
        self.as_ref()
            .get_component(request)
            .await
            .map_err(SdkError::from)
    }

    async fn rpc_get_storage_at(
        &self,
        request: GetStorageAtRequest,
    ) -> Result<Option<Base64Bytes>> {
        self.as_ref()
            .get_storage_at(request)
            .await
            .map_err(SdkError::from)
    }

    async fn rpc_get_contract(&self, request: GetContractRequest) -> Result<GetContractResponse> {
        self.as_ref()
            .get_contract(request)
            .await
            .map_err(SdkError::from)
    }

    async fn rpc_get_abi_by_contract_id(
        &self,
        request: GetAbiByContractIdRequest,
    ) -> Result<GetAbiByContractIdResponse> {
        self.as_ref()
            .get_abi_by_contract_id(request)
            .await
            .map_err(SdkError::from)
    }

    async fn rpc_get_abi_by_contract_code_id(
        &self,
        request: GetAbiByContractCodeIdRequest,
    ) -> Result<GetAbiByContractCodeIdResponse> {
        self.as_ref()
            .get_abi_by_contract_code_id(request)
            .await
            .map_err(SdkError::from)
    }

    async fn rpc_get_trace(&self, request: GetTraceRequest) -> Result<TraceInfo> {
        self.as_ref()
            .get_trace(request)
            .await
            .map(|response| response.into_trace_info())
            .map_err(SdkError::from)
    }
}
