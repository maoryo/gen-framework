use client_sdk::{DEFAULT_BIP44_DERIVATION_PATH, GenClientConfig};
use gen_rpc_wire::{
    DEFAULT_EXTERNAL_ACTIVATION_VALID_UNTIL_BLOCK_VALUE,
    EXTERNAL_ACTIVATION_PAYLOAD_ENCODING_VERSION, EXTERNAL_ACTIVATION_VERSION,
};
use rpc_types::{RPC_PROTOCOL_VERSION, RPC_PROTOCOL_VERSION_HEADER_NAME};
use serde::Serialize;

#[derive(Serialize)]
struct TsRuntimeDefaultsParitySnapshot {
    rpc_protocol_version: String,
    rpc_protocol_version_header_name: String,
    default_bip44_derivation_path: String,
    external_activation_version: u8,
    default_chain_id: u32,
    payload_encoding_version: u8,
    default_valid_until_block: String,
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
    };

    println!(
        "{}",
        serde_json::to_string_pretty(&snapshot).expect("runtime defaults parity snapshot")
    );
}
