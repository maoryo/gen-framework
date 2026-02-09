# Architecture

This document explains how the `client-sdk` runtime crate is structured, how it
communicates with Gen contracts, and how it cooperates with the
`client-sdk-macros` crate that generates typed clients.

## Goals

- Provide a tiny, dependency-light runtime layer that can be embedded in any
  async Rust application.
- Keep transport concerns pluggable so different environments (HTTP, mock,
  future transports) can share the same call semantics.
- Offer ergonomic, strongly typed contract bindings when paired with the macro
  crate, while still enabling manual, low-level calls.

## Crate Layout

| Module | Responsibility |
| --- | --- |
| `lib.rs` | Re-exports the core building blocks (`Client`, `Contract`, `EntityManagerClient`, `Transport`, `SdkError`, transports). |
| `client.rs` | High-level `Client<T>` struct that owns transport, wait strategy, and polling config. Entry point for SDK usage. |
| `contract.rs` | `Contract<T>` wrapper that executes `/call` and `/view` requests over a `Transport` and (de)serializes Borsh payloads. |
| `entity_manager.rs` | `EntityManagerClient<T>` for push/deploy/install lifecycle operations via the entity-manager builtin. |
| `from_contract.rs` | `FromContract<T>` trait enabling typed contract construction via `client.at()`. |
| `activation_result/` | `ActivationReceipt<T>`, `TraceReceipt<T, R>`, `TraceOutcome<R>`, and result decoding helpers (built around `ActivationInfo`). |
| `activation_info_polling.rs` | `ActivationInfoPollConfig` and polling helpers for waiting on activation completion. |
| `wait_strategy.rs` | Runtime-agnostic `WaitStrategy` trait with `TokioSleepStrategy` and `NoWaitStrategy` implementations. |
| `collect_activation_tree_ok_bytes.rs` | Tree-walking helper for following continuation activations and collecting terminal results. |
| `errors.rs` | Defines `SdkError` and a crate-wide `Result` alias. Encapsulates transport, polling, protocol, encode, decode, and server failures. |
| `transport.rs` | Declares the async `Transport` trait with `send_call`, `send_view`, and `get_activation_info`. |
| `transports/` | Concrete transport implementations: `HttpTransport` (feature gated) and `MockTransport` (tests). |
| `push.rs` | Helpers for creating push activation payloads from contract manifests. |
| `types.rs` | Re-exports commonly used types from `vm_primitives` and `gen_rpc_common`. |
| `test_utils.rs` | Test utilities (feature gated). |

The crate intentionally keeps its public surface small: consuming code either
interacts with `Client<T>` and typed contracts or uses the macro-generated
clients that internally delegate to the same API.

## Data Flow

### Setup

1. Application code constructs a `Transport` (e.g. `HttpTransport::new(url, sender_entity_id)`).
2. A `Client<T>` is built via the builder pattern, optionally configuring
   `poll_config` and `wait_strategy`.
3. Typed contract handles are obtained via `client.at::<MyContract<_>>(component_id)`,
   which uses the `FromContract<T>` trait to construct the typed wrapper.

### View Calls

1. `contract.method_name(args)` serializes arguments to Borsh bytes.
2. Transport sends the request to `/view` endpoint.
3. Response bytes are Borsh-deserialized into the typed return value.
4. Any failure is surfaced as `SdkError`.

### State-Changing Calls

1. `contract.method_name(args)` serializes arguments to Borsh bytes.
2. Transport sends the request to `/call` endpoint.
3. Server returns an `ActivationId` (tracking handle).
4. SDK wraps this in one of two receipt types:
   - `TraceReceipt<T, R>` for typed “wait and decode” usage (full chain tracing + result decoding).
   - `ActivationReceipt<T>` if you only want to wait for the terminal `ActivationInfo` without traversing continuations.

### Waiting for Results

#### Receipt types

The SDK exposes two receipt types for different activation-chain traversal needs:

- `ActivationReceipt<T>`: waits only for the **single activation** identified by the `RpcActivationId` to reach a terminal status and returns the terminal `ActivationInfo`. Use `receipt.wait_for_info().await?` when you only need the terminal status/events (for logging, debugging, or custom result decoding) and **do not** need the SDK to traverse continuations.
- `TraceReceipt<T, R>`: follows the full activation chain (continuations) to obtain the final, typed result. Use `receipt.wait_for_outcome().await?` for normal contract `/call` usage where you want a decoded `R`.
  - The terminal outcome is returned as `TraceOutcome<R>`, which contains both the decoded result and the originating terminal `ActivationInfo` (so you can inspect status/events alongside the decoded value).

In this SDK, “continuations” are activation IDs that represent follow-up/child activations triggered by cross-component calls, forming an activation chain.

**`ActivationReceipt<T>` flow**

1. `receipt.wait_for_info().await?` polls via `Transport::get_activation_info`.
2. Polling continues until the *single* `RpcActivationId` reaches a terminal status (not `pending`/`running`).
3. Returns the terminal `ActivationInfo`.

**`TraceReceipt<T, R>` flow**

1. `receipt.wait_for_outcome().await?` polls the root activation via `Transport::get_activation_info`.
2. It then walks continuations (child activations) until it reaches terminal activations.
3. From the terminal `ActivationInfo`, it extracts the kernel activation result event.
4. The result bytes are Borsh-deserialized into `R`.
5. Returns `TraceOutcome<R>` containing the decoded result and the terminal `ActivationInfo`.

### Entity Manager Lifecycle

For push/deploy/install operations, `EntityManagerClient` follows multi-step activation chains:

1. The operations `em.push(artifacts)`, `em.deploy(...)`, and `em.install(...)` each send an operation.
2. Returns a typed receipt (`PushReceipt`, `DeployReceipt`, `InstallReceipt`).
3. `receipt.wait_for_outcome()` uses tree-walking to traverse continuation activations and locate the terminal activation-result event.
4. Once the chain completes, the final activation's result is decoded.

**Note:** `TraceReceipt` currently expects the trace to yield **exactly one** terminal activation-result event.
If the called code uses `spawn` (fan-out into multiple independent terminal activations), the trace can yield
multiple terminal results and the current SDK cannot disambiguate which one is “the” original call result.
In this case, `TraceReceipt` returns `SdkError::TracePolling(TracePollingError::TooManyActivationResults { .. })`.
The remaining tree-walking/disambiguation work is tracked as **DVNV-123**.

## Client Layer

### `Client<T>`

- Entry point for SDK usage.
- Owns the transport, `WaitStrategy`, and `ActivationInfoPollConfig`.
- Cheap to clone (shares transport via the `Clone` bound on `Transport`).
- Provides `client.at::<C>(component_id)` for typed contract construction.
- Provides `client.receipt(activation_id)` for manual polling (`ActivationReceipt<T>`).
- Offers `client.trace_receipt::<R>(activation_id)` for tracing + decoding (`TraceReceipt<T, R>`).

### `FromContract<T>` Trait

- Enables `client.at::<MyTypedContract<_>>(component_id)` pattern.
- Implemented by macro-generated contract structs.
- Also implemented by `Contract<T>` itself for dynamic usage.

### `ActivationInfoPollConfig`

- Configures polling behavior: `poll_interval` and `max_attempts`.
- Default: 50ms interval, 600 attempts (30s total timeout).
- Can be customized per-client or per-wait operation.

### `WaitStrategy` Trait

- Runtime-agnostic abstraction for sleeping between poll attempts.
- `TokioSleepStrategy`: Default, uses `tokio::time::sleep`.
- `NoWaitStrategy`: For tests where activation info is immediately available.

## Transport Layer

### `Transport` Trait

- Requires `Clone` bound for sharing across receipts.
- Asynchronous interface with three RPC methods:
  - `send_call`: State-changing operation, returns `ActivationId`.
  - `send_view`: Read-only query, returns raw byte buffer.
  - `get_activation_info`: Fetches activation status and events, returns `Option<ActivationInfo>`.

### `HttpTransport`

- Enabled by the `http` feature flag (pulls in `reqwest`, `tokio`, `base64`).
- The current implementation is a minimal/reference transport.
- Serializes arguments to Borsh, encodes as base64, posts JSON to `/call`, `/view`, or `/activation_info`.
- Parses JSON responses and base64-decodes successful results.
- Converts failures into appropriate `SdkError` variants.

### `MockTransport`

- Available only in tests; backed by in-memory `VecDeque`s for deterministic responses.
- Used by unit tests to simulate network behavior without external services.

Adding a new transport involves implementing the `Transport` trait and exposing
it from `transports/mod.rs`.

## Error Model

`SdkError` captures six categories:

| Variant | Description |
| --- | --- |
| `Transport` | Network/IO layer failures (timeouts, connection errors, reqwest errors). |
| `Server` | Application-level errors returned by the remote endpoint (HTTP status, JSON-RPC errors). |
| `Polling` | Activation polling failures (timeout, activation never became terminal). |
| `Protocol` | Semantic violations (unexpected activation chain shape, missing continuations). |
| `Encode` | Borsh serialization issues when sending arguments. |
| `Decode` | Base64/JSON/Borsh decoding failures on responses. |
| `ActivationResult` | Failures extracting or decoding the kernel activation result event. |

This classification keeps errors actionable: retry transport errors, fix payloads for encode errors,
investigate server for application errors, adjust timeouts for polling errors.

## ABI and Macro Integration

- ABI structures live in `gen_contract_metadata` and are consumed by `client-sdk-macros`.
- The `generate_component_client` proc macro reads an ABI file at compile time and produces:
  - A strongly typed client struct parameterized over `Transport`.
  - Async wrapper methods for every ABI method that internally call `Contract::call` or `Contract::view`.
  - `FromContract<T>` implementation for use with `client.at()`.
  - For lifecycle methods (`deploy`/`install`), generates wrappers that use `EntityManagerClient`.
- Generated modules depend only on the runtime traits and helpers, keeping runtime and macro crates decoupled.

## Feature Flags & Dependencies

- `http` (off by default) pulls in `reqwest`, `tokio`, and `base64`. This keeps
  the core crate lightweight for environments that provide custom transports.
- `test-utils` exposes test helpers and `MockTransport`.
- Workspace-level dependency versions ensure consistency across the larger repo.

## Testing Strategy

- Unit tests cover `Contract` decoding behavior, HTTP transport encoding/decoding
  paths, `Client` polling behavior, and mock transport queues (all under `tokio::test`).
- The `http_counter` example demonstrates end-to-end usage with `wiremock`.
- The macro crate adds snapshot tests (`insta`) and UI tests (`trybuild`) to
  prevent regressions in generated code.

The runtime deliberately stays small so higher-level tooling (macros, CLI,
service integrations) can compose on top without touching the core.
