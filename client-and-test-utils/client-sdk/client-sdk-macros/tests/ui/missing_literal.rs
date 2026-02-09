use client_sdk_macros::generate_component_client;

#[path = "support/empty_mod.rs"]
#[generate_component_client]
mod missing_literal_mod;

fn main() {}
