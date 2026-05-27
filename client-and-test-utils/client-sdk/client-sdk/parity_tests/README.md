# Parity Tests

These parity tests produce Rust-generated fixtures that the TypeScript SDK can
compare against to verify both implementations encode the same payloads and
sign the same activations. We need them because the Rust client SDK is the
reference implementation for protocol behavior, and any drift in the TypeScript
SDK would otherwise show up later as hard-to-debug cross-language mismatches.

Parity tests in this directory:

- `ts_payload_parity`: emits canonical JSON vectors for lifecycle and helper
  payload construction, including genesis helpers, push, deploy, install,
  create-account, and faucet transfer payloads.
- `ts_signing_parity`: emits canonical JSON vectors for signer derivation and
  external activation signing so TypeScript can verify key derivation, signable
  bytes, signatures, and serialized signed activations match Rust.
- `ts_runtime_defaults_parity`: emits the Rust-owned runtime defaults shared by
  the SDKs so TypeScript can verify protocol/header/derivation defaults stay aligned.

## `ts_payload_parity`

This parity test printer emits the Rust-authored TypeScript SDK lifecycle and
helper vectors as JSON, including:

- genesis helper outputs
- plain activation payload bytes for a normal contract call
- push/deploy/install payload bytes
- decoded component/code/root identifiers
- create-account and faucet payload bytes

How to run:

```bash
cargo run -p client-sdk --bin ts_payload_parity --quiet
```

Arguments:

- none

Prerequisites:

- run from the `metacomputer/` workspace root so the pinned Rust toolchain is used
- the `client-sdk` crate and its workspace dependencies must compile locally

Side effects:

- writes the JSON payload to `stdout`
- does not write files
- does not contact external services

Termination behavior:

- exits on its own immediately after printing the JSON payload

## `ts_signing_parity`

This parity test printer emits the Rust signing snapshot as JSON, including the
derived public key, entity ID, signable buffer, activation ID, signature, and
signed activation bytes for both the fixture private key and mnemonic signer.

How to run:

```bash
cargo run -p client-sdk --bin ts_signing_parity --quiet
```

Arguments:

- none

Prerequisites:

- run from the `metacomputer/` workspace root so the pinned Rust toolchain is used
- the `client-sdk` crate and its workspace dependencies must compile locally

Side effects:

- writes the JSON payload to `stdout`
- reads the local `test-vectors/gen_signer_vectors.json` fixture at runtime
- does not write files
- does not contact external services

Termination behavior:

- exits on its own immediately after printing the JSON payload

## `ts_runtime_defaults_parity`

This parity test printer emits the Rust-owned runtime defaults used by both
SDKs, including the RPC protocol header/version, default external-activation
header fields, default valid-until-block, and the default BIP-44 derivation
path.

How to run:

```bash
cargo run -p client-sdk --bin ts_runtime_defaults_parity --quiet
```

Arguments:

- none

Prerequisites:

- run from the `metacomputer/` workspace root so the pinned Rust toolchain is used
- the `client-sdk` crate and its workspace dependencies must compile locally

Side effects:

- writes the JSON payload to `stdout`
- does not write files
- does not contact external services

Termination behavior:

- exits on its own immediately after printing the JSON payload
