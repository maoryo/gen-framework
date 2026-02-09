use client_sdk_macros::generate_component_client;

#[path = "support/empty_mod.rs"]
#[generate_component_client("tests/ui/fixtures/invalid_json.abi.json")]
mod invalid_json_mod {}

fn main() {}
