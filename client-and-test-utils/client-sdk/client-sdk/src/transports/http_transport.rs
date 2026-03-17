//! HTTP transport implementation.
//!
//! JSON-RPC HTTP transport implementation.
//!
//! This transport uses the generated `jsonrpsee` client for the `ValidatorRpcApi`
//! (from `gen-rpc-client`) via the `gen-rpc` crate.

use async_trait::async_trait;
use borsh::BorshSerialize;
use bytes::Bytes;
use gen_rpc_client::HttpClient;

use ecalls::types::{ComponentCall, FunctionCall};
use gen_rpc_client::ValidatorRpcApiClient;
use gen_rpc_client::types::{ActivationInfo, Base64Bytes, EntityId, ViewResult};
use gen_rpc_wire::{
    EXTERNAL_ACTIVATION_PAYLOAD_ENCODING_VERSION, EXTERNAL_ACTIVATION_VERSION, ExternalActivation,
    ReadOnlyActivation,
};
use rpc_types::{
    EntityFaucetRequest, GetAbiByContractCodeIdRequest, GetAbiByContractCodeIdResponse,
    GetAbiByContractIdRequest, GetAbiByContractIdResponse, GetActivationRequest,
    GetComponentRequest, GetComponentResponse, SubmitActivationRequest, ViewRequest,
};
use vm_primitives::{
    ActivationId,
    external_activation::ChainId,
    gvm::{GvmComponentId, GvmContract, GvmContractCodeId},
};
use vm_primitives::{BlockIndex, EddsaPublicKey, EddsaSignature, UserOperationMetadata};

const PLACEHOLDER_EXTERNAL_ACTIVATION_CHAIN_ID: ChainId = ChainId::new(1);

use crate::errors::{Result, SdkError, TransportError};
use crate::transport::Transport;

/// JSON-RPC HTTP transport using the `ValidatorRpcApi` generated client.
///
/// Notes:
/// - `Transport::send_call` requires an external activation; this transport therefore needs a
///   configured `sender_entity_id`. Nonce handling is currently a placeholder (DVNV-96).
#[derive(Clone)]
pub struct HttpTransport {
    client: HttpClient,
    sender_entity_id: EntityId,
}

impl HttpTransport {
    pub fn new(url: &str, sender_entity_id: EntityId) -> Result<Self> {
        let client =
            gen_rpc_client::new_http_client(url, gen_rpc_client::ClientConfig::builder().build())
                .map_err(|err| TransportError::InvalidUrl {
                message: err.to_string(),
            })?;
        Ok(Self {
            client,
            sender_entity_id,
        })
    }

    fn build_function_call<A: BorshSerialize>(func: &str, args: A) -> Result<FunctionCall> {
        let args_bytes = borsh::to_vec(&args).map_err(|err| SdkError::Encode(err.to_string()))?;
        Ok(FunctionCall::new(func, args_bytes))
    }

    async fn build_external_activation_payload<A: BorshSerialize>(
        &self,
        contract: &GvmComponentId,
        func: &str,
        args: A,
        metadata: Option<UserOperationMetadata>,
    ) -> Result<Base64Bytes> {
        let call_data = Self::build_function_call(func, args)?;
        let mut component_call = ComponentCall::new(*contract, func, call_data.input);
        if let Some(m) = metadata {
            component_call = component_call.with_metadata(m);
        }
        // TODO(CORE-561): Replace placeholders with canonical signing and protocol config values.
        let payload = ExternalActivation::builder()
            .component_call(component_call)
            .to(*contract.component_entity_id())
            .signer(EddsaPublicKey::from(self.sender_entity_id))
            .signature(EddsaSignature::new([0u8; 64]))
            .version(EXTERNAL_ACTIVATION_VERSION)
            .chain_id(PLACEHOLDER_EXTERNAL_ACTIVATION_CHAIN_ID)
            .valid_until_block(BlockIndex::new(u128::MAX))
            .payload_encoding_version(EXTERNAL_ACTIVATION_PAYLOAD_ENCODING_VERSION)
            .build();
        let bytes = borsh::to_vec(&payload).map_err(|err| SdkError::Encode(err.to_string()))?;
        Ok(Base64Bytes::from(Bytes::from(bytes)))
    }

    fn build_read_only_activation_payload<A: BorshSerialize>(
        &self,
        contract: &GvmComponentId,
        func: &str,
        args: A,
    ) -> Result<Base64Bytes> {
        let call_data = Self::build_function_call(func, args)?;
        let component_call = ComponentCall::new(*contract, func, call_data.input);
        let payload = ReadOnlyActivation::new(component_call, self.sender_entity_id);
        let bytes = borsh::to_vec(&payload).map_err(|err| SdkError::Encode(err.to_string()))?;
        Ok(Base64Bytes::from(Bytes::from(bytes)))
    }
}

#[async_trait(?Send)]
impl Transport for HttpTransport {
    async fn send_call<A: BorshSerialize>(
        &self,
        contract: &GvmComponentId,
        func: &str,
        args: A,
        metadata: Option<UserOperationMetadata>,
    ) -> Result<ActivationId> {
        let payload = self
            .build_external_activation_payload(contract, func, args, metadata)
            .await?;
        Ok(self
            .client
            .submit_activation(SubmitActivationRequest::new(payload))
            .await
            .map_err(|err| TransportError::RequestFailed {
                message: err.to_string(),
            })?)
    }

    async fn send_view<A: BorshSerialize>(
        &self,
        contract: &GvmComponentId,
        func: &str,
        args: A,
    ) -> Result<Vec<u8>> {
        let payload = self.build_read_only_activation_payload(contract, func, args)?;
        let ViewResult { bytes } =
            self.client
                .view(ViewRequest::new(payload))
                .await
                .map_err(|err| TransportError::RequestFailed {
                    message: err.to_string(),
                })?;
        Ok(bytes.into_bytes().to_vec())
    }

    async fn get_activation_info(
        &self,
        activation_id: ActivationId,
    ) -> Result<Option<ActivationInfo>> {
        self.client
            .get_activation(GetActivationRequest::new(activation_id))
            .await
            .map_err(|err| {
                SdkError::from(TransportError::RequestFailed {
                    message: err.to_string(),
                })
            })
    }
}

impl HttpTransport {
    /// Bootstraps an entity via the faucet endpoint.
    ///
    /// Returns the faucet activation ID on success.
    pub async fn entity_faucet(&self, entity_id: EntityId) -> Result<ActivationId> {
        self.client
            .entity_faucet(EntityFaucetRequest::new(entity_id))
            .await
            .map_err(|err| TransportError::RequestFailed {
                message: err.to_string(),
            })
            .map_err(SdkError::from)
    }

    /// Sends a raw activation payload with signature.
    ///
    /// This method is useful for operations like push that need to send
    /// pre-constructed activation payloads rather than building them
    /// through the Transport trait's contract call interface.
    ///
    /// # Arguments
    ///
    /// * `payload` - Base64-encoded activation payload
    ///
    /// # Returns
    ///
    /// Returns the activation ID on success.
    ///
    /// # Errors
    ///
    /// Returns an [`SdkError`] if the request fails.
    pub async fn send_raw_activation(&self, payload: Base64Bytes) -> Result<ActivationId> {
        Ok(self
            .client
            .submit_activation(SubmitActivationRequest::new(payload))
            .await
            .map_err(|err| TransportError::RequestFailed {
                message: err.to_string(),
            })?)
    }

    /// Fetches ABIs for a deployed contract via RPC.
    ///
    /// # Arguments
    ///
    /// * `contract` - The deployed contract identifier.
    ///
    /// # Returns
    ///
    /// Returns ABI metadata for all components in the contract.
    ///
    /// # Errors
    ///
    /// Returns an [`SdkError`] if the RPC request fails.
    pub async fn get_abi_by_contract_id(
        &self,
        contract: GvmContract,
    ) -> Result<GetAbiByContractIdResponse> {
        self.client
            .get_abi_by_contract_id(GetAbiByContractIdRequest::from(contract))
            .await
            .map_err(|err| TransportError::RequestFailed {
                message: err.to_string(),
            })
            .map_err(SdkError::from)
    }

    /// Fetches ABIs for pushed contract code via RPC.
    ///
    /// # Arguments
    ///
    /// * `contract_code_id` - The contract code ID.
    ///
    /// # Returns
    ///
    /// Returns ABI metadata for all components in the contract code.
    ///
    /// # Errors
    ///
    /// Returns an [`SdkError`] if the RPC request fails.
    pub async fn get_abi_by_contract_code_id(
        &self,
        contract_code_id: GvmContractCodeId,
    ) -> Result<GetAbiByContractCodeIdResponse> {
        self.client
            .get_abi_by_contract_code_id(GetAbiByContractCodeIdRequest::from(contract_code_id))
            .await
            .map_err(|err| TransportError::RequestFailed {
                message: err.to_string(),
            })
            .map_err(SdkError::from)
    }

    /// Fetches component metadata including the resolved component ID.
    ///
    /// This is useful when a component ID has a default/unspecified code ID
    /// (zeroed pusher_entity and push_index) and needs to be resolved to the
    /// actual code ID before use.
    ///
    /// # Arguments
    ///
    /// * `component_id` - The component ID to query (may have default code ID).
    ///
    /// # Returns
    ///
    /// Returns the component response including the resolved component ID.
    ///
    /// # Errors
    ///
    /// Returns an [`SdkError`] if the RPC request fails.
    pub async fn get_component(
        &self,
        component_id: GvmComponentId,
    ) -> Result<GetComponentResponse> {
        self.client
            .get_component(GetComponentRequest::new(component_id))
            .await
            .map_err(|err| TransportError::RequestFailed {
                message: err.to_string(),
            })
            .map_err(SdkError::from)
    }
}

#[cfg(all(test, feature = "http"))]
mod tests {
    use super::*;

    use crate::test_utils::test_component_id;
    use gen_rpc_client::ValidatorRpcApiServer;
    use jsonrpsee::server::Server;
    use jsonrpsee::types::ErrorObjectOwned;
    use jsonrpsee::types::error::{CALL_EXECUTION_FAILED_CODE, ErrorCode, SERVER_IS_BUSY_CODE};
    use rpc_types::{
        FundAccountRequest as RpcFundAccountRequest, GetBlockRequest as RpcGetBlockRequest,
        GetComponentRequest as RpcGetComponentRequest, GetContractRequest as RpcGetContractRequest,
        GetContractResponse, GetCurrentBlockIndexRequest as RpcGetCurrentBlockIndexRequest,
        GetCurrentBlockIndexResponse as RpcGetCurrentBlockIndexResponse,
        GetEntityRequest as RpcGetEntityRequest, GetStorageAtRequest as RpcGetStorageAtRequest,
        GetTraceRequest as RpcGetTraceRequest,
    };
    use vm_primitives::{
        H256, VmComponentIndex,
        gvm::{GvmComponentIndex, GvmPushIndex},
    };

    fn rpc_error(code: i32, message: impl Into<String>) -> ErrorObjectOwned {
        ErrorObjectOwned::owned(code, message, None::<()>)
    }

    fn rpc_method_not_found_error() -> ErrorObjectOwned {
        rpc_error(ErrorCode::MethodNotFound.code(), "not implemented")
    }

    struct TestRpcService {
        expected_view_bytes: Vec<u8>,
        expected_call_args_bytes: Vec<u8>,
        expected_call_func: String,
        expected_call_contract: GvmComponentId,
        expected_sender: EntityId,
        rpc_activation_id: ActivationId,
        abi_by_contract_id_result: std::result::Result<GetAbiByContractIdResponse, String>,
        abi_by_contract_code_id_result: std::result::Result<GetAbiByContractCodeIdResponse, String>,
    }

    #[async_trait]
    impl ValidatorRpcApiServer for TestRpcService {
        async fn submit_activation(
            &self,
            request: SubmitActivationRequest,
        ) -> jsonrpsee::core::RpcResult<ActivationId> {
            let payload = request.into_payload();
            if payload.as_ref().is_empty() {
                return Err(rpc_error(
                    ErrorCode::InvalidParams.code(),
                    "payload must not be empty",
                ));
            }

            let payload_bytes = payload.into_bytes();
            let activation_payload: ExternalActivation = borsh::from_slice(&payload_bytes)
                .map_err(|e| {
                    rpc_error(
                        CALL_EXECUTION_FAILED_CODE,
                        format!("payload deserialize failed: {e}"),
                    )
                })?;

            assert_eq!(
                activation_payload.component_call.target,
                self.expected_call_contract
            );
            assert_eq!(
                activation_payload.signer,
                EddsaPublicKey::from(self.expected_sender)
            );
            assert_eq!(
                activation_payload
                    .to
                    .unwrap_or(*self.expected_call_contract.component_entity_id()),
                *self.expected_call_contract.component_entity_id()
            );
            assert_eq!(
                activation_payload.valid_until_block,
                BlockIndex::new(u128::MAX),
                "client sends valid_until_block = u128::MAX"
            );
            assert_eq!(
                activation_payload.component_call.call_data.entry_point,
                self.expected_call_func
            );
            assert_eq!(
                activation_payload.component_call.call_data.input.as_ref(),
                self.expected_call_args_bytes.as_slice()
            );

            Ok(self.rpc_activation_id)
        }

        async fn view(&self, request: ViewRequest) -> jsonrpsee::core::RpcResult<ViewResult> {
            let payload = request.into_payload();
            if payload.as_ref().is_empty() {
                return Err(rpc_error(
                    ErrorCode::InvalidParams.code(),
                    "payload must not be empty",
                ));
            }

            let payload_bytes = payload.into_bytes();
            let view_payload: ReadOnlyActivation =
                borsh::from_slice(&payload_bytes).map_err(|e| {
                    rpc_error(
                        CALL_EXECUTION_FAILED_CODE,
                        format!("payload deserialize failed: {e}"),
                    )
                })?;

            assert_eq!(
                view_payload.component_call.target,
                self.expected_call_contract
            );
            assert_eq!(view_payload.sender_entity_id, self.expected_sender);

            Ok(ViewResult {
                bytes: Base64Bytes::from(Bytes::from(self.expected_view_bytes.clone())),
            })
        }

        async fn get_component(
            &self,
            _request: RpcGetComponentRequest,
        ) -> jsonrpsee::core::RpcResult<GetComponentResponse> {
            Err(rpc_method_not_found_error())
        }

        async fn get_storage_at(
            &self,
            _request: RpcGetStorageAtRequest,
        ) -> jsonrpsee::core::RpcResult<Option<Base64Bytes>> {
            Err(rpc_method_not_found_error())
        }

        async fn get_block(
            &self,
            _request: RpcGetBlockRequest,
        ) -> jsonrpsee::core::RpcResult<gen_rpc_client::types::ClosedBlock> {
            Err(rpc_method_not_found_error())
        }

        async fn get_current_block_index(
            &self,
            _request: RpcGetCurrentBlockIndexRequest,
        ) -> jsonrpsee::core::RpcResult<RpcGetCurrentBlockIndexResponse> {
            Err(rpc_method_not_found_error())
        }

        async fn get_contract(
            &self,
            _request: RpcGetContractRequest,
        ) -> jsonrpsee::core::RpcResult<GetContractResponse> {
            Err(rpc_method_not_found_error())
        }

        async fn get_abi_by_contract_id(
            &self,
            _request: GetAbiByContractIdRequest,
        ) -> jsonrpsee::core::RpcResult<GetAbiByContractIdResponse> {
            match &self.abi_by_contract_id_result {
                Ok(response) => Ok(response.clone()),
                Err(message) => Err(rpc_error(CALL_EXECUTION_FAILED_CODE, message.clone())),
            }
        }

        async fn get_abi_by_contract_code_id(
            &self,
            _request: GetAbiByContractCodeIdRequest,
        ) -> jsonrpsee::core::RpcResult<GetAbiByContractCodeIdResponse> {
            match &self.abi_by_contract_code_id_result {
                Ok(response) => Ok(response.clone()),
                Err(message) => Err(rpc_error(CALL_EXECUTION_FAILED_CODE, message.clone())),
            }
        }

        async fn get_trace(
            &self,
            _request: RpcGetTraceRequest,
        ) -> jsonrpsee::core::RpcResult<gen_rpc_client::types::TraceInfo> {
            Err(rpc_method_not_found_error())
        }

        async fn get_entity(
            &self,
            _request: RpcGetEntityRequest,
        ) -> jsonrpsee::core::RpcResult<rpc_types::GetEntityResponse> {
            Err(rpc_method_not_found_error())
        }

        async fn get_activation(
            &self,
            _request: GetActivationRequest,
        ) -> jsonrpsee::core::RpcResult<Option<ActivationInfo>> {
            Ok(None)
        }

        async fn simulate_activation(
            &self,
            _request: rpc_types::SimulateActivationRequest,
        ) -> jsonrpsee::core::RpcResult<gen_rpc_client::types::SimulateActivationResponse> {
            Err(rpc_error(
                SERVER_IS_BUSY_CODE,
                "simulate_activation RPC method is not supported on HttpTransport",
            ))
        }

        async fn fund_account(
            &self,
            _request: RpcFundAccountRequest,
        ) -> jsonrpsee::core::RpcResult<bool> {
            Err(rpc_method_not_found_error())
        }

        async fn reset_state(&self) -> jsonrpsee::core::RpcResult<bool> {
            Err(rpc_method_not_found_error())
        }

        async fn entity_faucet(
            &self,
            _request: EntityFaucetRequest,
        ) -> jsonrpsee::core::RpcResult<ActivationId> {
            Err(rpc_method_not_found_error())
        }
    }

    #[tokio::test]
    async fn send_view_returns_raw_bytes_from_view_result() {
        let contract = test_component_id();
        let sender = EntityId::from_bytes([9; 32]);

        let expected_view_bytes = vec![1u8, 2, 3, 4];
        let rpc_activation_id =
            ActivationId::new(H256::from_bytes([1; 32]), EntityId::from_bytes([2; 32]));

        let service = TestRpcService {
            expected_view_bytes: expected_view_bytes.clone(),
            expected_call_args_bytes: borsh::to_vec(&()).expect("borsh encode args"),
            expected_call_func: "noop".to_string(),
            expected_call_contract: contract,
            expected_sender: sender,
            rpc_activation_id,
            abi_by_contract_id_result: Err("not implemented".to_string()),
            abi_by_contract_code_id_result: Err("not implemented".to_string()),
        };

        let server = Server::builder()
            .build("127.0.0.1:0")
            .await
            .expect("start server");
        let addr = server.local_addr().expect("local addr");
        let handle = server.start(service.into_rpc());

        let url = format!("http://{addr}");
        let transport = HttpTransport::new(&url, sender).expect("transport");

        let bytes = transport
            .send_view(&contract, "noop", ())
            .await
            .expect("view");
        assert_eq!(bytes, expected_view_bytes);

        handle.stop().expect("stop server");
    }

    #[tokio::test]
    async fn send_call_submits_external_activation_and_parses_activation_id() {
        let contract = test_component_id();
        let sender = EntityId::from_bytes([7; 32]);
        let rpc_id = ActivationId::new(H256::from_bytes([3; 32]), EntityId::from_bytes([4; 32]));

        let args = (42u64,);
        let expected_args_bytes = borsh::to_vec(&args).expect("borsh encode args");

        let service = TestRpcService {
            expected_view_bytes: vec![],
            expected_call_args_bytes: expected_args_bytes,
            expected_call_func: "set".to_string(),
            expected_call_contract: contract,
            expected_sender: sender,
            rpc_activation_id: rpc_id,
            abi_by_contract_id_result: Err("not implemented".to_string()),
            abi_by_contract_code_id_result: Err("not implemented".to_string()),
        };

        let server = Server::builder()
            .build("127.0.0.1:0")
            .await
            .expect("start server");
        let addr = server.local_addr().expect("local addr");
        let handle = server.start(service.into_rpc());

        let url = format!("http://{addr}");
        let transport = HttpTransport::new(&url, sender).expect("transport");

        let activation_id = transport
            .send_call(&contract, "set", args, None)
            .await
            .expect("call");
        assert_eq!(activation_id, rpc_id);

        handle.stop().expect("stop server");
    }

    #[tokio::test]
    async fn get_abi_helpers_return_responses_when_rpc_succeeds() {
        let contract = test_component_id();
        let sender = EntityId::from_bytes([5; 32]);
        let rpc_activation_id =
            ActivationId::new(H256::from_bytes([8; 32]), EntityId::from_bytes([9; 32]));
        let expected_contract_response = GetAbiByContractIdResponse::new(vec![]);
        let expected_contract_code_response = GetAbiByContractCodeIdResponse::new(vec![]);
        let service = TestRpcService {
            expected_view_bytes: vec![],
            expected_call_args_bytes: borsh::to_vec(&()).expect("borsh encode args"),
            expected_call_func: "noop".to_string(),
            expected_call_contract: contract,
            expected_sender: sender,
            rpc_activation_id,
            abi_by_contract_id_result: Ok(expected_contract_response.clone()),
            abi_by_contract_code_id_result: Ok(expected_contract_code_response.clone()),
        };

        let server = Server::builder()
            .build("127.0.0.1:0")
            .await
            .expect("start server");
        let addr = server.local_addr().expect("local addr");
        let handle = server.start(service.into_rpc());

        let url = format!("http://{addr}");
        let transport = HttpTransport::new(&url, sender).expect("transport");

        let contract_id = GvmContract::new(
            sender,
            GvmComponentIndex::specified(VmComponentIndex::new(0)),
        );
        let contract_response = transport
            .get_abi_by_contract_id(contract_id)
            .await
            .expect("abi by contract id");
        assert_eq!(contract_response.abis, expected_contract_response.abis);

        let contract_code_id = GvmContractCodeId::new(sender, GvmPushIndex::new(0));
        let contract_code_response = transport
            .get_abi_by_contract_code_id(contract_code_id)
            .await
            .expect("abi by contract code id");
        assert_eq!(
            contract_code_response.abis,
            expected_contract_code_response.abis
        );

        handle.stop().expect("stop server");
    }

    #[tokio::test]
    async fn get_abi_helpers_map_rpc_errors_to_sdk_transport_error() {
        let contract = test_component_id();
        let sender = EntityId::from_bytes([6; 32]);
        let rpc_activation_id =
            ActivationId::new(H256::from_bytes([10; 32]), EntityId::from_bytes([11; 32]));
        let contract_err_message = "abi_by_contract_id rpc failure";
        let contract_code_err_message = "abi_by_contract_code_id rpc failure";
        let service = TestRpcService {
            expected_view_bytes: vec![],
            expected_call_args_bytes: borsh::to_vec(&()).expect("borsh encode args"),
            expected_call_func: "noop".to_string(),
            expected_call_contract: contract,
            expected_sender: sender,
            rpc_activation_id,
            abi_by_contract_id_result: Err(contract_err_message.to_string()),
            abi_by_contract_code_id_result: Err(contract_code_err_message.to_string()),
        };

        let server = Server::builder()
            .build("127.0.0.1:0")
            .await
            .expect("start server");
        let addr = server.local_addr().expect("local addr");
        let handle = server.start(service.into_rpc());

        let url = format!("http://{addr}");
        let transport = HttpTransport::new(&url, sender).expect("transport");

        let contract_id = GvmContract::new(
            sender,
            GvmComponentIndex::specified(VmComponentIndex::new(0)),
        );
        let contract_err = transport
            .get_abi_by_contract_id(contract_id)
            .await
            .expect_err("expected ABI-by-contract-id error");
        match contract_err {
            SdkError::Transport(TransportError::RequestFailed { message }) => {
                assert!(message.contains(contract_err_message));
            }
            other => panic!("expected Transport(RequestFailed), got {other:?}"),
        }

        let contract_code_id = GvmContractCodeId::new(sender, GvmPushIndex::new(0));
        let contract_code_err = transport
            .get_abi_by_contract_code_id(contract_code_id)
            .await
            .expect_err("expected ABI-by-contract-code-id error");
        match contract_code_err {
            SdkError::Transport(TransportError::RequestFailed { message }) => {
                assert!(message.contains(contract_code_err_message));
            }
            other => panic!("expected Transport(RequestFailed), got {other:?}"),
        }

        handle.stop().expect("stop server");
    }
}
