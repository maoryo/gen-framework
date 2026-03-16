use std::time::Duration;

use gen_contract_metadata::abi::Abi;
use gen_contract_metadata::abi::abi_v1::{AbiContract, AbiEncoding, ComponentTypeIndex};
use rpc_types::ContractDetails;
use vm_primitives::VmComponentIndex;
use vm_primitives::gvm::{DefaultGvmOrigin, GvmComponentIndex, GvmPushIndex};

use super::super::*;
use crate::test_utils::activation_result_event_ok_bytes;

pub(super) const TEST_HTTP_URL: &str = "http://localhost:1234";
pub(super) const MOCK_SERVER_ADDRESS: &str = "127.0.0.1:0";
pub(super) const UNREACHABLE_RPC_URL: &str = "http://127.0.0.1:1";
pub(super) const FUNC_GET_BALANCE: &str = "get_balance";
pub(super) const FUNC_TRANSFER: &str = "transfer";
pub(super) const FUNC_SIMULATE: &str = "simulate_call";
pub(super) const STATUS_SUCCESS: &str = "success";
pub(super) const MOCK_SERVER_UNQUEUED_ERROR_CODE: i32 = -32_099;
pub(super) const TEST_VIEW_VALUE: u32 = 42;
pub(super) const TEST_TRANSFER_VALUE: u64 = 100;
pub(super) const TEST_SIMULATION_BLOCK_INDEX: u64 = 77;
pub(super) const TEST_CURRENT_BLOCK_INDEX: u64 = 42;
pub(super) const TEST_FUND_AMOUNT: u64 = 1_000;
pub(super) const TEST_VIEW_RESULT_BYTES: &[u8] = b"view-result";
pub(super) const TEST_STORAGE_VALUE_BYTES: &[u8] = b"storage-value";
pub(super) const ZERO_POLL_INTERVAL: Duration = Duration::from_millis(0);

const TEST_CONTRACT_NAME: &str = "TestContract";
const TEST_MODULE_NAME: &str = "root";

pub(super) fn test_entity_id(seed: u8) -> EntityId {
    EntityId::from_bytes([seed; 32])
}

pub(super) fn test_component_id() -> GvmComponentId {
    crate::test_utils::test_component_id()
}

pub(super) fn test_component_id_as_component_id() -> ComponentId {
    ComponentId::from(test_component_id())
}

pub(super) fn test_contract() -> GvmContract {
    GvmContract::new(
        test_entity_id(2),
        GvmComponentIndex::specified(VmComponentIndex::new(0)),
    )
}

pub(super) fn test_contract_code_id() -> GvmContractCodeId {
    GvmContractCodeId::new(test_entity_id(3), GvmPushIndex::new(0))
}

pub(super) fn test_owner() -> DefaultGvmOrigin {
    DefaultGvmOrigin::from(test_entity_id(4))
}

pub(super) fn test_storage_key(seed: u8) -> H256 {
    H256::from_bytes([seed; 32])
}

pub(super) fn test_trace_id(seed: u8) -> TransactionId {
    TransactionId::new(test_activation_id(seed))
}

pub(super) fn test_activation_id(seed: u8) -> ActivationId {
    ActivationId::new(
        H256::from_bytes([seed; 32]),
        EntityId::from_bytes([seed.wrapping_add(1); 32]),
    )
}

pub(super) fn test_view_payload(component_id: GvmComponentId, sender: EntityId) -> ViewPayload {
    ViewPayload::builder()
        .component_id(component_id)
        .func(FUNC_GET_BALANCE.to_owned())
        .args_bytes(borsh::to_vec(&TEST_VIEW_VALUE).expect("borsh view args"))
        .sender_entity_id(sender)
        .build()
}

pub(super) fn test_activation_payload(
    component_id: GvmComponentId,
    signer: EntityId,
) -> ActivationPayload {
    ActivationPayload::builder()
        .component_id(component_id)
        .func(FUNC_TRANSFER.to_owned())
        .args_bytes(borsh::to_vec(&TEST_TRANSFER_VALUE).expect("borsh transfer args"))
        .signer_entity_id(signer)
        .build()
}

pub(super) fn test_simulation_payload(
    component_id: GvmComponentId,
    signer: EntityId,
) -> ActivationPayload {
    ActivationPayload::builder()
        .component_id(component_id)
        .func(FUNC_SIMULATE.to_owned())
        .args_bytes(borsh::to_vec(&TEST_TRANSFER_VALUE).expect("borsh simulate args"))
        .signer_entity_id(signer)
        .build()
}

pub(super) fn test_abi() -> Abi {
    Abi::V1(
        AbiContract::builder()
            .contract_name(TEST_CONTRACT_NAME.into())
            .encoding(AbiEncoding::Borsh)
            .module_name(TEST_MODULE_NAME.into())
            .component_type_index(ComponentTypeIndex::new(0))
            .methods(vec![])
            .build(),
    )
}

pub(super) fn test_component_response(component_id: GvmComponentId) -> GetComponentResponse {
    GetComponentResponse::new(test_abi(), component_id, test_owner())
}

pub(super) fn test_contract_response() -> GetContractResponse {
    GetContractResponse::new(
        vec![test_abi()],
        ContractDetails::new(test_contract_code_id(), test_owner()),
    )
}

pub(super) fn test_closed_block(block_index: u64) -> ClosedBlock {
    ClosedBlock::builder()
        .block_index(block_index.into())
        .order_events(vec![])
        .build()
}

pub(super) fn test_trace_info() -> TraceInfo {
    TraceInfo {
        activations: vec![test_activation_id(10), test_activation_id(11)],
    }
}

pub(super) fn test_view_result() -> ViewResult {
    ViewResult {
        bytes: Base64Bytes::from(Bytes::from_static(TEST_VIEW_RESULT_BYTES)),
    }
}

pub(super) fn test_simulate_response() -> SimulateActivationResponse {
    SimulateActivationResponse::builder()
        .activation_results(vec![])
        .build()
}

pub(super) fn test_storage_value() -> Base64Bytes {
    Base64Bytes::from(Bytes::from_static(TEST_STORAGE_VALUE_BYTES))
}

pub(super) fn activation_info(
    status: &str,
    events: Vec<gen_rpc_client::types::Event>,
) -> ActivationInfo {
    let zero = EntityId::from_bytes([0; 32]);
    ActivationInfo {
        from: zero,
        to: zero,
        gas_used: gen_rpc_client::types::ConsumedGas::default(),
        parent_activation: None,
        continuations: Vec::new(),
        start_block: rpc_types::BlockIndex::from(0u64),
        end_block: rpc_types::BlockIndex::from(1u64),
        status: status.to_owned(),
        activation: serde_json::json!({}),
        activation_type: gen_rpc_client::types::ACTIVATION_TYPE_GVM.to_owned(),
        events,
    }
}

pub(super) fn terminal_activation_info_with_ok_bytes(result_bytes: Vec<u8>) -> ActivationInfo {
    activation_info(
        STATUS_SUCCESS,
        vec![activation_result_event_ok_bytes(result_bytes)],
    )
}

pub(super) fn decode_submit_request(request: SubmitActivationRequest) -> ExternalActivation {
    let payload = request.into_payload();
    borsh::from_slice(&payload.into_bytes()).expect("decode ExternalActivation")
}

pub(super) fn decode_view_request(request: ViewRequest) -> ReadOnlyActivation {
    let payload = request.into_payload();
    borsh::from_slice(&payload.into_bytes()).expect("decode ReadOnlyActivation")
}

pub(super) fn decode_simulate_request(
    request: SimulateActivationRequest,
) -> (ExternalActivation, Option<rpc_types::BlockIndex>) {
    let block_index = request.block_index().copied();
    let payload = request.into_payload();
    let activation =
        borsh::from_slice(&payload.into_bytes()).expect("decode simulated ExternalActivation");
    (activation, block_index)
}

pub(super) fn assert_external_activation_matches(
    activation: &ExternalActivation,
    payload: &ActivationPayload,
    config: &GenClientConfig,
) {
    assert_eq!(activation.component_call.target, *payload.component_id());
    assert_eq!(
        activation.component_call.call_data.entry_point,
        payload.func()
    );
    assert_eq!(
        activation.component_call.call_data.input.as_ref(),
        payload.args_bytes()
    );
    assert_eq!(
        activation.signer,
        EddsaPublicKey::from(*payload.signer_entity_id().as_array())
    );
    assert_eq!(
        activation.to,
        Some(*payload.component_id().component_entity_id())
    );
    assert_eq!(activation.version.as_u8(), config.version());
    assert_eq!(activation.chain_id.as_u32(), config.chain_id());
    assert_eq!(activation.valid_until_block, config.valid_until_block());
    assert_eq!(
        activation.payload_encoding_version.as_u8(),
        config.payload_encoding_version()
    );
    assert_eq!(activation.signature, EddsaSignature::new([0u8; 64]));
}

pub(super) fn assert_read_only_activation_matches(
    activation: &ReadOnlyActivation,
    payload: &ViewPayload,
) {
    assert_eq!(activation.component_call.target, *payload.component_id());
    assert_eq!(
        activation.component_call.call_data.entry_point,
        payload.func()
    );
    assert_eq!(
        activation.component_call.call_data.input.as_ref(),
        payload.args_bytes()
    );
    assert_eq!(activation.sender_entity_id, payload.sender_entity_id());
}

pub(super) fn test_client() -> GenClient {
    let http = gen_rpc_client::new_http_client(TEST_HTTP_URL, ClientConfig::builder().build())
        .expect("client");
    GenClient::builder()
        .client(http)
        .wait_strategy(Arc::new(TokioSleepStrategy))
        .poll_config(ActivationInfoPollConfig::default())
        .build()
}
