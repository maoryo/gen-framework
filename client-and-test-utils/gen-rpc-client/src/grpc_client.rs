//! gRPC client for the validator **public** and **internal** RPC surfaces.
//!
//! # Public vs internal validator APIs
//!
//! The validator exposes two logical APIs on the same listener (multiplexed with JSON-RPC):
//!
//! | Surface | JSON-RPC namespace | gRPC service | Typical callers |
//! |---------|-------------------|--------------|-----------------|
//! | **Public** | `gen_*` | [`GenRpc`](crate::proto::gen_rpc_client::GenRpcClient) | Wallets, SDK, GVM/GTF contract flows |
//! | **Internal** | `gen_internal_*` | [`InternalGenRpc`](crate::proto::internal_gen_rpc_client::InternalGenRpcClient) | Gen-owned infra/tools only (GCI, genesis, load tests); not a public release surface |
//!
//! - **Public** methods expect canonical **wire** activations (`gen_rpc_wire` types) for
//!   `submit_activation`, `view`, `simulate_activation`, and the read/query endpoints.
//! - **Internal** methods are intentionally for Gen-internal usage only and are not part of the
//!   external/public API contract.
//!
//! On JSON-RPC, a single [`crate::HttpClient`] implements both [`crate::GenRpcApiClient`] and
//! `gen_rpc::InternalGenRpcApiClient` (different namespaces, one HTTP connection).
//!
//! On gRPC, protobuf defines two services, so this module holds **two** tonic clients on one
//! shared [`Channel`].
//!
//! # Field naming: `public_rpc` vs `internal_rpc`
//!
//! These names mean different things and should not be conflated:
//!
//! - **`public_rpc`**: tonic stub for the **public** `GenRpc` service held inside [`GrpcClient`].
//! - **`internal_rpc`**: tonic stub for the **internal** `InternalGenRpc` service
//!   (`internal_submit_activation`, `gci_get_balance`, `internal_view`).
//!
//! Public RPC methods on [`GrpcClient`] delegate to `public_rpc`; internal-only methods delegate
//! to `internal_rpc`.

use std::collections::BTreeMap;
use std::time::Duration;

use borsh::{from_slice as borsh_from_slice, to_vec as borsh_to_vec};
use chrono::{DateTime, SecondsFormat, Utc};
use gen_contract_metadata::abi::Abi;
use prost_types::Timestamp;
use rpc_types::{
    GetAbiByContractCodeIdRequest, GetAbiByContractCodeIdResponse, GetAbiByContractIdRequest,
    GetAbiByContractIdResponse, GetAccountRequest, GetAccountResponse, GetActivationRequest,
    GetBalanceRequest, GetBalancesRequest, GetBalancesResponse, GetBlockRequest,
    GetComponentRequest, GetComponentResponse, GetContractRequest, GetContractResponse,
    GetCurrentBlockIndexRequest, GetCurrentBlockIndexResponse, GetStorageAtRequest,
    GetTraceRequest, GetVersionRequest, GetVersionResponse, SimulateActivationRequest,
    SubmitActivationRequest, ViewRequest,
};
use tonic::Status;
use tonic::transport::{Channel, Endpoint};
use vm_primitives::gvm::{
    ComponentOwner, GvmAccount, GvmComponentId, GvmContract, GvmContractCodeId,
};
use vm_primitives::{ActivationId, ComponentId, EntityId, H256 as StorageKey, TransactionId};

use crate::client::ClientConfig;
use crate::errors::GenJsonRpcError;
use crate::errors::ProtoDecodeError;
use crate::proto::{
    AbiJson as ProtoAbiJson, ActivationEnd as ProtoActivationEnd,
    ActivationId as ProtoActivationId, ActivationInfo as ProtoActivationInfo,
    ActivationStart as ProtoActivationStart, ActivationStatus as ProtoActivationStatus,
    Amount as ProtoAmount, BlockIndex as ProtoBlockIndex, BlockOrderEvent as ProtoBlockOrderEvent,
    BlockOrderEventKind as ProtoBlockOrderEventKind, ComponentId as ProtoComponentId,
    ComponentOwner as ProtoComponentOwner, ContractDetails as ProtoContractDetails,
    EntityId as ProtoEntityId, Event as ProtoEvent, ExecutionOutcome as ProtoExecutionOutcome,
    FailureOutcome as ProtoFailureOutcome, GciGetBalanceRequest as ProtoGciGetBalanceRequest,
    GciGetBalanceResponse as ProtoGciGetBalanceResponse,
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
    GetVersionResponse as ProtoGetVersionResponse, GvmAccount as ProtoGvmAccount,
    GvmComponentId as ProtoGvmComponentId, GvmContract as ProtoGvmContract,
    GvmContractCodeId as ProtoGvmContractCodeId,
    InternalSubmitActivationRequest as ProtoInternalSubmitActivationRequest,
    InternalSubmitActivationResponse as ProtoInternalSubmitActivationResponse,
    LamportTimestamp as ProtoLamportTimestamp, OperationResult as ProtoOperationResult,
    SimulateActivationRequest as ProtoSimulateActivationRequest,
    SimulateActivationResponse as ProtoSimulateActivationResponse,
    SimulationActivationResult as ProtoSimulationActivationResult,
    StorageChange as ProtoStorageChange, StorageKey as ProtoStorageKey,
    SubmitActivationRequest as ProtoSubmitActivationRequest,
    SubmitActivationResponse as ProtoSubmitActivationResponse, TraceId as ProtoTraceId,
    U128 as ProtoU128, ViewRequest as ProtoViewRequest, ViewResponse as ProtoViewResponse,
    block_order_event_kind, component_owner::Kind as ProtoComponentOwnerKind, execution_outcome,
    gen_rpc_client::GenRpcClient, internal_gen_rpc_client::InternalGenRpcClient,
};
use crate::types::{
    ActivationInfo, BlockOrderEvent, BlockOrderEventKind, ClosedBlock, Event, ExecutionOutcome,
    GetActivationResponse, GetTraceResponse, LamportTimestamp, OperationResult,
    SimulateActivationResponse, SimulationActivationResult, StorageChange, TraceInfo, ViewResult,
};

type ProtoDecodeResult<T> = Result<T, ProtoDecodeError>;

/// Validator gRPC client combining public [`GenRpc`] and internal [`InternalGenRpc`] stubs.
///
/// Both stubs share one lazily connected [`Channel`] to the validator URL configured in
/// [`ClientConfig`]. See the [module-level documentation](self) for how **public** vs
/// **internal** APIs differ and why this struct has both a `public_rpc` and an `internal_rpc`
/// field.
#[derive(Clone)]
pub struct GrpcClient {
    /// Tonic client for the public `GenRpc` service (`submit_activation`, `get_balance`, …).
    public_rpc: GenRpcClient<Channel>,
    /// Tonic client for the internal `InternalGenRpc` service (`internal_submit_activation`,
    /// `gci_get_balance`, `internal_view`).
    internal_rpc: InternalGenRpcClient<Channel>,
}

pub fn new_grpc_client(config: ClientConfig) -> Result<GrpcClient, GenJsonRpcError> {
    GrpcClient::new(config)
}

fn grpc_client_api_parity_guard() {
    // Compile-time method surface guard: if a gRPC-facing RPC method is removed
    // from GrpcClient, this function stops compiling.
    let _ = GrpcClient::submit_activation;
    let _ = GrpcClient::view;
    let _ = GrpcClient::get_balance;
    let _ = GrpcClient::get_balances;
    let _ = GrpcClient::get_component;
    let _ = GrpcClient::get_storage_at;
    let _ = GrpcClient::get_block;
    let _ = GrpcClient::get_current_block_index;
    let _ = GrpcClient::get_version;
    let _ = GrpcClient::get_contract;
    let _ = GrpcClient::get_abi_by_contract_id;
    let _ = GrpcClient::get_abi_by_contract_code_id;
    let _ = GrpcClient::get_trace;
    let _ = GrpcClient::get_account;
    let _ = GrpcClient::get_activation;
    let _ = GrpcClient::simulate_activation;
}

const _: fn() = grpc_client_api_parity_guard;

impl GrpcClient {
    // tonic-generated stubs require `&mut self` for RPC calls. This wrapper
    // exposes `&self` methods, so each RPC clones the lightweight tonic client
    // handle (`self.public_rpc` / `self.internal_rpc`) before invoking request methods.
    pub fn new(config: ClientConfig) -> Result<Self, GenJsonRpcError> {
        let endpoint = Endpoint::from_shared(config.server_url().to_owned())
            .map_err(|error| GenJsonRpcError::GrpcClient(error.to_string()))?
            .timeout(Duration::from_secs(config.request_timeout_secs()))
            .connect_timeout(Duration::from_secs(config.request_timeout_secs()))
            .http2_keep_alive_interval(Duration::from_secs(
                config.grpc_http2_keep_alive_interval_secs(),
            ))
            .keep_alive_timeout(Duration::from_secs(config.grpc_keep_alive_timeout_secs()))
            .keep_alive_while_idle(config.grpc_keep_alive_while_idle());
        let channel = endpoint.connect_lazy();
        let public_rpc = GenRpcClient::new(channel.clone())
            .max_decoding_message_size(config.max_response_size() as usize)
            .max_encoding_message_size(config.max_request_size() as usize);
        let internal_rpc = InternalGenRpcClient::new(channel)
            .max_decoding_message_size(config.max_response_size() as usize)
            .max_encoding_message_size(config.max_request_size() as usize);
        Ok(Self {
            public_rpc,
            internal_rpc,
        })
    }

    pub async fn internal_submit_activation(
        &self,
        payload: rpc_types::Base64Bytes,
    ) -> Result<ActivationId, Box<Status>> {
        let mut client = self.internal_rpc.clone();
        let rpc_response: tonic::Response<ProtoInternalSubmitActivationResponse> = client
            .internal_submit_activation(ProtoInternalSubmitActivationRequest {
                payload: payload.into_bytes().to_vec(),
            })
            .await?;
        let proto_response = rpc_response.into_inner();
        let activation_id = required_field(proto_response.activation_id, "activation_id")?;
        Ok(activation_id_from_proto(activation_id)?)
    }

    pub async fn gci_get_balance(
        &self,
        entity_id: EntityId,
    ) -> Result<rpc_types::Amount, Box<Status>> {
        let mut client = self.internal_rpc.clone();
        let rpc_response: tonic::Response<ProtoGciGetBalanceResponse> = client
            .gci_get_balance(ProtoGciGetBalanceRequest {
                entity_id: Some(entity_id_to_proto(entity_id)),
            })
            .await?;
        let proto_response = rpc_response.into_inner();
        let amount = required_field(proto_response.amount, "amount")?;
        Ok(amount_from_proto(amount)?)
    }

    pub async fn submit_activation(
        &self,
        request: SubmitActivationRequest,
    ) -> Result<ActivationId, Box<Status>> {
        let mut client = self.public_rpc.clone();
        let rpc_response: tonic::Response<ProtoSubmitActivationResponse> = client
            .submit_activation(ProtoSubmitActivationRequest {
                payload: request.into_payload().into_bytes().to_vec(),
            })
            .await?;
        let proto_response = rpc_response.into_inner();
        let activation_id = required_field(proto_response.activation_id, "activation_id")?;
        Ok(activation_id_from_proto(activation_id)?)
    }

    pub async fn view(&self, request: ViewRequest) -> Result<ViewResult, Box<Status>> {
        let mut client = self.public_rpc.clone();
        let rpc_response: tonic::Response<ProtoViewResponse> = client
            .view(ProtoViewRequest {
                payload: request.into_payload().into_bytes().to_vec(),
            })
            .await?;
        let proto_response = rpc_response.into_inner();
        let result = required_field(proto_response.result, "result")?;
        Ok(ViewResult::from(rpc_types::Base64Bytes::from(result.bytes)))
    }

    pub async fn get_balance(
        &self,
        request: GetBalanceRequest,
    ) -> Result<rpc_types::Amount, Box<Status>> {
        let mut client = self.public_rpc.clone();
        let rpc_response: tonic::Response<ProtoGetBalanceResponse> = client
            .get_balance(get_balance_request_to_proto(request))
            .await?;
        let proto_response = rpc_response.into_inner();
        let balance = required_field(proto_response.balance, "balance")?;
        Ok(amount_from_proto(balance)?)
    }

    pub async fn get_balances(
        &self,
        request: GetBalancesRequest,
    ) -> Result<GetBalancesResponse, Box<Status>> {
        let mut client = self.public_rpc.clone();
        let rpc_response: tonic::Response<ProtoGetBalancesResponse> = client
            .get_balances(ProtoGetBalancesRequest {
                account: Some(gvm_account_to_proto(request.account())),
            })
            .await?;
        Ok(get_balances_response_from_proto(rpc_response.into_inner())?)
    }

    pub async fn get_component(
        &self,
        request: GetComponentRequest,
    ) -> Result<GetComponentResponse, Box<Status>> {
        let mut client = self.public_rpc.clone();
        let rpc_response: tonic::Response<ProtoGetComponentResponse> = client
            .get_component(ProtoGetComponentRequest {
                component_id: Some(gvm_component_id_to_proto(*request.component_id())?),
            })
            .await?;
        Ok(get_component_response_from_proto(
            rpc_response.into_inner(),
        )?)
    }

    pub async fn get_storage_at(
        &self,
        request: GetStorageAtRequest,
    ) -> Result<Option<rpc_types::Base64Bytes>, Box<Status>> {
        let mut client = self.public_rpc.clone();
        let rpc_response: tonic::Response<ProtoGetStorageAtResponse> = client
            .get_storage_at(ProtoGetStorageAtRequest {
                component_id: Some(component_id_to_proto(request.component_id().clone())),
                key: Some(storage_key_to_proto(*request.key())),
            })
            .await?;
        Ok(rpc_response
            .into_inner()
            .value
            .map(rpc_types::Base64Bytes::from))
    }

    pub async fn get_current_block_index(
        &self,
        _request: GetCurrentBlockIndexRequest,
    ) -> Result<GetCurrentBlockIndexResponse, Box<Status>> {
        let mut client = self.public_rpc.clone();
        let rpc_response: tonic::Response<ProtoGetCurrentBlockIndexResponse> = client
            .get_current_block_index(ProtoGetCurrentBlockIndexRequest {})
            .await?;
        let proto_response = rpc_response.into_inner();
        let block_index =
            block_index_from_proto(required_field(proto_response.block_index, "block_index")?);
        Ok(GetCurrentBlockIndexResponse::new(block_index))
    }

    pub async fn get_block(&self, request: GetBlockRequest) -> Result<ClosedBlock, Box<Status>> {
        let mut client = self.public_rpc.clone();
        let rpc_response: tonic::Response<ProtoGetBlockResponse> = client
            .get_block(get_block_request_to_proto(request))
            .await?;
        Ok(closed_block_from_proto(rpc_response.into_inner())?)
    }

    pub async fn get_version(
        &self,
        _request: GetVersionRequest,
    ) -> Result<GetVersionResponse, Box<Status>> {
        let mut client = self.public_rpc.clone();
        let rpc_response: tonic::Response<ProtoGetVersionResponse> =
            client.get_version(ProtoGetVersionRequest {}).await?;
        let proto_response = rpc_response.into_inner();
        Ok(GetVersionResponse::new(
            proto_response.release_version,
            proto_response.rpc_protocol_version,
        ))
    }

    pub async fn get_contract(
        &self,
        request: GetContractRequest,
    ) -> Result<GetContractResponse, Box<Status>> {
        let mut client = self.public_rpc.clone();
        let rpc_response: tonic::Response<ProtoGetContractResponse> = client
            .get_contract(ProtoGetContractRequest {
                contract: Some(gvm_contract_to_proto(*request.contract())),
            })
            .await?;
        Ok(get_contract_response_from_proto(rpc_response.into_inner())?)
    }

    pub async fn get_abi_by_contract_id(
        &self,
        request: GetAbiByContractIdRequest,
    ) -> Result<GetAbiByContractIdResponse, Box<Status>> {
        let mut client = self.public_rpc.clone();
        let rpc_response: tonic::Response<ProtoGetAbiByContractIdResponse> = client
            .get_abi_by_contract_id(ProtoGetAbiByContractIdRequest {
                contract: Some(gvm_contract_to_proto(*request.contract())),
            })
            .await?;
        let response = rpc_response.into_inner();
        let mut abis = Vec::with_capacity(response.abis.len());
        for abi in response.abis {
            abis.push(abi_from_proto(abi)?);
        }
        Ok(GetAbiByContractIdResponse::new(abis))
    }

    pub async fn get_abi_by_contract_code_id(
        &self,
        request: GetAbiByContractCodeIdRequest,
    ) -> Result<GetAbiByContractCodeIdResponse, Box<Status>> {
        let mut client = self.public_rpc.clone();
        let rpc_response: tonic::Response<ProtoGetAbiByContractCodeIdResponse> = client
            .get_abi_by_contract_code_id(ProtoGetAbiByContractCodeIdRequest {
                contract_code_id: Some(gvm_contract_code_id_to_proto(*request.contract_code_id())?),
            })
            .await?;
        let response = rpc_response.into_inner();
        let mut abis = Vec::with_capacity(response.abis.len());
        for abi in response.abis {
            abis.push(abi_from_proto(abi)?);
        }
        Ok(GetAbiByContractCodeIdResponse::new(abis))
    }

    pub async fn get_trace(
        &self,
        request: GetTraceRequest,
    ) -> Result<GetTraceResponse, Box<Status>> {
        let mut client = self.public_rpc.clone();
        let rpc_response: tonic::Response<ProtoGetTraceResponse> = client
            .get_trace(ProtoGetTraceRequest {
                trace_id: Some(trace_id_to_proto(request.trace_id())),
            })
            .await?;
        let response = rpc_response.into_inner();
        let mut activations = Vec::with_capacity(response.activations.len());
        for activation in response.activations {
            activations.push(activation_id_from_proto(activation)?);
        }
        Ok(GetTraceResponse::from(TraceInfo::new(activations)))
    }

    pub async fn get_account(
        &self,
        request: GetAccountRequest,
    ) -> Result<GetAccountResponse, Box<Status>> {
        let mut client = self.public_rpc.clone();
        let rpc_response: tonic::Response<ProtoGetAccountResponse> = client
            .get_account(ProtoGetAccountRequest {
                account: Some(gvm_account_to_proto(request.account())),
            })
            .await?;
        let response = rpc_response.into_inner();
        let owner = component_owner_from_proto(required_field(response.owner, "owner")?)?;
        let mut components = Vec::with_capacity(response.components.len());
        for component in response.components {
            components.push(gvm_component_id_from_proto(component)?);
        }
        Ok(GetAccountResponse::new(owner, components))
    }

    pub async fn get_activation(
        &self,
        request: GetActivationRequest,
    ) -> Result<GetActivationResponse, Box<Status>> {
        let mut client = self.public_rpc.clone();
        let rpc_response: tonic::Response<ProtoGetActivationResponse> = client
            .get_activation(ProtoGetActivationRequest {
                activation_id: Some(activation_id_to_proto(request.activation_id())),
            })
            .await?;
        let response = rpc_response.into_inner();
        let activation =
            activation_info_from_proto(required_field(response.activation, "activation")?)?;
        Ok(GetActivationResponse::new(activation))
    }

    pub async fn simulate_activation(
        &self,
        request: SimulateActivationRequest,
    ) -> Result<SimulateActivationResponse, Box<Status>> {
        let block_index = request.block_index().copied();
        let payload = request.into_payload().into_bytes().to_vec();
        let mut client = self.public_rpc.clone();
        let rpc_response: tonic::Response<ProtoSimulateActivationResponse> = client
            .simulate_activation(ProtoSimulateActivationRequest {
                payload,
                block_index: block_index.map(block_index_to_proto),
            })
            .await?;
        Ok(simulate_activation_response_from_proto(
            rpc_response.into_inner(),
        )?)
    }
}

fn get_block_request_to_proto(request: GetBlockRequest) -> ProtoGetBlockRequest {
    ProtoGetBlockRequest {
        block_index: Some(block_index_to_proto(*request.block_index())),
    }
}

fn get_balance_request_to_proto(request: GetBalanceRequest) -> ProtoGetBalanceRequest {
    ProtoGetBalanceRequest {
        account: Some(gvm_account_to_proto(request.account())),
        gvm_contract: request.gvm_contract().map(gvm_contract_to_proto),
    }
}

fn closed_block_from_proto(
    value: crate::proto::GetBlockResponse,
) -> ProtoDecodeResult<ClosedBlock> {
    let block_index = block_index_from_proto(required_field(value.block_index, "block_index")?);
    let order_events = value
        .order_events
        .into_iter()
        .map(block_order_event_from_proto)
        .collect::<Result<Vec<_>, _>>()?;

    Ok(ClosedBlock::builder()
        .block_index(block_index)
        .order_events(order_events)
        .build())
}

fn block_order_event_from_proto(value: ProtoBlockOrderEvent) -> ProtoDecodeResult<BlockOrderEvent> {
    let activation_id =
        activation_id_from_proto(required_field(value.activation_id, "activation_id")?)?;
    let entity = entity_id_from_proto(required_field(value.entity, "entity")?)?;
    let timestamp = lamport_timestamp_from_proto(required_field(value.timestamp, "timestamp")?);
    let kind = block_order_event_kind_from_proto(required_field(value.kind, "kind")?)?;

    Ok(BlockOrderEvent::builder()
        .activation_id(activation_id)
        .entity(entity)
        .timestamp(timestamp)
        .kind(kind)
        .build())
}

fn block_order_event_kind_from_proto(
    value: ProtoBlockOrderEventKind,
) -> ProtoDecodeResult<BlockOrderEventKind> {
    match required_field(value.kind, "kind")? {
        block_order_event_kind::Kind::ActivationStart(start) => Ok(
            BlockOrderEventKind::ActivationStart(activation_start_from_proto(start)),
        ),
        block_order_event_kind::Kind::ActivationEnd(end) => Ok(BlockOrderEventKind::ActivationEnd(
            activation_end_from_proto(end)?,
        )),
    }
}

fn activation_start_from_proto(value: ProtoActivationStart) -> crate::types::ActivationStart {
    crate::types::ActivationStart::builder()
        .entity_sequence_number(value.entity_sequence_number.into())
        .activation(value.activation.into())
        .build()
}

fn activation_end_from_proto(
    value: ProtoActivationEnd,
) -> ProtoDecodeResult<crate::types::ActivationEnd> {
    let outcome = execution_outcome_from_proto(required_field(value.outcome, "outcome")?)?;
    let root_changes = value
        .root_changes
        .into_iter()
        .map(storage_change_from_proto)
        .collect::<Result<Vec<_>, _>>()?;
    let operation_results = value
        .operation_results
        .into_iter()
        .map(operation_result_from_proto)
        .collect::<Result<Vec<_>, _>>()?;

    Ok(crate::types::ActivationEnd::builder()
        .outcome(outcome)
        .root_changes(root_changes)
        .operation_results(operation_results)
        .build())
}

fn get_balances_response_from_proto(
    value: ProtoGetBalancesResponse,
) -> ProtoDecodeResult<GetBalancesResponse> {
    let mut balances = BTreeMap::new();
    for entry in value.balances {
        let contract =
            gvm_contract_from_proto(required_field(entry.contract, "balances.contract")?)?;
        let balance = amount_from_proto(required_field(entry.balance, "balances.balance")?)?;
        balances.insert(contract, balance);
    }
    Ok(GetBalancesResponse::new(balances))
}

fn get_component_response_from_proto(
    value: ProtoGetComponentResponse,
) -> ProtoDecodeResult<GetComponentResponse> {
    let abi = abi_from_proto(required_field(value.abi, "abi")?)?;
    let component_id =
        gvm_component_id_from_proto(required_field(value.component_id, "component_id")?)?;
    let owner = component_owner_from_proto(required_field(value.owner, "owner")?)?;
    Ok(GetComponentResponse::new(abi, component_id, owner))
}

fn get_contract_response_from_proto(
    value: ProtoGetContractResponse,
) -> ProtoDecodeResult<GetContractResponse> {
    let mut abis = Vec::with_capacity(value.abis.len());
    for abi in value.abis {
        abis.push(abi_from_proto(abi)?);
    }
    let details = contract_details_from_proto(required_field(value.details, "details")?)?;
    Ok(GetContractResponse::new(abis, details))
}

fn contract_details_from_proto(
    value: ProtoContractDetails,
) -> ProtoDecodeResult<rpc_types::ContractDetails> {
    let contract_code_id = gvm_contract_code_id_from_proto(required_field(
        value.contract_code_id,
        "contract_code_id",
    )?)?;
    let owner = component_owner_from_proto(required_field(value.owner, "owner")?)?;
    Ok(rpc_types::ContractDetails::new(contract_code_id, owner))
}

fn activation_info_from_proto(value: ProtoActivationInfo) -> ProtoDecodeResult<ActivationInfo> {
    let from = entity_id_from_proto(required_field(value.from, "from")?)?;
    let to = entity_id_from_proto(required_field(value.to, "to")?)?;
    let gas_used = consumed_gas_from_proto(required_field(value.gas_used, "gas_used")?)?;
    let parent_activation = value
        .parent_activation
        .map(activation_id_from_proto)
        .transpose()?;
    let continuations = value
        .continuations
        .into_iter()
        .map(activation_id_from_proto)
        .collect::<Result<Vec<_>, _>>()?;
    let start_block = block_index_from_proto(required_field(value.start_block, "start_block")?);
    let end_block = block_index_from_proto(required_field(value.end_block, "end_block")?);
    let status = activation_status_from_proto(value.status)?;
    let activation: serde_json::Value = serde_json::from_str(&value.activation_json)
        .map_err(|error| invalid_data(format!("invalid activation json from server: {error}")))?;
    let events = value
        .events
        .into_iter()
        .map(event_from_proto)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(ActivationInfo::builder()
        .from(from)
        .to(to)
        .gas_used(gas_used)
        .maybe_parent_activation(parent_activation)
        .continuations(continuations)
        .start_block(start_block)
        .end_block(end_block)
        .status(status)
        .activation(activation)
        .activation_type(value.activation_type)
        .events(events)
        .build())
}

fn consumed_gas_from_proto(
    value: crate::proto::ConsumedGas,
) -> ProtoDecodeResult<crate::types::ConsumedGas> {
    Ok(crate::types::ConsumedGas::from_gas(
        gas_from_proto(required_field(value.cpu, "gas_used.cpu")?),
        gas_from_proto(required_field(value.storage_io, "gas_used.storage_io")?),
        gas_from_proto(required_field(value.network, "gas_used.network")?),
    ))
}

fn gas_from_proto(value: crate::proto::Gas) -> crate::types::Gas {
    crate::types::Gas::from(u128::from(value.value))
}

fn simulate_activation_response_from_proto(
    value: ProtoSimulateActivationResponse,
) -> ProtoDecodeResult<SimulateActivationResponse> {
    let activation_results = value
        .activation_results
        .into_iter()
        .map(simulation_activation_result_from_proto)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(SimulateActivationResponse::builder()
        .activation_results(activation_results)
        .build())
}

fn simulation_activation_result_from_proto(
    value: ProtoSimulationActivationResult,
) -> ProtoDecodeResult<SimulationActivationResult> {
    Ok(SimulationActivationResult::builder()
        .activation_id(activation_id_from_proto(required_field(
            value.activation_id,
            "activation_results.activation_id",
        )?)?)
        .entity_id(entity_id_from_proto(required_field(
            value.entity_id,
            "activation_results.entity_id",
        )?)?)
        .outcome(execution_outcome_from_proto(required_field(
            value.outcome,
            "activation_results.outcome",
        )?)?)
        .operation_results(
            value
                .operation_results
                .into_iter()
                .map(operation_result_from_proto)
                .collect::<Result<Vec<_>, _>>()?,
        )
        .activation(rpc_types::Base64Bytes::from(value.activation))
        .build())
}

fn operation_result_from_proto(value: ProtoOperationResult) -> ProtoDecodeResult<OperationResult> {
    let target_component =
        component_id_from_proto(required_field(value.target_component, "target_component")?)?;
    let continuations = value
        .continuations
        .into_iter()
        .map(activation_id_from_proto)
        .collect::<Result<Vec<_>, _>>()?;
    let events = value
        .events
        .into_iter()
        .map(event_from_proto)
        .collect::<Result<Vec<_>, _>>()?;
    let changes = value
        .changes
        .into_iter()
        .map(storage_change_from_proto)
        .collect::<Result<Vec<_>, _>>()?;

    Ok(OperationResult::builder()
        .target_component(target_component)
        .continuations(continuations)
        .events(events)
        .changes(changes)
        .build())
}

fn event_from_proto(value: ProtoEvent) -> ProtoDecodeResult<Event> {
    let timestamp = timestamp_to_rfc3339(required_field(value.timestamp, "timestamp")?)?;

    Ok(Event::builder()
        .version(
            u16::try_from(value.version).map_err(|_| invalid_data("event.version exceeds u16"))?,
        )
        .event_type(value.event_type)
        .timestamp(timestamp)
        .event_name(value.event_name)
        .operation_index(value.operation_index)
        .payload(value.payload.into())
        .build())
}

fn timestamp_to_rfc3339(value: Timestamp) -> ProtoDecodeResult<String> {
    let system_time = std::time::SystemTime::try_from(value)
        .map_err(|error| invalid_data(format!("invalid timestamp from server: {error}")))?;
    Ok(DateTime::<Utc>::from(system_time).to_rfc3339_opts(SecondsFormat::AutoSi, true))
}

fn storage_change_from_proto(value: ProtoStorageChange) -> ProtoDecodeResult<StorageChange> {
    let key = storage_key_from_proto(required_field(value.key, "key")?)?;
    Ok(StorageChange::builder()
        .key(key)
        .value(value.value.into())
        .build())
}

fn execution_outcome_from_proto(
    value: ProtoExecutionOutcome,
) -> ProtoDecodeResult<ExecutionOutcome> {
    match required_field(value.kind, "kind")? {
        execution_outcome::Kind::Success(()) => Ok(ExecutionOutcome::Success),
        execution_outcome::Kind::Failure(ProtoFailureOutcome { message }) => {
            Ok(ExecutionOutcome::Failure { message })
        }
    }
}

fn activation_id_from_proto(value: ProtoActivationId) -> ProtoDecodeResult<ActivationId> {
    let bytes = fixed_len_array::<64>(value.value, "activation_id")?;
    let hash = vm_primitives::H256::from_bytes(
        bytes[..32]
            .try_into()
            .map_err(|_| invalid_data("invalid fixed-length bytes from server"))?,
    );
    let entity = EntityId::from_bytes(
        bytes[32..64]
            .try_into()
            .map_err(|_| invalid_data("invalid fixed-length bytes from server"))?,
    );
    Ok(ActivationId::new(hash, entity))
}

fn trace_id_to_proto(value: TransactionId) -> ProtoTraceId {
    ProtoTraceId {
        value: value.to_array().to_vec(),
    }
}

fn activation_id_to_proto(value: ActivationId) -> ProtoActivationId {
    ProtoActivationId {
        value: value.to_array().to_vec(),
    }
}

fn entity_id_from_proto(value: ProtoEntityId) -> ProtoDecodeResult<EntityId> {
    let bytes = fixed_len_array::<32>(value.value, "entity_id")?;
    Ok(EntityId::from_bytes(bytes))
}

fn gvm_account_to_proto(value: GvmAccount) -> ProtoGvmAccount {
    ProtoGvmAccount {
        value: value.entity_id().to_array().to_vec(),
    }
}

fn storage_key_from_proto(value: crate::proto::StorageKey) -> ProtoDecodeResult<StorageKey> {
    let bytes = fixed_len_array::<32>(value.value, "storage_key")?;
    Ok(StorageKey::from_bytes(bytes))
}

fn storage_key_to_proto(value: StorageKey) -> ProtoStorageKey {
    ProtoStorageKey {
        value: value.to_array().to_vec(),
    }
}

fn component_id_from_proto(value: ProtoComponentId) -> ProtoDecodeResult<ComponentId> {
    ComponentId::try_from_serialized_bytes(&value.value)
        .map_err(|error| invalid_data(format!("invalid component_id bytes from server: {error}")))
}

fn component_id_to_proto(value: ComponentId) -> ProtoComponentId {
    ProtoComponentId {
        value: value.to_serialized_bytes().to_vec(),
    }
}

fn gvm_component_id_to_proto(value: GvmComponentId) -> ProtoDecodeResult<ProtoGvmComponentId> {
    let bytes = borsh_to_vec(&value)
        .map_err(|error| invalid_data(format!("failed to serialize gvm component id: {error}")))?;
    Ok(ProtoGvmComponentId { value: bytes })
}

fn gvm_component_id_from_proto(value: ProtoGvmComponentId) -> ProtoDecodeResult<GvmComponentId> {
    borsh_from_slice::<GvmComponentId>(&value.value)
        .map_err(|error| invalid_data(format!("invalid gvm component id bytes: {error}")))
}

fn gvm_contract_to_proto(value: GvmContract) -> ProtoGvmContract {
    ProtoGvmContract {
        value: value.to_serialized_bytes().to_vec(),
    }
}

fn gvm_contract_from_proto(value: ProtoGvmContract) -> ProtoDecodeResult<GvmContract> {
    GvmContract::try_from_serialized_bytes(&value.value)
        .map_err(|error| invalid_data(format!("invalid gvm contract bytes: {error}")))
}

fn gvm_contract_code_id_to_proto(
    value: GvmContractCodeId,
) -> ProtoDecodeResult<ProtoGvmContractCodeId> {
    let bytes = borsh_to_vec(&value).map_err(|error| {
        invalid_data(format!("failed to serialize gvm contract code id: {error}"))
    })?;
    Ok(ProtoGvmContractCodeId { value: bytes })
}

fn gvm_contract_code_id_from_proto(
    value: ProtoGvmContractCodeId,
) -> ProtoDecodeResult<GvmContractCodeId> {
    borsh_from_slice::<GvmContractCodeId>(&value.value)
        .map_err(|error| invalid_data(format!("invalid gvm contract code id bytes: {error}")))
}

fn amount_from_proto(value: ProtoAmount) -> ProtoDecodeResult<rpc_types::Amount> {
    let u128_value = u128_from_proto(required_field(value.value, "amount.value")?);
    Ok(rpc_types::Amount::from(u128_value))
}

fn entity_id_to_proto(value: EntityId) -> ProtoEntityId {
    ProtoEntityId {
        value: value.as_bytes().to_vec(),
    }
}

fn u128_from_proto(value: ProtoU128) -> u128 {
    u128::from(value.lo) | (u128::from(value.hi) << 64)
}

fn component_owner_from_proto(value: ProtoComponentOwner) -> ProtoDecodeResult<ComponentOwner> {
    match required_field(value.kind, "owner.kind")? {
        ProtoComponentOwnerKind::Signer(signer) => {
            let signer_id = entity_id_from_proto(signer)?;
            Ok(ComponentOwner::signer(signer_id))
        }
        ProtoComponentOwnerKind::Component(component_id) => Ok(ComponentOwner::component(
            gvm_component_id_from_proto(component_id)?,
        )),
        ProtoComponentOwnerKind::Canonical(()) => Ok(ComponentOwner::canonical()),
    }
}

/// Deserializes the ABI from a flat JSON string. The proto field is a `string`
/// (not `google.protobuf.Value`) because deeply nested ABIs exceed prost's
/// recursive decode limit when encoded as a `Struct`/`Value` tree.
fn abi_from_proto(value: ProtoAbiJson) -> ProtoDecodeResult<Abi> {
    serde_json::from_str(&value.json)
        .map_err(|error| invalid_data(format!("invalid abi json from server: {error}")))
}

fn activation_status_from_proto(status: i32) -> ProtoDecodeResult<crate::types::ActivationStatus> {
    use crate::types::ActivationStatus;
    let parsed_status = ProtoActivationStatus::try_from(status)
        .map_err(|_| invalid_data(format!("invalid activation status value: {status}")))?;
    match parsed_status {
        ProtoActivationStatus::Unspecified => Err(invalid_data(
            "activation status must not be ACTIVATION_STATUS_UNSPECIFIED",
        )),
        ProtoActivationStatus::Pending => Ok(ActivationStatus::Pending),
        ProtoActivationStatus::Running => Ok(ActivationStatus::Running),
        ProtoActivationStatus::Succeeded => Ok(ActivationStatus::Success),
        ProtoActivationStatus::Failed => Ok(ActivationStatus::Failed),
    }
}

fn lamport_timestamp_from_proto(value: ProtoLamportTimestamp) -> LamportTimestamp {
    value.value.into()
}

fn block_index_from_proto(value: ProtoBlockIndex) -> rpc_types::BlockIndex {
    value.value.into()
}

fn block_index_to_proto(value: rpc_types::BlockIndex) -> ProtoBlockIndex {
    ProtoBlockIndex {
        value: value.value(),
    }
}

fn fixed_len_array<const N: usize>(
    bytes: Vec<u8>,
    field_name: &'static str,
) -> ProtoDecodeResult<[u8; N]> {
    bytes
        .try_into()
        .map_err(|_| ProtoDecodeError::InvalidFixedLenBytes {
            field: field_name,
            expected_len: N,
        })
}

fn required_field<T>(value: Option<T>, field_name: &'static str) -> ProtoDecodeResult<T> {
    value.ok_or(ProtoDecodeError::MissingField { field: field_name })
}

fn invalid_data(message: impl Into<String>) -> ProtoDecodeError {
    ProtoDecodeError::InvalidData(message.into())
}
