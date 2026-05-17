# Client SDK Architecture

This document is the high-level design note for the current payload-first client SDK.

## Overview

The Rust SDK now follows one execution model:

- generated clients build payloads
- `GenClient` executes payloads against validator RPC
- `GenSigner` signs state-changing payloads
- local tests use a payload runtime adapter instead of a public transport abstraction

This matches the TypeScript parity plan and keeps the shared contract surface centered on payload construction rather than runtime ownership.

## Main Layers

| Layer | Responsibility |
| --- | --- |
| Runtime SDK | `GenClient`, `GenSigner`, shared payload types, waiting, errors |
| Procedural macros | Generate typed payload clients from ABI or manifest inputs |
| Dynamic codecs | Runtime ABI encoding/decoding for CLI flows |
| CLI | Builds or fetches payload data and executes it through `GenClient` |

## Compile-Time Shape

At compile time, the macros read ABI or manifest data and emit:

- a typed module per ABI component/module
- structs that hold a `GvmComponentId`
- typed payload-returning methods for views and activations
- optional lifecycle helpers (`push_contract`, `deploy_contract`, `install_*`)

The generated client does not own networking state.

## Runtime Shape

### Views

1. Build `TypedViewPayload<R>`.
2. Execute with `payload.execute(&gen_client).await`.
3. Decode BORSH bytes into `R`.

### Activations

1. Build `TypedActivationPayload<R>`.
2. Execute with `payload.execute(&gen_client, &signer).await`.
3. The runtime signs, submits, waits, and decodes into `R`.

### Lifecycle operations

Push, deploy, and install follow the same model with specialized payload wrappers that decode into contract or component handles.

## Shared Payload Layer

The shared layer is `client_sdk::payload`.

It is used by:

- generated Rust clients
- CLI commands
- validator integration tests
- local `BlockchainMock` adapters

This is the shared layer used by generated clients, account helpers, and local/runtime adapters.

## Local Testing

Local integration tests still need in-process execution, but that is now handled through a local payload runtime adapter over `BlockchainMock`.

That adapter is test-only infrastructure. It is not a public SDK transport layer.

## Current Design Choices

| Topic | Decision |
| --- | --- |
| Typed Rust API | payload-first generated clients |
| RPC runtime | `GenClient` |
| Signing | `GenSigner` |
| Read-only calls | `TypedViewPayload<R>::execute(&gen_client)` |
| State-changing calls | `TypedActivationPayload<R>::execute(&gen_client, &signer)` |
| Lifecycle | specialized payload wrappers under `client_sdk::payload` |
| Dynamic CLI interaction | `dynamic-codecs` + `GenClient` |
| Local execution | payload runtime adapter over `BlockchainMock` |

## Expected Usage

```rust
#[client_sdk_macros::generate_component_client("artifacts/counter.abi.json")]
pub mod counter {}

let gen_client = client_sdk::GenClient::new_json_rpc("http://localhost:8080")?;
let signer = client_sdk::GenSigner::from_private_key_bytes(&[7; 32])?;
let counter = counter::Counter::at(component_id);

let before = counter.get(signer.account())?.execute(&gen_client).await?;
counter.set(42)?.execute(&gen_client, &signer).await?;
let after = counter.get(signer.account())?.execute(&gen_client).await?;
```

That is the canonical Rust flow the rest of the repo should document and use.
