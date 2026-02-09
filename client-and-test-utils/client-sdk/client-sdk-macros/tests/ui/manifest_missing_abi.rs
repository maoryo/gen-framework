use client_sdk_macros::generate_contract_client;

#[generate_contract_client("tests/fixtures/protocol_counter_modules_missing_abi.json")]
pub mod protocol {}

fn main() {}
