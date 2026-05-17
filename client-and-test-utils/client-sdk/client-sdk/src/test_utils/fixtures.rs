//! Shared test fixtures and helper functions.
//!
//! Provides common test data used by both GenClient and CLI tests.

use bytes::Bytes;
use gen_contract_metadata::abi::Abi;
use gen_contract_metadata::abi::abi_v1::{AbiContract, AbiEncoding, ComponentTypeIndex};
use gen_rpc_client::types::{
    ActivationId, ActivationInfo, ActivationStatus, Base64Bytes, ConsumedGas, TraceId, TraceInfo,
    ViewResult,
};
use rpc_types::{
    BlockIndex, ContractDetails, GetAccountResponse, GetComponentResponse, GetContractResponse,
};
use vm_primitives::gvm::{
    ComponentOwner, ContractVersion, GvmComponentCodeId, GvmComponentHeader, GvmComponentId,
    GvmComponentIndex, GvmContract, GvmContractCodeId, GvmPushIndex,
};
use vm_primitives::{EntityId, EntityIdSigner, H256, TransactionId, VmComponentIndex};

use super::activation_result_event_ok_bytes;

/// Test JSON-RPC URL for offline client construction.
pub const TEST_JSON_RPC_URL: &str = "http://localhost:1234";

/// Unreachable URL for connection-refused tests.
pub const UNREACHABLE_RPC_URL: &str = "http://127.0.0.1:1";

/// Common function name for view tests.
pub const FUNC_GET_BALANCE: &str = "get_balance";

/// Common function name for transfer tests.
pub const FUNC_TRANSFER: &str = "transfer";

/// Common function name for simulation tests.
pub const FUNC_SIMULATE: &str = "simulate_call";

/// Terminal status.
pub const STATUS_SUCCESS: ActivationStatus = ActivationStatus::Success;

/// Pending status.
pub const STATUS_PENDING: ActivationStatus = ActivationStatus::Pending;

/// Running status.
pub const STATUS_RUNNING: ActivationStatus = ActivationStatus::Running;

/// Test view value.
pub const TEST_VIEW_VALUE: u32 = 42;

/// Test transfer value.
pub const TEST_TRANSFER_VALUE: u64 = 100;

/// Test simulation block index.
pub const TEST_SIMULATION_BLOCK_INDEX: u64 = 77;

/// Test current block index.
pub const TEST_CURRENT_BLOCK_INDEX: u64 = 42;

/// Test fund amount.
pub const TEST_FUND_AMOUNT: u64 = 1_000;

/// Test view result bytes.
pub const TEST_VIEW_RESULT_BYTES: &[u8] = b"view-result";

/// Test storage value bytes.
pub const TEST_STORAGE_VALUE_BYTES: &[u8] = b"storage-value";

const TEST_CONTRACT_NAME: &str = "TestContract";
const TEST_MODULE_NAME: &str = "root";

/// Creates a test entity ID with the given seed byte.
pub fn test_entity_id(seed: u8) -> EntityId {
    EntityId::from_bytes([seed; 32])
}

/// Creates a test component ID.
pub fn test_component_id() -> GvmComponentId {
    let entity = EntityId::from_u64(123);
    let push_id = GvmContractCodeId::new(EntityId::from_u64(789), GvmPushIndex::new(1));
    let component_code_id = GvmComponentCodeId::new_root(push_id);
    let gvm_root = GvmContract::new(
        entity,
        GvmComponentIndex::specified(VmComponentIndex::new(1)),
    );
    let header = GvmComponentHeader::builder()
        .version(ContractVersion::LATEST)
        .index(GvmComponentIndex::specified(VmComponentIndex::new(1)))
        .contract(gvm_root)
        .component_code_id(component_code_id)
        .build();
    GvmComponentId::new(entity, header)
}

/// Creates a test contract.
pub fn test_contract() -> GvmContract {
    GvmContract::new(
        test_entity_id(2),
        GvmComponentIndex::specified(VmComponentIndex::new(0)),
    )
}

/// Creates a test contract code ID.
pub fn test_contract_code_id() -> GvmContractCodeId {
    GvmContractCodeId::new(test_entity_id(3), GvmPushIndex::new(0))
}

/// Creates a test owner.
pub fn test_owner() -> ComponentOwner {
    ComponentOwner::signer(EntityIdSigner::from(test_entity_id(4)))
}

/// Creates a test storage key with the given seed.
pub fn test_storage_key(seed: u8) -> H256 {
    H256::from_bytes([seed; 32])
}

/// Creates a test trace ID with the given seed.
pub fn test_trace_id(seed: u8) -> TransactionId {
    TransactionId::new(test_activation_id(seed))
}

/// Creates a test activation ID with the given seed.
pub fn test_activation_id(seed: u8) -> ActivationId {
    ActivationId::new(
        H256::from_bytes([seed; 32]),
        EntityId::from_bytes([seed.wrapping_add(1); 32]),
    )
}

/// Creates a test ABI.
pub fn test_abi() -> Abi {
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

/// Creates a test component response.
pub fn test_component_response(component_id: GvmComponentId) -> GetComponentResponse {
    GetComponentResponse::new(test_abi(), component_id, test_owner())
}

/// Creates a test contract response.
pub fn test_contract_response() -> GetContractResponse {
    GetContractResponse::new(
        vec![test_abi()],
        ContractDetails::new(test_contract_code_id(), test_owner()),
    )
}

/// Creates a test view result.
pub fn test_view_result() -> ViewResult {
    ViewResult {
        bytes: Base64Bytes::from(Bytes::from_static(TEST_VIEW_RESULT_BYTES)),
    }
}

/// Creates a test storage value.
pub fn test_storage_value() -> Base64Bytes {
    Base64Bytes::from(Bytes::from_static(TEST_STORAGE_VALUE_BYTES))
}

/// Creates a test trace info.
pub fn test_trace_info() -> TraceInfo {
    TraceInfo::new(vec![test_activation_id(10), test_activation_id(11)])
}

/// Creates an activation info with the given status and events.
pub fn activation_info(
    status: ActivationStatus,
    events: Vec<gen_rpc_client::types::Event>,
) -> ActivationInfo {
    let zero = EntityId::from_bytes([0; 32]);
    ActivationInfo::builder()
        .from(zero)
        .to(zero)
        .gas_used(ConsumedGas::default())
        .continuations(Vec::new())
        .start_block(BlockIndex::from(0u64))
        .end_block(BlockIndex::from(1u64))
        .status(status)
        .activation(serde_json::json!({}))
        .activation_type(gen_rpc_client::types::ACTIVATION_TYPE_GVM.to_owned())
        .events(events)
        .build()
}

/// Creates a terminal activation info with OK result bytes.
pub fn terminal_activation_info_with_ok_bytes(result_bytes: Vec<u8>) -> ActivationInfo {
    activation_info(
        STATUS_SUCCESS,
        vec![activation_result_event_ok_bytes(result_bytes)],
    )
}

/// Creates a pending activation info.
pub fn pending_activation_info() -> ActivationInfo {
    activation_info(STATUS_PENDING, vec![])
}

/// Creates a running activation info.
pub fn running_activation_info() -> ActivationInfo {
    activation_info(STATUS_RUNNING, vec![])
}

// -------------------------------------------------------------------------
// CLI-compatible test data (mirrors cli/client/src/test_utils.rs::test_data)
// -------------------------------------------------------------------------

/// Creates an entity ID string for testing (CLI-compatible).
pub fn create_entity_id_str() -> String {
    "0x1234567890abcdef1234567890abcdef1234567890abcdef1234567890abcdef".to_string()
}

/// Creates a trace ID string for testing (CLI-compatible).
pub fn create_trace_id_str() -> String {
    "0x1234567890abcdef1234567890abcdef1234567890abcdef1234567890abcdef1234567890abcdef1234567890abcdef1234567890abcdef1234567890abcdef".to_string()
}

/// Creates an activation ID string for testing (CLI-compatible).
pub fn create_activation_id_str() -> String {
    "0x1234567890abcdef1234567890abcdef1234567890abcdef1234567890abcdef1234567890abcdef1234567890abcdef1234567890abcdef1234567890abcdef".to_string()
}

/// Creates an entity ID for testing (CLI-compatible).
pub fn create_entity_id() -> EntityId {
    let bytes = [
        0x12, 0x34, 0x56, 0x78, 0x90, 0xab, 0xcd, 0xef, 0x12, 0x34, 0x56, 0x78, 0x90, 0xab, 0xcd,
        0xef, 0x12, 0x34, 0x56, 0x78, 0x90, 0xab, 0xcd, 0xef, 0x12, 0x34, 0x56, 0x78, 0x90, 0xab,
        0xcd, 0xef,
    ];
    EntityId::new(H256::from_slice(&bytes))
}

/// Creates an activation ID for testing (CLI-compatible).
pub fn create_activation_id() -> ActivationId {
    create_activation_id_str()
        .parse()
        .expect("valid activation ID")
}

/// Creates a trace ID for testing (CLI-compatible).
pub fn create_trace_id() -> TraceId {
    create_trace_id_str().parse().expect("valid trace ID")
}

/// Creates a GVM component ID string for testing (CLI-compatible).
pub fn create_gvm_component_id_str() -> String {
    // cspell:disable-next-line
    "grd@17p8szdjrmfu28l74pap9hal8926q2jhld7jrmuay79dtxlnxpr7szqqqqq35tg8d,grd@17p8szdjrmfu28l74pap9hal8926q2jhld7jrmuay79dtxlnxpr7szqqqqq35tg8d,grd@17p8szdjrmfu28l74pap9hal8926q2jhld7jrmuay79dtxlnxpr7szqqqqq35tg8d,grd@1qqqqqqqrrzp3j".to_string()
}

/// Creates a trace info for testing (CLI-compatible).
pub fn create_trace_info() -> TraceInfo {
    TraceInfo::new(vec![
        "0x11111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111"
            .parse()
            .expect("valid activation ID"),
        "0x22222222222222222222222222222222222222222222222222222222222222222222222222222222222222222222222222222222222222222222222222222222"
            .parse()
            .expect("valid activation ID"),
    ])
}

fn create_cli_gvm_component_header(entity_id: &EntityId, index: u32) -> GvmComponentHeader {
    GvmComponentHeader::builder()
        .version(ContractVersion::LATEST)
        .index(GvmComponentIndex::specified(VmComponentIndex::new(index)))
        .contract(GvmContract::new(
            *entity_id,
            GvmComponentIndex::specified(VmComponentIndex::new(index)),
        ))
        .component_code_id(GvmComponentCodeId::new(
            *entity_id,
            GvmPushIndex::new(0),
            vm_primitives::gvm::ComponentTypeIndex::ROOT,
        ))
        .build()
}

/// Creates an account response for testing (CLI-compatible).
pub fn create_entity_info() -> GetAccountResponse {
    let entity_id = create_entity_id();
    let owner = ComponentOwner::signer(EntityIdSigner::from(entity_id));
    let gvm_header = create_cli_gvm_component_header(&entity_id, 0);
    let component_id = GvmComponentId::new(entity_id, gvm_header);
    GetAccountResponse::new(owner, vec![component_id])
}

/// Creates an activation info for testing (CLI-compatible).
pub fn create_activation_info() -> ActivationInfo {
    ActivationInfo::builder()
        .from(create_entity_id())
        .to(create_entity_id())
        .gas_used(ConsumedGas::new(21000, 0, 0))
        .continuations(vec![])
        .start_block(BlockIndex::from(0u64))
        .end_block(BlockIndex::from(0u64))
        .status(ActivationStatus::Success)
        .activation(serde_json::json!({"type": "GVM_CALL"}))
        .activation_type("GVM".to_string())
        .events(Vec::new())
        .build()
}
