# Architecture

This document describes the current `client-sdk` runtime crate.

## Core Model

The SDK is organized around three runtime concepts:

- `GenClient`: RPC access plus activation waiting.
- `GenSigner`: signing key material for external activations.
- payloads: strongly typed request objects that can be built once and executed against a runtime.

Generated Rust clients are typed payload builders.

## Crate Layout

| Module | Responsibility |
| --- | --- |
| `gen_client/` | JSON-RPC wrappers, JSON-RPC client construction, activation submission, `wait`, `view`, and trace collection. |
| `gen_signer/` | Key derivation, detached signatures, and signable activation construction. |
| `payload/` | Shared payload objects used by generated clients, CLI flows, and tests. |
| `payload_runtime.rs` | Runtime traits implemented by `GenClient` and local adapters. |
| `account/` | Builtin account payload helpers and component-id reconstruction helpers. |
| `push.rs` | Manifest/artifact loading and push-specific helper errors. |
| `activation_result/` | Result-event decoding helpers and `TraceOutcome`. |
| `activation_info_polling.rs` | Polling config and terminal-status helpers shared by `GenClient`. |
| `wait_strategy.rs` | Sleep abstraction used by `GenClient`. |
| `errors.rs` | `SdkError` and related error types. |
| `test_utils/` | Mock RPC helpers for tests and examples. |

## Data Flow

### View flow

1. A typed client method builds a `TypedViewPayload<R>`.
2. The caller provides a `GvmAccount` (injected by codegen as the first parameter of every view method).
3. `.execute(&gen_client)` sends the view through `GenClient::view`.
4. The payload decodes BORSH bytes into `R`.

### Activation flow

1. A typed client method builds a `TypedActivationPayload<R>`.
2. `.execute(&gen_client, &signer)` signs and submits the activation.
3. `GenClient::wait` polls the activation tree until it finds the final terminal result.
4. The payload decodes the resulting `TraceOutcome` into `R`.

### Lifecycle flow

Lifecycle helpers generated from manifests or account ABIs return specialized payload wrappers:

- `PushPayload`
- `DeployPayload<C>`
- `InstallPayload<C>`

These payloads share the same execution shape as normal activations, but decode into higher-level contract identifiers or typed component handles.

## Runtime Traits

`payload_runtime.rs` defines the abstraction boundary used by payload wrappers:

- `ActivationRuntime`
- `ViewRuntime`
- `PayloadRuntime`

`GenClient` implements these traits for production JSON-RPC usage.
`MockedRuntime` in `gvm-integration-tests` implements them for in-process test execution.

This keeps the SDK on one public flow while still supporting local adapters for tests.

## Generated Client Shape

`#[generate_component_client]` emits a struct that stores only a `GvmComponentId`.
Generated methods return payloads and typed component handles.

Typical generated methods look like:

- view method: `fn get(&self, caller: GvmAccount) -> Result<TypedViewPayload<R>>`
- activation method: `fn set(&self, value: u64) -> Result<TypedActivationPayload<()>>`

`#[generate_contract_client]` builds on the same shape and additionally emits manifest-derived helpers such as `push_contract`, `deploy_contract`, and `install_*`.

## Waiting and Outcomes

The public waiting primitive is `GenClient::wait`.

It returns `TraceOutcome`, which contains:

- the decoded result bytes
- the collected activation infos
- the terminal activation info

## Error Model

The top-level error type remains `SdkError`, with separate variants for:

- transport failures
- server/RPC failures
- activation polling failures
- trace-shape failures
- BORSH encode/decode failures
- activation-result decode failures

This keeps the payload wrappers thin: they delegate transport and waiting to the runtime and concentrate on payload construction plus result decoding.

## Testing Strategy

- `client-sdk` unit tests cover `GenClient`, `GenSigner`, payload wrappers, and mock RPC helpers.
- macro tests cover generated payload-client code shape.
- integration tests use either:
  - `GenClient` against validator RPC, or
  - a local payload runtime adapter over `BlockchainMock`.
