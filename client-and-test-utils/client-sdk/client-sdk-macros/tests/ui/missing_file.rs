use client_sdk_macros::generate_component_client;

#[path = "support/empty_mod.rs"]
#[generate_component_client("../fixtures/does_not_exist.abi.json")]
mod missing_file_mod {}

fn main() {}
