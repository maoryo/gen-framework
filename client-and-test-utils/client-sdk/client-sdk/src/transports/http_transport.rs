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
use gen_rpc_client::conversions;
use gen_rpc_client::types::{
    ActivationId as RpcActivationId, ActivationInfo, Base64Bytes, EntityId as RpcEntityId,
    ViewResult,
};
use gen_rpc_wire::{ExternalActivation, ReadOnlyActivation};
use rpc_types::{GetAbiByContractCodeIdResponse, GetAbiByContractIdResponse};
use vm_primitives::{
    ActivationId,
    gvm::{GvmComponentId, GvmContract, GvmContractCodeId},
};
use vm_primitives::{BlockIndex, EntityId, EntityNonce, UserOperationMetadata};

use crate::errors::{Result, SdkError, TransportError};
use crate::transport::Transport;
use std::sync::Arc;
use tokio::sync::Mutex;

/// JSON-RPC HTTP transport using the `ValidatorRpcApi` generated client.
///
/// Notes:
/// - `Transport::send_call` requires an external activation; this transport therefore needs a
///   configured `sender_entity_id`. Nonce handling is currently a placeholder (DVNV-96).
#[derive(Clone)]
pub struct HttpTransport {
    client: HttpClient,
    sender_entity_id: EntityId,
    next_nonce: Arc<Mutex<EntityNonce>>,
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
            next_nonce: Arc::new(Mutex::new(EntityNonce::new(0))),
        })
    }

    fn dummy_signature() -> Base64Bytes {
        // Non-empty to satisfy server-side validation.
        Base64Bytes::from(Bytes::from_static(b"dummy_signature_for_testing_only"))
    }

    async fn next_nonce(&self) -> Result<EntityNonce> {
        // NOTE: This is a minimal nonce strategy for sequential calls from the same sender.
        // It intentionally avoids relying on network state (DVNV-96) and instead keeps an
        // in-transport counter shared across clones.
        //
        // We intentionally use an async mutex here since most of this code runs on green-threaded
        // runtimes (Tokio), and blocking `std::sync::Mutex` is discouraged.
        let mut guard = self.next_nonce.lock().await;
        let current = *guard;
        *guard = current
            .increment_by_one()
            .map_err(|err| SdkError::NonceOverflow(err.to_string()))?;
        Ok(current)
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
        let nonce = self.next_nonce().await?;
        let call_data = Self::build_function_call(func, args)?;
        let mut component_call = ComponentCall::new(*contract, func, call_data.input);
        if let Some(m) = metadata {
            component_call = component_call.with_metadata(m);
        }
        let payload = ExternalActivation::builder()
            .component_call(component_call)
            .sender_entity_id(self.sender_entity_id)
            .nonce(nonce)
            .max_block(BlockIndex::new(u128::MAX))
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
        let signature = Self::dummy_signature();
        let rpc_id = self
            .client
            .send_activation(payload, signature)
            .await
            .map_err(|err| TransportError::RequestFailed {
                message: err.to_string(),
            })?;
        conversions::activation_id_from_rpc(rpc_id).map_err(|err| SdkError::Decode(err.to_string()))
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
                .view(payload)
                .await
                .map_err(|err| TransportError::RequestFailed {
                    message: err.to_string(),
                })?;
        Ok(bytes.into_bytes().to_vec())
    }

    async fn get_activation_info(
        &self,
        activation_id: RpcActivationId,
    ) -> Result<Option<ActivationInfo>> {
        self.client
            .get_activation(activation_id)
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
    pub async fn entity_faucet(&self, entity_id: RpcEntityId) -> Result<RpcActivationId> {
        self.client
            .entity_faucet(entity_id)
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
    /// * `signature` - Base64-encoded signature
    ///
    /// # Returns
    ///
    /// Returns the activation ID on success.
    ///
    /// # Errors
    ///
    /// Returns an [`SdkError`] if the request fails.
    pub async fn send_raw_activation(
        &self,
        payload: Base64Bytes,
        signature: Base64Bytes,
    ) -> Result<ActivationId> {
        let rpc_id = self
            .client
            .send_activation(payload, signature)
            .await
            .map_err(|err| TransportError::RequestFailed {
                message: err.to_string(),
            })?;
        conversions::activation_id_from_rpc(rpc_id).map_err(|err| SdkError::Decode(err.to_string()))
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
            .get_abi_by_contract_id(contract)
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
            .get_abi_by_contract_code_id(contract_code_id)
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
    use gen_rpc_client::{ValidatorRpcApiServer, types::ActivationId as RpcActivationId};
    use jsonrpsee::server::Server;
    use rpc_types::{GetComponentResponse, GetContractResponse};
    use vm_primitives::{
        H256, VmComponentIndex,
        gvm::{GvmComponentIndex, GvmPushIndex},
    };

    struct TestRpcService {
        expected_view_bytes: Vec<u8>,
        expected_call_args_bytes: Vec<u8>,
        expected_call_func: String,
        expected_call_contract: GvmComponentId,
        expected_sender: EntityId,
        expected_first_nonce: EntityNonce,
        rpc_activation_id: RpcActivationId,
        abi_by_contract_id_result: std::result::Result<GetAbiByContractIdResponse, String>,
        abi_by_contract_code_id_result: std::result::Result<GetAbiByContractCodeIdResponse, String>,
    }

    #[async_trait]
    impl ValidatorRpcApiServer for TestRpcService {
        async fn send_activation(
            &self,
            payload: Base64Bytes,
            signature: Base64Bytes,
        ) -> jsonrpsee::core::RpcResult<RpcActivationId> {
            if payload.as_ref().is_empty() {
                return Err(jsonrpsee::types::ErrorObjectOwned::owned(
                    -32602,
                    "payload must not be empty",
                    None::<()>,
                ));
            }
            if signature.as_ref().is_empty() {
                return Err(jsonrpsee::types::ErrorObjectOwned::owned(
                    -32602,
                    "signature must not be empty",
                    None::<()>,
                ));
            }

            let payload_bytes = payload.into_bytes();
            let activation_payload: ExternalActivation = borsh::from_slice(&payload_bytes)
                .map_err(|e| {
                    jsonrpsee::types::ErrorObjectOwned::owned(
                        -32000,
                        format!("payload deserialize failed: {e}"),
                        None::<()>,
                    )
                })?;

            assert_eq!(
                activation_payload.component_call.target,
                self.expected_call_contract
            );
            assert_eq!(activation_payload.sender_entity_id, self.expected_sender);
            assert_eq!(activation_payload.nonce, self.expected_first_nonce);
            assert_eq!(
                activation_payload.max_block,
                BlockIndex::new(u128::MAX),
                "client sends max_block = u128::MAX"
            );
            assert_eq!(
                activation_payload.component_call.call_data.entry_point,
                self.expected_call_func
            );
            assert_eq!(
                activation_payload.component_call.call_data.input,
                self.expected_call_args_bytes
            );

            Ok(RpcActivationId(self.rpc_activation_id.0.clone()))
        }

        async fn view(&self, payload: Base64Bytes) -> jsonrpsee::core::RpcResult<ViewResult> {
            if payload.as_ref().is_empty() {
                return Err(jsonrpsee::types::ErrorObjectOwned::owned(
                    -32602,
                    "payload must not be empty",
                    None::<()>,
                ));
            }

            let payload_bytes = payload.into_bytes();
            let view_payload: ReadOnlyActivation =
                borsh::from_slice(&payload_bytes).map_err(|e| {
                    jsonrpsee::types::ErrorObjectOwned::owned(
                        -32000,
                        format!("payload deserialize failed: {e}"),
                        None::<()>,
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
            _id: gen_rpc_client::types::GvmComponentId,
        ) -> jsonrpsee::core::RpcResult<GetComponentResponse> {
            Err(jsonrpsee::types::ErrorObjectOwned::owned(
                -32601,
                "not implemented",
                None::<()>,
            ))
        }

        async fn get_storage_at(
            &self,
            _component_id: gen_rpc_client::types::ComponentId,
            _key: gen_rpc_client::types::StorageKey,
        ) -> jsonrpsee::core::RpcResult<Option<Base64Bytes>> {
            Err(jsonrpsee::types::ErrorObjectOwned::owned(
                -32601,
                "not implemented",
                None::<()>,
            ))
        }

        async fn get_block(
            &self,
            _block_index: gen_rpc_client::types::BlockIndex,
        ) -> jsonrpsee::core::RpcResult<gen_rpc_client::types::ClosedBlock> {
            Err(jsonrpsee::types::ErrorObjectOwned::owned(
                -32601,
                "not implemented",
                None::<()>,
            ))
        }

        async fn get_contract(
            &self,
            _system_id: GvmContract,
        ) -> jsonrpsee::core::RpcResult<GetContractResponse> {
            Err(jsonrpsee::types::ErrorObjectOwned::owned(
                -32601,
                "not implemented",
                None::<()>,
            ))
        }

        async fn get_abi_by_contract_id(
            &self,
            _contract_id: GvmContract,
        ) -> jsonrpsee::core::RpcResult<GetAbiByContractIdResponse> {
            match &self.abi_by_contract_id_result {
                Ok(response) => Ok(response.clone()),
                Err(message) => Err(jsonrpsee::types::ErrorObjectOwned::owned(
                    -32000,
                    message.clone(),
                    None::<()>,
                )),
            }
        }

        async fn get_abi_by_contract_code_id(
            &self,
            _contract_code_id: GvmContractCodeId,
        ) -> jsonrpsee::core::RpcResult<GetAbiByContractCodeIdResponse> {
            match &self.abi_by_contract_code_id_result {
                Ok(response) => Ok(response.clone()),
                Err(message) => Err(jsonrpsee::types::ErrorObjectOwned::owned(
                    -32000,
                    message.clone(),
                    None::<()>,
                )),
            }
        }

        async fn get_transaction(
            &self,
            _transaction_id: gen_rpc_client::types::TransactionId,
            _expanded_info: bool,
        ) -> jsonrpsee::core::RpcResult<gen_rpc_client::types::TransactionInfo> {
            Err(jsonrpsee::types::ErrorObjectOwned::owned(
                -32601,
                "not implemented",
                None::<()>,
            ))
        }

        async fn get_entity(
            &self,
            _entity_id: gen_rpc_client::types::EntityId,
            _expanded_info: bool,
        ) -> jsonrpsee::core::RpcResult<rpc_types::GetEntityResponse> {
            Err(jsonrpsee::types::ErrorObjectOwned::owned(
                -32601,
                "not implemented",
                None::<()>,
            ))
        }

        async fn get_activation(
            &self,
            _activation_id: RpcActivationId,
        ) -> jsonrpsee::core::RpcResult<Option<ActivationInfo>> {
            Ok(None)
        }

        async fn fund_account(
            &self,
            _entity_id: gen_rpc_client::types::EntityId,
            _amount: gen_rpc_client::types::Amount,
        ) -> jsonrpsee::core::RpcResult<bool> {
            Err(jsonrpsee::types::ErrorObjectOwned::owned(
                -32601,
                "not implemented",
                None::<()>,
            ))
        }

        async fn reset_state(&self) -> jsonrpsee::core::RpcResult<bool> {
            Err(jsonrpsee::types::ErrorObjectOwned::owned(
                -32601,
                "not implemented",
                None::<()>,
            ))
        }

        async fn entity_faucet(
            &self,
            _entity_id: gen_rpc_client::types::EntityId,
        ) -> jsonrpsee::core::RpcResult<RpcActivationId> {
            Err(jsonrpsee::types::ErrorObjectOwned::owned(
                -32601,
                "not implemented",
                None::<()>,
            ))
        }
    }

    #[tokio::test]
    async fn send_view_returns_raw_bytes_from_view_result() {
        let contract = test_component_id();
        let sender = EntityId::from_bytes([9; 32]);

        let expected_view_bytes = vec![1u8, 2, 3, 4];
        let rpc_activation_id = RpcActivationId(
            ActivationId::new(H256::from_bytes([1; 32]), EntityId::from_bytes([2; 32])).to_string(),
        );

        let service = TestRpcService {
            expected_view_bytes: expected_view_bytes.clone(),
            expected_call_args_bytes: borsh::to_vec(&()).expect("borsh encode args"),
            expected_call_func: "noop".to_string(),
            expected_call_contract: contract,
            expected_sender: sender,
            expected_first_nonce: EntityNonce::new(0),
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
        let rpc_activation_id = RpcActivationId(rpc_id.to_string());

        let args = (42u64,);
        let expected_args_bytes = borsh::to_vec(&args).expect("borsh encode args");

        let service = TestRpcService {
            expected_view_bytes: vec![],
            expected_call_args_bytes: expected_args_bytes,
            expected_call_func: "set".to_string(),
            expected_call_contract: contract,
            expected_sender: sender,
            expected_first_nonce: EntityNonce::new(0),
            rpc_activation_id: rpc_activation_id.clone(),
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
        let rpc_activation_id = RpcActivationId(
            ActivationId::new(H256::from_bytes([8; 32]), EntityId::from_bytes([9; 32])).to_string(),
        );
        let expected_contract_response = GetAbiByContractIdResponse::new(vec![]);
        let expected_contract_code_response = GetAbiByContractCodeIdResponse::new(vec![]);
        let service = TestRpcService {
            expected_view_bytes: vec![],
            expected_call_args_bytes: borsh::to_vec(&()).expect("borsh encode args"),
            expected_call_func: "noop".to_string(),
            expected_call_contract: contract,
            expected_sender: sender,
            expected_first_nonce: EntityNonce::new(0),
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
            GvmComponentIndex::Specified(VmComponentIndex::new(0)),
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
        let rpc_activation_id = RpcActivationId(
            ActivationId::new(H256::from_bytes([10; 32]), EntityId::from_bytes([11; 32]))
                .to_string(),
        );
        let contract_err_message = "abi_by_contract_id rpc failure";
        let contract_code_err_message = "abi_by_contract_code_id rpc failure";
        let service = TestRpcService {
            expected_view_bytes: vec![],
            expected_call_args_bytes: borsh::to_vec(&()).expect("borsh encode args"),
            expected_call_func: "noop".to_string(),
            expected_call_contract: contract,
            expected_sender: sender,
            expected_first_nonce: EntityNonce::new(0),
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
            GvmComponentIndex::Specified(VmComponentIndex::new(0)),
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
