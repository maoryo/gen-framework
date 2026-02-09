# Client SDK (Rust)

This directory hosts the canonical Rust implementation of the Gen client SDK as
described in `client architecture.md`. The SDK targets deterministic BORSH
serialization compatible with the TypeScript reference implementation in
[`borsh-js`](https://github.com/near/borsh-js/tree/master), ensuring identical
wire formats when encoding arguments or decoding return values.

## Crate Layout

| Crate | Purpose |
| --- | --- |
| `client-sdk` | Runtime helpers (`Client`, `Contract<T>`, `EntityManagerClient`, `Transport`, receipts/results, errors, optional HTTP transport). |
| `client-sdk-macros` | `#[generate_component_client]` attribute that validates ABI JSON and scaffolds typed modules. |
| `dynamic-codecs` | Dynamic ABI-driven encoding/decoding for CLI tooling and runtime contract interaction without compile-time types. |

All crates are members of the root `metacomputer` workspace.

## Features

- `http`: Enables the `HttpTransport`, which uses the generated `jsonrpsee` client for
  `ValidatorRpcApi` (JSON-RPC over HTTP). Disable this feature if you want only the core
  traits or plan to supply a custom transport.

Note: `HttpTransport` currently requires a configured sender `EntityId`. Nonce handling is still
tracked under DVNV-96.

## Getting Started

### Client Abstraction Hierarchy (Recommended Order)

The Rust client SDK supports multiple layers of abstraction. Choose the highest-level layer that fits
your needs:

1. **`Contract<T>` with string method names**: lowest-level, works without any codegen.
2. **`#[generate_component_client]` from ABI**: generates a typed module for a single component-type module.
3. **`#[generate_contract_client]` from manifest**: generates a full protocol module (all component types)
   plus lifecycle helpers: `push_contract` is always provided (runtime-agnostic reader), while `deploy_contract` and `install_*` are only generated when corresponding deploy/install hooks exist in the contract ABI or project manifest.

Other important abstractions you will see throughout the SDK:
- **`Client<T>`**: holds transport + polling/wait strategy configuration and constructs `Contract<T>`.
- **`TraceReceipt` / `TraceOutcome<R>`**: for waiting on state-changing calls and decoding results.
- **`EntityManagerClient<T>`**: typed wrapper around entity-manager entry points (`push`, `deploy`, `install`), returning `TraceReceipt` values.

### 1) Call a Contract Directly (Strings)

When the ABI isn't available at compile time (or you intentionally want a dynamic call-site), use the
generic `Contract<T>` with string method names:

```rust
use client_sdk::{Client, Contract, HttpTransport};
use client_sdk::types::GvmComponentId;

#[tokio::main]
async fn main() -> Result<(), client_sdk::SdkError> {
    let sender = client_sdk::types::EntityId::from_bytes([0; 32]);
    let transport = HttpTransport::new("http://localhost:8080", sender)?;
    let component_id: GvmComponentId = todo!("obtain the deployed component id");
    let client = Client::builder().transport(transport).build();
    let contract: Contract<_> = client.at(component_id);

    // String-based method names, manual type annotations
    let value: u64 = contract.view("get", ()).await?;
    println!("Counter value: {value}");
    Ok(())
}
```

### 2) Generate a Typed Client From ABI (`#[generate_component_client]`)

Generate a fully typed client from your contract's ABI for compile-time type safety:

```rust
use client_sdk::{Client, HttpTransport};
use client_sdk::types::GvmComponentId;

// Generate typed client from ABI at compile time
#[client_sdk_macros::generate_component_client("abi/counter.abi.json")]
pub mod counter {}

#[tokio::main]
async fn main() -> Result<(), client_sdk::SdkError> {
    let sender = client_sdk::types::EntityId::from_bytes([0; 32]);
    let transport = HttpTransport::new("http://localhost:8080", sender)?;
    let component_id: GvmComponentId = todo!("obtain the deployed component id");
    let client = Client::builder().transport(transport).build();

    // Use the typed client - methods have proper signatures!
    let contract: counter::CounterModule<_> = client.at(component_id);
    let value: u64 = contract.get().await?;  // Typed return value
    println!("Counter value: {value}");

    // State-changing calls return typed receipts
    let receipt = contract.increment().await?;
    let outcome = receipt.wait_for_outcome().await?;
    let new_value: u64 = outcome.into_result();
    Ok(())
}
```

The macro reads the ABI JSON and generates:
- A struct (e.g., `CounterModule<T>`) implementing `FromContract<T>`
- Typed methods for each ABI function with proper argument and return types
- View methods return `Result<T>` directly
- Call methods return `Result<TraceReceipt<T, R>>` for async result fetching

### 3) Generate Clients From a Manifest (`#[generate_contract_client]`)

When you have a `cargo-genie` artifacts manifest (`*_modules.json`), generate a full protocol module:
- one typed submodule per component-type module (equivalent to applying `#[generate_component_client]` repeatedly)
- `push_contract` (runtime-agnostic: caller supplies the async reader)
- optional `deploy_contract` / `install_*` helpers derived from ABI lifecycle methods

```rust
use client_sdk_macros::generate_contract_client;

#[generate_contract_client("path/to/contract/artifacts/fungible_token_modules.json")]
pub mod fungible_token {}
```

### Activation Flow

State-changing calls return a `TraceReceipt`, which can be waited on to decode the typed result.
Waiting yields a `TraceOutcome<R>` which contains both the decoded result and the activation info.

Activation IDs have two representations:
- `client_sdk::types::ActivationId`: the VM-native activation id type.
- `client_sdk::RpcActivationId`: the RPC/json representation used by receipts and activation polling.

### Receipts: `ActivationReceipt` vs `TraceReceipt`

- **`TraceReceipt<T, R>` for normal `/call` usage**: follows continuations and returns a `TraceOutcome<R>` (decoded result + the originating terminal `ActivationInfo`).
- **`ActivationReceipt<T>` for low-level polling**: waits only for the single activation to become terminal and returns `ActivationInfo` via `wait_for_info()`. Prefer this when you only need status/events, or when you’re doing custom traversal/decoding.

Note: `TraceReceipt` currently expects the trace to yield **exactly one** terminal activation-result event (see “Known Limitations” below). Cycles in the activation graph are treated as trace errors (`TracePollingError::ActivationCycleDetected`).

## Client Configuration

The `Client` builder accepts optional configuration:

```rust
use std::sync::Arc;
use std::time::Duration;
use client_sdk::{Client, HttpTransport, ActivationInfoPollConfig, TokioSleepStrategy};

let client = Client::builder()
    .transport(HttpTransport::new("http://localhost:8080", client_sdk::types::EntityId::from_bytes([0; 32]))?)
    // Custom polling config (interval between attempts, max attempts)
    .poll_config(ActivationInfoPollConfig::new(Duration::from_millis(100), 300))
    // Custom wait strategy (defaults to TokioSleepStrategy)
    .wait_strategy(Arc::new(TokioSleepStrategy))
    .build();
```

Default polling configuration: 50ms interval, 600 attempts (30s total timeout).

## Entity Manager

The `EntityManagerClient` provides a typed interface for deploying contracts via the entity-manager builtin.
When using the `#[generate_contract_client]` macro, the generated helpers (`push_contract`, `deploy_contract`, `install_*`)
accept `(entity_id, &client)` directly and create the `EntityManagerClient` internally for convenience.

```rust
use client_sdk::{Client, HttpTransport};
use client_sdk::types::EntityId;
use client_sdk_macros::generate_contract_client;

#[generate_contract_client("path/to/contract/artifacts/my_contract_modules.json")]
pub mod my_contract {}

#[tokio::main]
async fn main() -> Result<(), client_sdk::SdkError> {
    let sender = EntityId::from_bytes([0; 32]);
    let transport = HttpTransport::new("http://localhost:8080", sender)?;
    let client = Client::builder().transport(transport).build();

    let deployer_entity_id = todo!("entity id that deploys the contract");

    // Push, deploy, and install use (entity_id, &client) directly
    let push_id = my_contract::push_contract(deployer_entity_id, &client, monoio::fs::read)
        .await?;

    let root: my_contract::root::Root<_> =
        my_contract::deploy_contract(deployer_entity_id, &client, push_id).await?;
    // Install helpers take a `GvmContract` (contract-level identifier), not a `Contract<T>` handle,
    // so we extract it from the typed root client via `contract().gvm_contract()`.
    let root_contract = root.contract().gvm_contract();

    let holder_entity_id = todo!("entity id for the holder");
    let holder: my_contract::holder::Holder<_> =
        my_contract::install_holder(holder_entity_id, &client, root_contract).await?;

    println!("Deployed contract: {:?}", root_contract);
    // Retrieve the component ID (component_id())
    println!("Installed holder component: {:?}", holder.contract().component_id());
    Ok(())
}
```

### Known Limitations

`TraceReceipt::wait_for_outcome()` currently expects the activation trace to yield **exactly one** terminal activation-result event.
If there are **zero** result events, it returns `TracePollingError::NoRootActivationResult`. If there are **multiple** terminal result events, it returns `TracePollingError::TooManyActivationResults`.

In other words: if your original call uses **`spawn`** (fan-out into multiple independent terminal activations producing multiple results),
the SDK cannot currently disambiguate which result corresponds to the original call. Resolving this requires execution-id tracking.

Continuations produced by “await-style” primitives that return back into the original execution flow are not an issue: they still lead to a single terminal result for the original call.

The SDK uses tree-walking to handle variable activation counts; the remaining limitation is spawn/fan-out disambiguation.
This remaining work is tracked as **DVNV-123**.

## Error Handling

The SDK uses a structured error hierarchy:

```rust
use client_sdk::SdkError;

match result {
    Err(SdkError::Transport(e)) => { /* Network/connection errors */ }
    Err(SdkError::Server(e)) => { /* HTTP status or JSON-RPC errors */ }
    Err(SdkError::ActivationPolling(e)) => { /* Timeout waiting for activation */ }
    Err(SdkError::TracePolling(e)) => { /* Unexpected activation shape / trace errors */ }
    Err(SdkError::Encode(msg)) => { /* Borsh serialization failed */ }
    Err(SdkError::Decode(msg)) => { /* Borsh deserialization failed */ }
    Err(SdkError::ActivationResult(e)) => { /* Result event extraction/decode failed */ }
    Ok(value) => { /* Success */ }
}
```

## Dynamic Codecs

The `dynamic-codecs` crate enables runtime ABI-driven encoding/decoding for CLI tools and scenarios where types aren't known at compile time:

```rust
use dynamic_codecs::{encode_args, decode_result};
use gen_contract_metadata::abi::abi_v1::AbiContract;
use serde_json::json;

// Parse ABI from JSON
let abi: AbiContract = serde_json::from_str(abi_json)?;

// Encode arguments for a method call
let args = vec![json!(42), json!("hello")];
let encoded = encode_args(&abi, "set_value", &args)?;

// Decode result from a view call
let result = decode_result(&abi, "get_value", &response_bytes)?;
println!("{}", serde_json::to_string_pretty(&result.to_json())?);
```

See `dynamic-codecs/README.md` for full documentation on supported types and JSON input formats.

## Examples

```bash
cargo run -p client-sdk --features "http test-utils" --example http_counter
```

The example spins up a mock HTTP server, demonstrates a `/view` call, and prints
the decoded BORSH result.

## Testing

```bash
cargo test -p client-sdk --features http
cargo test -p client-sdk-macros
cargo test -p dynamic-codecs
```

These cover the runtime transports, contract helpers, macro crate's ABI
parsing logic, and dynamic encoding/decoding.

## V1 API Guiding Lines

- **Progressive Disclosure of Complexity**:
  - Prefer one-liners for the common path: `contract.view(...).await?` and `contract.call(...).await?.wait_for_outcome().await?.into_result()`.
  - Keep advanced behavior (polling config, backoff, linear-chain verification) available but *not required* for basic usage.

- **DX Over Micro-Performance**:
  - This is a network-bound SDK; ergonomics (clear types, fewer knobs, fewer "helper layers") matter more than shaving nanoseconds.
  - Prefer default behaviors on receipts (e.g. `.wait_for_outcome()`), with advanced behavior configured via the `Client` (polling config, backoff, etc.) when needed.

- **Fail Fast & Loud**:
  - Transport implementations should map distinct remote error codes into matchable Rust error variants as early as possible.
  - Avoid "stringly typed" server errors in the long term; preserve structured error data when available.
