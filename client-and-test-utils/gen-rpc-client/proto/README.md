# Validator RPC Proto Schema

This directory contains the canonical protobuf schema for validator RPC transport definitions.

## Scope

The current schema mirrors the live Rust surface that exists today.

If the Rust JSON-RPC traits change, the proto definitions in this directory should be updated first and the JSON-RPC/OpenRPC adapters should follow.

## Layout

- `types.proto` contains shared value objects and reusable payload fragments
- `gen_rpc.proto` contains the public `GenRpc` service plus method messages
- `internal_gen_rpc.proto` contains the internal `InternalGenRpc` service plus method messages

## Mapping Conventions

- `u128` values are represented as `U128 { lo, hi }` using little-endian limb order
- `u64` values are represented as raw `uint64`
- Binary payloads are raw `bytes` on the protobuf wire
- IDs are wrapped `bytes` values on the protobuf wire
- Fixed-size `bytes` wrappers use `buf.validate` length rules where the underlying Rust type has a stable byte width
- JSON-RPC adapters remain responsible for backward-compatible wire encodings such as decimal strings, base64, hex strings, and bech32-derived strings
- ABI payloads and activation JSON payloads remain opaque JSON values for now via `google.protobuf.Value`

