use client_sdk_macros::generate_contract_client;

#[generate_contract_client("tests/fixtures/does_not_exist_modules.json")]
pub mod protocol {}

fn main() {}
