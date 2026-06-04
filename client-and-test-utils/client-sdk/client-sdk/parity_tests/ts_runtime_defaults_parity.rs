use client_sdk::{DEFAULT_BIP44_DERIVATION_PATH, GenClientConfig};
use gen_reserved_entities::{faucet, fungible_token};
use gen_rpc_wire::{
    DEFAULT_EXTERNAL_ACTIVATION_VALID_UNTIL_BLOCK_VALUE,
    DEFAULT_MAX_EXTERNAL_ACTIVATION_VALIDITY_WINDOW_IN_BLOCKS,
    EXTERNAL_ACTIVATION_PAYLOAD_ENCODING_VERSION, EXTERNAL_ACTIVATION_VERSION,
};
use rpc_types::{RPC_PROTOCOL_VERSION, RPC_PROTOCOL_VERSION_HEADER_NAME};
use serde::Serialize;
use vm_primitives::gvm::{
    ComponentTypeIndex, ContractVersion, GVM_ACCOUNT_COMPONENT_INDEX, GVM_COMPONENT_ID_HRP,
    GVM_ROOT_BYTES_LEN, GvmPushIndex,
};

#[derive(Serialize)]
struct TsRuntimeDefaultsParitySnapshot {
    rpc_protocol_version: String,
    rpc_protocol_version_header_name: String,
    default_bip44_derivation_path: String,
    external_activation_version: u8,
    default_chain_id: u32,
    payload_encoding_version: u8,
    default_valid_until_block: String,
    max_validity_window: String,
    gvm_component_id_hrp: String,
    gvm_root_len_in_bytes: usize,
    component_type_index_len_in_bytes: usize,
    contract_version_latest: u32,
    account_component_index: u32,
    root_component_type_index: u32,
    gen_coin_type: u32,
    faucet_seed: String,
    faucet_entity_id: String,
    genesis_ft_entity_id: String,
    genesis_ft_holder_component_type_index: u32,
    genesis_ft_push_index: u32,
}

fn main() {
    let config = GenClientConfig::default();
    let snapshot = TsRuntimeDefaultsParitySnapshot {
        rpc_protocol_version: RPC_PROTOCOL_VERSION.to_owned(),
        rpc_protocol_version_header_name: RPC_PROTOCOL_VERSION_HEADER_NAME.to_owned(),
        default_bip44_derivation_path: DEFAULT_BIP44_DERIVATION_PATH.to_string(),
        external_activation_version: EXTERNAL_ACTIVATION_VERSION.as_u8(),
        default_chain_id: config.chain_id(),
        payload_encoding_version: EXTERNAL_ACTIVATION_PAYLOAD_ENCODING_VERSION.as_u8(),
        default_valid_until_block: DEFAULT_EXTERNAL_ACTIVATION_VALID_UNTIL_BLOCK_VALUE.to_string(),
        max_validity_window: DEFAULT_MAX_EXTERNAL_ACTIVATION_VALIDITY_WINDOW_IN_BLOCKS.to_string(),
        gvm_component_id_hrp: GVM_COMPONENT_ID_HRP.to_owned(),
        gvm_root_len_in_bytes: GVM_ROOT_BYTES_LEN,
        component_type_index_len_in_bytes: size_of::<ComponentTypeIndex>(),
        contract_version_latest: ContractVersion::LATEST.into_u32(),
        account_component_index: u32::from(GVM_ACCOUNT_COMPONENT_INDEX),
        root_component_type_index: ComponentTypeIndex::ROOT.as_u32(),
        gen_coin_type: DEFAULT_BIP44_DERIVATION_PATH.coin_type().get(),
        faucet_seed: String::from_utf8_lossy(faucet::SEED).into_owned(),
        faucet_entity_id: faucet::entity_id().to_string(),
        genesis_ft_entity_id: fungible_token::entity_id().to_string(),
        genesis_ft_holder_component_type_index: fungible_token::HOLDER_COMPONENT_TYPE_INDEX,
        genesis_ft_push_index: u32::from(GvmPushIndex::FIRST),
    };

    println!(
        "{}",
        serde_json::to_string_pretty(&snapshot).expect("runtime defaults parity snapshot")
    );
}
