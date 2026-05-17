//! Simple demo showing how to execute a typed payload client over JSON-RPC (HTTP transport).
//! Run with: `cargo run -p client-sdk --features "http test-utils" --example json_rpc_counter`

#[cfg(all(feature = "http", feature = "test-utils"))]
use client_sdk::{GenClient, GenSigner, SdkError, test_utils::test_component_id};

#[cfg(all(feature = "http", feature = "test-utils"))]
#[client_sdk_macros::generate_component_client(
    "../client-sdk-macros/tests/fixtures/counter.abi.json"
)]
mod counter {}

#[cfg(all(feature = "http", feature = "test-utils"))]
#[tokio::main]
async fn main() -> Result<(), SdkError> {
    // Point at an existing validator JSON-RPC HTTP endpoint.
    // Override with `GEN_RPC_URL=http://host:port` when running locally.
    let url = std::env::var("GEN_RPC_URL").unwrap_or_else(|_| "http://127.0.0.1:5555".to_string());

    // Configure client and signer for payload execution.
    let gen_client = GenClient::new_json_rpc(&url)?;
    let signer = GenSigner::from_private_key_bytes(&[13; 32])?;
    let contract = counter::Counter::at(test_component_id());

    let value: u64 = contract.get(signer.account())?.execute(&gen_client).await?;
    println!("Counter value: {value}");
    Ok(())
}

#[cfg(not(all(feature = "http", feature = "test-utils")))]
fn main() {
    println!("To run the `json_rpc_counter` example, enable the `http` and `test-utils` features.");
}
