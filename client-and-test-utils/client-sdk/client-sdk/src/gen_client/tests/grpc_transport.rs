use crate::GenClient;
use crate::activation_options::ActivationOptions;
use borsh::to_vec as borsh_to_vec;
use gen_rpc_client::proto::{
    ActivationId as ProtoActivationId, Amount as ProtoAmount, BlockIndex as ProtoBlockIndex,
    ComponentOwner as ProtoComponentOwner, EntityId as ProtoEntityId,
    GetAbiByContractCodeIdRequest as ProtoGetAbiByContractCodeIdRequest,
    GetAbiByContractCodeIdResponse as ProtoGetAbiByContractCodeIdResponse,
    GetAbiByContractIdRequest as ProtoGetAbiByContractIdRequest,
    GetAbiByContractIdResponse as ProtoGetAbiByContractIdResponse,
    GetAccountRequest as ProtoGetAccountRequest, GetAccountResponse as ProtoGetAccountResponse,
    GetActivationRequest as ProtoGetActivationRequest,
    GetActivationResponse as ProtoGetActivationResponse,
    GetBalanceRequest as ProtoGetBalanceRequest, GetBalanceResponse as ProtoGetBalanceResponse,
    GetBalancesRequest as ProtoGetBalancesRequest, GetBalancesResponse as ProtoGetBalancesResponse,
    GetBlockRequest as ProtoGetBlockRequest, GetBlockResponse as ProtoGetBlockResponse,
    GetComponentRequest as ProtoGetComponentRequest,
    GetComponentResponse as ProtoGetComponentResponse,
    GetContractRequest as ProtoGetContractRequest, GetContractResponse as ProtoGetContractResponse,
    GetCurrentBlockIndexRequest as ProtoGetCurrentBlockIndexRequest,
    GetCurrentBlockIndexResponse as ProtoGetCurrentBlockIndexResponse,
    GetStorageAtRequest as ProtoGetStorageAtRequest,
    GetStorageAtResponse as ProtoGetStorageAtResponse, GetTraceRequest as ProtoGetTraceRequest,
    GetTraceResponse as ProtoGetTraceResponse, GetVersionRequest as ProtoGetVersionRequest,
    GetVersionResponse as ProtoGetVersionResponse, GvmComponentId as ProtoGvmComponentId,
    SimulateActivationRequest as ProtoSimulateActivationRequest,
    SimulateActivationResponse as ProtoSimulateActivationResponse,
    SubmitActivationRequest as ProtoSubmitActivationRequest,
    SubmitActivationResponse as ProtoSubmitActivationResponse, U128 as ProtoU128,
    ViewRequest as ProtoViewRequest, ViewResponse as ProtoViewResponse,
    component_owner::Kind as ProtoComponentOwnerKind,
    gen_rpc_server::{GenRpc, GenRpcServer},
};
use std::collections::BTreeMap;
use tokio::task::JoinHandle;
use tokio_stream::wrappers::TcpListenerStream;
use tonic::{Request, Response, Status};
use vm_primitives::gvm::ComponentOwner;
use vm_primitives::{ActivationId, BlockIndex, EntityId, gvm::GvmAccount};

use rpc_types::GetBalanceRequest;

use super::fixtures::{
    TEST_CURRENT_BLOCK_INDEX, test_activation_id, test_activation_payload, test_closed_block,
    test_component_id, test_contract, test_signer,
};

const TEST_DEFAULT_BALANCE: u64 = 1000;
const TEST_CONTRACT_BALANCE: u64 = 5555;

#[derive(Clone)]
struct GrpcTestService {
    activation_id: ActivationId,
    current_block_index: u64,
    blocks_by_index: BTreeMap<u64, gen_rpc_client::types::ClosedBlock>,
}

impl GrpcTestService {
    fn new() -> Self {
        let closed_block = test_closed_block(TEST_CURRENT_BLOCK_INDEX);
        let blocks_by_index = BTreeMap::from([(closed_block.block_index.value(), closed_block)]);
        Self {
            activation_id: test_activation_id(77),
            current_block_index: TEST_CURRENT_BLOCK_INDEX,
            blocks_by_index,
        }
    }
}

#[async_trait::async_trait]
impl GenRpc for GrpcTestService {
    async fn submit_activation(
        &self,
        request: Request<ProtoSubmitActivationRequest>,
    ) -> Result<Response<ProtoSubmitActivationResponse>, Status> {
        if request.into_inner().payload.is_empty() {
            return Err(Status::invalid_argument("payload must not be empty"));
        }
        Ok(Response::new(ProtoSubmitActivationResponse {
            activation_id: Some(activation_id_to_proto(self.activation_id)),
        }))
    }

    async fn get_balance(
        &self,
        request: Request<ProtoGetBalanceRequest>,
    ) -> Result<Response<ProtoGetBalanceResponse>, Status> {
        let inner = request.into_inner();
        let balance_value: u64 = if inner.gvm_contract.is_some() {
            TEST_CONTRACT_BALANCE
        } else {
            TEST_DEFAULT_BALANCE
        };
        Ok(Response::new(ProtoGetBalanceResponse {
            balance: Some(ProtoAmount {
                value: Some(ProtoU128 {
                    lo: balance_value,
                    hi: 0,
                }),
            }),
        }))
    }

    async fn get_balances(
        &self,
        _request: Request<ProtoGetBalancesRequest>,
    ) -> Result<Response<ProtoGetBalancesResponse>, Status> {
        Err(Status::unimplemented("get_balances"))
    }

    async fn view(
        &self,
        _request: Request<ProtoViewRequest>,
    ) -> Result<Response<ProtoViewResponse>, Status> {
        Err(Status::unimplemented("view"))
    }

    async fn get_component(
        &self,
        _request: Request<ProtoGetComponentRequest>,
    ) -> Result<Response<ProtoGetComponentResponse>, Status> {
        Err(Status::unimplemented("get_component"))
    }

    async fn get_storage_at(
        &self,
        _request: Request<ProtoGetStorageAtRequest>,
    ) -> Result<Response<ProtoGetStorageAtResponse>, Status> {
        Err(Status::unimplemented("get_storage_at"))
    }

    async fn get_block(
        &self,
        request: Request<ProtoGetBlockRequest>,
    ) -> Result<Response<ProtoGetBlockResponse>, Status> {
        let proto_request = request.into_inner();
        let Some(block_index) = proto_request.block_index else {
            return Err(Status::invalid_argument("missing block_index"));
        };
        let Some(closed_block) = self.blocks_by_index.get(&block_index.value) else {
            return Err(Status::not_found(format!(
                "block {} not found in gRPC test service",
                block_index.value
            )));
        };

        Ok(Response::new(ProtoGetBlockResponse {
            block_index: Some(ProtoBlockIndex {
                value: closed_block.block_index.value(),
            }),
            order_events: Vec::new(),
        }))
    }

    async fn get_current_block_index(
        &self,
        _request: Request<ProtoGetCurrentBlockIndexRequest>,
    ) -> Result<Response<ProtoGetCurrentBlockIndexResponse>, Status> {
        Ok(Response::new(ProtoGetCurrentBlockIndexResponse {
            block_index: Some(ProtoBlockIndex {
                value: self.current_block_index,
            }),
        }))
    }

    async fn get_version(
        &self,
        _request: Request<ProtoGetVersionRequest>,
    ) -> Result<Response<ProtoGetVersionResponse>, Status> {
        Err(Status::unimplemented("get_version"))
    }

    async fn get_contract(
        &self,
        _request: Request<ProtoGetContractRequest>,
    ) -> Result<Response<ProtoGetContractResponse>, Status> {
        Err(Status::unimplemented("get_contract"))
    }

    async fn get_abi_by_contract_id(
        &self,
        _request: Request<ProtoGetAbiByContractIdRequest>,
    ) -> Result<Response<ProtoGetAbiByContractIdResponse>, Status> {
        Err(Status::unimplemented("get_abi_by_contract_id"))
    }

    async fn get_abi_by_contract_code_id(
        &self,
        _request: Request<ProtoGetAbiByContractCodeIdRequest>,
    ) -> Result<Response<ProtoGetAbiByContractCodeIdResponse>, Status> {
        Err(Status::unimplemented("get_abi_by_contract_code_id"))
    }

    async fn get_trace(
        &self,
        _request: Request<ProtoGetTraceRequest>,
    ) -> Result<Response<ProtoGetTraceResponse>, Status> {
        Err(Status::unimplemented("get_trace"))
    }

    async fn get_account(
        &self,
        request: Request<ProtoGetAccountRequest>,
    ) -> Result<Response<ProtoGetAccountResponse>, Status> {
        let inner = request.into_inner();
        let account_bytes = inner
            .account
            .ok_or_else(|| Status::invalid_argument("missing account"))?
            .value;

        let component = test_component_id();
        let component_bytes = borsh_to_vec(&component)
            .map_err(|e| Status::internal(format!("borsh serialize component id: {e}")))?;

        Ok(Response::new(ProtoGetAccountResponse {
            owner: Some(ProtoComponentOwner {
                kind: Some(ProtoComponentOwnerKind::Signer(ProtoEntityId {
                    value: account_bytes,
                })),
            }),
            components: vec![ProtoGvmComponentId {
                value: component_bytes,
            }],
        }))
    }

    async fn get_activation(
        &self,
        _request: Request<ProtoGetActivationRequest>,
    ) -> Result<Response<ProtoGetActivationResponse>, Status> {
        Err(Status::unimplemented("get_activation"))
    }

    async fn simulate_activation(
        &self,
        _request: Request<ProtoSimulateActivationRequest>,
    ) -> Result<Response<ProtoSimulateActivationResponse>, Status> {
        Err(Status::unimplemented("simulate_activation"))
    }
}

struct RunningGrpcServer {
    url: String,
    join_handle: JoinHandle<()>,
}

impl Drop for RunningGrpcServer {
    fn drop(&mut self) {
        self.join_handle.abort();
    }
}

async fn start_grpc_test_server(service: GrpcTestService) -> RunningGrpcServer {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind gRPC test listener");
    let address = listener.local_addr().expect("read local addr");
    let join_handle = tokio::spawn(async move {
        let _server_result = tonic::transport::Server::builder()
            .add_service(GenRpcServer::new(service))
            .serve_with_incoming(TcpListenerStream::new(listener))
            .await;
    });

    RunningGrpcServer {
        url: format!("http://{address}"),
        join_handle,
    }
}

#[tokio::test]
async fn new_grpc_submit_activation_returns_id() {
    let server = start_grpc_test_server(GrpcTestService::new()).await;
    let client = GenClient::new_grpc(&server.url).expect("build gRPC client");
    let payload = test_activation_payload(test_component_id());
    let signer = test_signer(12);
    let options = ActivationOptions::builder()
        .valid_until_block(BlockIndex::new(321))
        .build();
    let signable_activation = client
        .build_signable_activation_with_options(signer.public_key(), &payload, &options)
        .await
        .expect("build signable activation");
    let activation = signer.sign(&signable_activation).expect("sign activation");

    let result = client
        .submit_activation(&activation)
        .await
        .expect("submit_activation should succeed");

    assert_eq!(result, test_activation_id(77));
}

#[tokio::test]
async fn new_grpc_get_current_block_index_returns_response() {
    let server = start_grpc_test_server(GrpcTestService::new()).await;
    let client = GenClient::new_grpc(&server.url).expect("build gRPC client");

    let result = client
        .get_current_block_index()
        .await
        .expect("get_current_block_index should succeed");

    assert_eq!(result.block_index(), &TEST_CURRENT_BLOCK_INDEX.into());
}

#[tokio::test]
async fn new_grpc_get_block_returns_closed_block() {
    let server = start_grpc_test_server(GrpcTestService::new()).await;
    let client = GenClient::new_grpc(&server.url).expect("build gRPC client");

    let result = client
        .get_block(TEST_CURRENT_BLOCK_INDEX)
        .await
        .expect("get_block should succeed");

    assert_eq!(result, test_closed_block(TEST_CURRENT_BLOCK_INDEX));
}

#[tokio::test]
async fn new_grpc_get_account_reaches_grpc_transport() {
    let server = start_grpc_test_server(GrpcTestService::new()).await;
    let client = GenClient::new_grpc(&server.url).expect("build gRPC client");

    let query_entity = EntityId::from_u64(1);
    let response = client
        .get_account(GvmAccount::new(query_entity))
        .await
        .expect("get_account should succeed");

    assert_eq!(
        response.owner,
        ComponentOwner::signer(query_entity),
        "owner should be the queried entity as a signer"
    );
    assert_eq!(
        response.components,
        vec![test_component_id()],
        "components should contain the test component id"
    );
}

#[tokio::test]
async fn new_grpc_get_balance_default_returns_amount() {
    let server = start_grpc_test_server(GrpcTestService::new()).await;
    let client = GenClient::new_grpc(&server.url).expect("build gRPC client");

    let account = GvmAccount::new(EntityId::from_u64(1));
    let balance = client
        .get_balance(account)
        .await
        .expect("get_balance should succeed");

    assert_eq!(
        u128::from(balance),
        u128::from(TEST_DEFAULT_BALANCE),
        "default get_balance should return the default balance"
    );
}

#[tokio::test]
async fn new_grpc_get_balance_with_contract_override_returns_amount() {
    let server = start_grpc_test_server(GrpcTestService::new()).await;
    let client = GenClient::new_grpc(&server.url).expect("build gRPC client");

    let account = GvmAccount::new(EntityId::from_u64(1));
    let request = GetBalanceRequest::with_contract(account, test_contract());
    let balance = client
        .get_balance_with_request(request)
        .await
        .expect("get_balance_with_request should succeed");

    assert_eq!(
        u128::from(balance),
        u128::from(TEST_CONTRACT_BALANCE),
        "get_balance with contract override should return the contract-specific balance"
    );
}

fn activation_id_to_proto(value: ActivationId) -> ProtoActivationId {
    ProtoActivationId {
        value: value.to_array().to_vec(),
    }
}
