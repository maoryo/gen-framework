# Rust Client SDK for Contract Development

This directory hosts the canonical Rust implementation of the Gen client SDK.
This README is for contract developers and test authors who need generated typed
clients, ABI-driven codegen, and lifecycle helpers such as `push_contract`,
`deploy_contract`, and `install_*`.

If you are building an off-chain app or service that only needs to query chain
state or submit transactions against already deployed contracts, start with
[Rust Client SDK for Queries and Transactions](query-and-transact/README.md)
instead.

The current SDK is payload-first:

- `GenClient` owns RPC access, view execution, activation submission, and waiting.
- `GenSigner` signs activations for state-changing calls.
- generated typed clients build payloads; they do not execute calls directly.
- payload wrappers (`TypedViewPayload`, `TypedActivationPayload`, `PushPayload`, `DeployPayload`, `InstallPayload`) execute against a runtime that implements the payload runtime traits.

## Crate Layout

| Crate | Purpose |
| --- | --- |
| `client-sdk` | Runtime helpers for `GenClient`, `GenSigner`, shared payload types, account helpers, errors, and test utilities. |
| `client-sdk-macros` | `#[generate_component_client]` and `#[generate_contract_client]` macros that generate typed payload clients from ABI or manifest inputs. |
| `dynamic-codecs` | Dynamic ABI-driven encoding and decoding used by CLI tooling and runtime contract interaction without compile-time types. |

All crates are members of the root `metacomputer` workspace.

## Features

- `http`: Enables `GenClient::new_json_rpc(...)` and the JSON-RPC client runtime (jsonrpsee HTTP/WebSocket transports; feature name unchanged for compatibility).
- `test-utils`: Enables mock RPC helpers used by tests and examples.

## Mental Model

Use the SDK in three layers:

1. `GenClient` and `GenSigner` for raw RPC and submission primitives.
2. `#[generate_component_client]` for a typed client for one ABI module.
3. `#[generate_contract_client]` for a full protocol module plus payload helpers like `push_contract`, `deploy_contract`, and `install_*`.

The common execution shape is:

- build a payload from a generated client or helper
- execute a view payload with `.execute(&gen_client)`
- execute an activation payload with `.execute(&gen_client, &signer)`

## Getting Started

### 1) Generated Typed Client From ABI

```rust
use client_sdk::{GenClient, GenSigner};
use client_sdk::types::GvmComponentId;

#[client_sdk_macros::generate_component_client("abi/counter.abi.json")]
pub mod counter {}

#[tokio::main]
async fn main() -> Result<(), client_sdk::SdkError> {
    let gen_client = GenClient::new_json_rpc("http://localhost:8080")?;
    let signer = GenSigner::from_private_key_bytes(&[7; 32])?;

    let component_id: GvmComponentId = todo!("obtain deployed component id");
    let counter = counter::Counter::at(component_id);

    let current: u64 = counter.get(signer.account())?.execute(&gen_client).await?;
    println!("Counter value: {current}");

    counter.set(42)?.execute(&gen_client, &signer).await?;
    let updated: u64 = counter.get(signer.account())?.execute(&gen_client).await?;
    println!("Updated counter value: {updated}");

    Ok(())
}
```

### 2) Full Protocol Module From Manifest

```rust
use client_sdk::{GenClient, GenSigner};
use client_sdk_macros::generate_contract_client;

#[generate_contract_client("path/to/contract/artifacts/fungible_token_modules.json")]
pub mod fungible_token {}

#[tokio::main]
async fn main() -> Result<(), client_sdk::SdkError> {
    let gen_client = GenClient::new_json_rpc("http://localhost:8080")?;
    let signer = GenSigner::from_private_key_bytes(&[9; 32])?;
    let deployer_account = signer.account();

    let contract_code_id = fungible_token::push_contract(deployer_account, tokio::fs::read)
        .await?
        .execute(&gen_client, &signer)
        .await?;

    let root = fungible_token::deploy_contract(
        deployer_account,
        contract_code_id,
        "Token".to_owned(),
        "TKN".to_owned(),
        fungible_token::root::Decimals(18),
        fungible_token::root::Uris {
            icon_uri: None,
            website_uri: None,
        },
        None,
        None,
    )?
    .execute(&gen_client, &signer)
    .await?;

    let total_supply = root
        .total_supply(deployer_account)?
        .execute(&gen_client)
        .await?;

    println!("Deployed contract {:?}, supply {total_supply:?}", root.gvm_contract());
    Ok(())
}
```

### 3) Dynamic ABI Interaction

The `dynamic-codecs` crate remains the runtime tool for CLI-style interaction when types are not known at compile time.
It can encode named JSON arguments into BORSH and decode BORSH results back into JSON using ABI metadata.

## Shared Payload Surface

The canonical shared payload surface lives under `client_sdk::payload`.

Important types:

- `TypedViewPayload<R>`
- `TypedActivationPayload<R>`
- `PushPayload`
- `DeployPayload<C>`
- `InstallPayload<C>`
- `build_view_payload(...)`
- `build_activation_payload(...)`
- `encode_args(...)`

This is the common layer used by generated clients, CLI flows, and test helpers.

## Error Handling

The SDK uses structured `SdkError` variants:

- `Transport`
- `Server`
- `ActivationPolling`
- `TracePolling`
- `Encode`
- `Decode`
- `ActivationResult`

`TraceOutcome` is the result container for state-changing flows after waiting completes. It contains the raw result bytes, the collected activation infos, and the terminal activation info; decoding happens afterward via the typed payload wrapper or `into_parts::<R>()`.

## Example

```bash
cargo run -p client-sdk --features "http test-utils" --example json_rpc_counter
```

The example spins up a mock HTTP server, builds a typed payload client, executes a view through `GenClient`, and prints the decoded BORSH result.

## Testing

```bash
cargo test -p client-sdk --features "http test-utils"
cargo test -p client-sdk-macros
cargo test -p dynamic-codecs
```

These cover payload wrappers, `GenClient` lifecycle behavior, macro generation, and dynamic ABI encoding/decoding.
