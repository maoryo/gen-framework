use gen_activation_wire::{
    decode_gvm_external_operations_payload, decode_gvm_read_only_operations_payload,
};
use gen_contract_metadata::abi::Abi;
use gen_contract_metadata::abi::abi_v1::{AbiContract, AbiEncoding, ComponentTypeIndex};
use gen_rpc_client::types::ActivationStatus;
use gen_rpc_wire::GvmWireExternalOperation;
use rpc_types::ContractDetails;
use vm_primitives::gvm::{ComponentOwner, GvmComponentIndex, GvmPushIndex};
use vm_primitives::{EntityId, VmComponentIndex};

use super::super::*;
use crate::gen_signer::GenSigner;
use crate::test_utils::activation_result_event_ok_bytes;

pub(super) const TEST_JSON_RPC_URL: &str = "http://localhost:1234";
pub(super) const UNREACHABLE_RPC_URL: &str = "http://127.0.0.1:1";
pub(super) const FUNC_GET_BALANCE: &str = "get_balance";
pub(super) const FUNC_TRANSFER: &str = "transfer";
pub(super) const FUNC_SIMULATE: &str = "simulate_call";
pub(super) const STATUS_SUCCESS: ActivationStatus = ActivationStatus::Success;
pub(super) const TEST_VIEW_VALUE: u32 = 42;
pub(super) const TEST_TRANSFER_VALUE: u64 = 100;
pub(super) const TEST_SIMULATION_BLOCK_INDEX: u64 = 77;
pub(super) const TEST_CURRENT_BLOCK_INDEX: u64 = 42;
pub(super) const TEST_VIEW_RESULT_BYTES: &[u8] = b"view-result";
pub(super) const TEST_STORAGE_VALUE_BYTES: &[u8] = b"storage-value";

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

pub(super) fn test_owner() -> ComponentOwner {
    ComponentOwner::Canonical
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

pub(super) fn test_view_payload(component_id: GvmComponentId, sender: GvmAccount) -> ViewPayload {
    ViewPayload::builder()
        .component_id(component_id)
        .function(FUNC_GET_BALANCE)
        .args_bytes(borsh::to_vec(&TEST_VIEW_VALUE).expect("borsh view args"))
        .sender_account(sender)
        .build()
}

pub(super) fn test_activation_payload(component_id: GvmComponentId) -> ActivationPayload {
    ActivationPayload::builder()
        .component_id(component_id)
        .function(FUNC_TRANSFER)
        .args_bytes(borsh::to_vec(&TEST_TRANSFER_VALUE).expect("borsh transfer args"))
        .build()
}

pub(super) fn test_simulation_payload(component_id: GvmComponentId) -> ActivationPayload {
    ActivationPayload::builder()
        .component_id(component_id)
        .function(FUNC_SIMULATE)
        .args_bytes(borsh::to_vec(&TEST_TRANSFER_VALUE).expect("borsh simulate args"))
        .build()
}

pub(super) fn test_signer(seed: u8) -> GenSigner {
    GenSigner::from_private_key_bytes(&[seed; 32]).expect("valid test signer")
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
    TraceInfo::new(vec![test_activation_id(10), test_activation_id(11)])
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
    status: ActivationStatus,
    events: Vec<gen_rpc_client::types::Event>,
) -> ActivationInfo {
    let zero = EntityId::from_bytes([0; 32]);
    ActivationInfo::builder()
        .from(zero)
        .to(zero)
        .gas_used(gen_rpc_client::types::ConsumedGas::default())
        .continuations(Vec::new())
        .start_block(rpc_types::BlockIndex::from(0u64))
        .end_block(rpc_types::BlockIndex::from(1u64))
        .status(status)
        .activation(serde_json::json!({}))
        .activation_type(gen_rpc_client::types::ACTIVATION_TYPE_GVM.to_owned())
        .events(events)
        .build()
}

pub(super) fn terminal_activation_info_with_ok_bytes(result_bytes: Vec<u8>) -> ActivationInfo {
    activation_info(
        STATUS_SUCCESS,
        vec![activation_result_event_ok_bytes(result_bytes)],
    )
}

pub(super) fn decode_submit_request(request: SubmitActivationRequest) -> GenExternalActivation {
    let payload = request.into_payload();
    borsh::from_slice(&payload.into_bytes()).expect("decode GenExternalActivation")
}

pub(super) fn decode_view_request(request: ViewRequest) -> GenReadOnlyActivation {
    let payload = request.into_payload();
    borsh::from_slice(&payload.into_bytes()).expect("decode GenReadOnlyActivation")
}

pub(super) fn decode_simulate_request(
    request: SimulateActivationRequest,
) -> (GenExternalActivation, Option<rpc_types::BlockIndex>) {
    let block_index = request.block_index().copied();
    let payload = request.into_payload();
    let activation =
        borsh::from_slice(&payload.into_bytes()).expect("decode simulated GenExternalActivation");
    (activation, block_index)
}

pub(super) fn assert_external_activation_matches_with_valid_until_block(
    activation: &GenExternalActivation,
    payload: &ActivationPayload,
    signer_public_key: &GenPublicKey,
    config: &GenClientConfig,
    options: &ActivationOptions,
    expected_valid_until_block: BlockIndex,
) {
    assert_eq!(activation.to(), *payload.component().component_entity_id());
    assert_eq!(activation.signer(), signer_public_key.to_wire_public_key());
    assert_eq!(activation.header().version().as_u8(), config.version());
    assert_eq!(activation.header().chain_id().as_u32(), config.chain_id());
    assert_eq!(
        activation.header().valid_until_block(),
        expected_valid_until_block
    );
    assert_eq!(
        activation.header().payload_encoding_version().as_u8(),
        config.payload_encoding_version()
    );
    assert_eq!(activation.tag(), options.tag_or_default());
    assert_eq!(activation.signature(), &EddsaSignature::new([0u8; 64]));
    let operations = decode_gvm_external_operations_payload(activation.operations_payload())
        .expect("decode canonical external operations");
    assert_eq!(operations.len(), 1);
    let operation = &operations[0];
    assert_eq!(operation.target_header(), *payload.component().header());
    assert_eq!(
        operation.payload().function_call().entry_point,
        payload.func()
    );
    assert_eq!(
        operation.payload().function_call().input.as_ref(),
        payload.args_bytes()
    );
    assert_eq!(
        operation.payload().metadata().cloned(),
        payload.metadata().cloned()
    );
}

pub(super) fn assert_gen_external_activation_matches(
    activation: &GenExternalActivation,
    payload: &ActivationPayload,
    signer: &GenSigner,
    config: &GenClientConfig,
    options: &ActivationOptions,
) {
    let expected_valid_until_block = options
        .valid_until_block()
        .expect("tests using direct signable builds must provide valid_until_block");
    assert_gen_external_activation_matches_with_valid_until_block(
        activation,
        payload,
        signer,
        config,
        options,
        expected_valid_until_block,
    );
}

pub(super) fn assert_gen_external_activation_matches_with_valid_until_block(
    activation: &GenExternalActivation,
    payload: &ActivationPayload,
    signer: &GenSigner,
    config: &GenClientConfig,
    options: &ActivationOptions,
    expected_valid_until_block: BlockIndex,
) {
    assert_eq!(activation.to(), payload.target_entity_id());
    assert_eq!(
        activation.signer(),
        signer.public_key().to_wire_public_key()
    );
    assert_eq!(activation.header().version().as_u8(), config.version());
    assert_eq!(activation.header().chain_id().as_u32(), config.chain_id());
    assert_eq!(
        activation.header().valid_until_block(),
        expected_valid_until_block
    );
    assert_eq!(
        activation.header().payload_encoding_version().as_u8(),
        config.payload_encoding_version()
    );
    assert_eq!(activation.tag(), options.tag_or_default());
    assert_eq!(
        decode_gvm_external_operations_payload(activation.operations_payload())
            .expect("decode canonical external operations"),
        vec![GvmWireExternalOperation::from_component_call(
            payload.component_call().clone()
        )]
    );
    GenSigner::verify(
        signer.public_key(),
        activation.signable_buffer().as_ref(),
        activation.signature(),
    )
    .expect("submitted activation signature should verify");
}

pub(super) fn assert_read_only_activation_matches(
    activation: &GenReadOnlyActivation,
    payload: &ViewPayload,
) {
    assert_eq!(activation.to(), *payload.component().component_entity_id());
    let operations = decode_gvm_read_only_operations_payload(activation.operations_payload())
        .expect("decode canonical read-only operations");
    assert_eq!(operations.len(), 1);
    let operation = &operations[0];
    assert_eq!(operation.target_header(), *payload.component().header());
    assert_eq!(
        operation.payload().function_call().entry_point,
        payload.func()
    );
    assert_eq!(
        operation.payload().function_call().input.as_ref(),
        payload.args_bytes()
    );
    assert_eq!(operation.payload().metadata(), None);
}

pub(super) fn test_client() -> GenClient {
    let json_rpc_client = gen_rpc_client::new_json_rpc_client(
        ClientConfig::builder()
            .server_url(TEST_JSON_RPC_URL.to_owned())
            .build(),
    )
    .expect("client");
    GenClient::builder()
        .client(json_rpc_client)
        .wait_strategy(Arc::new(TokioSleepStrategy))
        .poll_config(ActivationInfoPollConfig::default())
        .build()
}
