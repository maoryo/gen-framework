//! Simple demo showing how to call a contract over HTTP.
//! Run with: `cargo run -p client-sdk --features "http test-utils" --example http_counter`

#[cfg(all(feature = "http", feature = "test-utils"))]
use client_sdk::types::EntityId;
#[cfg(all(feature = "http", feature = "test-utils"))]
use client_sdk::{Client, Contract, HttpTransport, SdkError, test_utils::test_component_id};

#[cfg(all(feature = "http", feature = "test-utils"))]
#[tokio::main]
async fn main() -> Result<(), SdkError> {
    // Point at an existing validator JSON-RPC HTTP endpoint.
    // Override with `GEN_RPC_URL=http://host:port` when running locally.
    let url = std::env::var("GEN_RPC_URL").unwrap_or_else(|_| "http://127.0.0.1:5555".to_string());

    // Configure the sender identity for external activations.
    let sender = EntityId::from_bytes([0; 32]);
    let transport = HttpTransport::new(&url, sender)?;
    let client = Client::builder().transport(transport).build();
    let contract = Contract::new(test_component_id(), client);
    let value: u64 = contract.view("get", ()).await?;
    println!("Counter value: {value}");
    Ok(())
}

#[cfg(not(all(feature = "http", feature = "test-utils")))]
fn main() {
    println!("To run the `http_counter` example, enable the `http` and `test-utils` features.");
}
