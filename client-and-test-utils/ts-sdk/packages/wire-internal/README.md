# Internal Wire Primitives

`@gen/wire-internal` is the single source of truth for the TypeScript SDK's
low-level byte and Borsh primitives.

This package exists on purpose:

- We keep canonical Gen wire layout logic explicit and in-repo.
- We avoid duplicating byte/Borsh helpers across `@gen/signer` and
  `@gen/payloads`.
- Gen payload/signing parity is validated byte-for-byte against Rust, so keeping
  the wire layer explicit makes drift easier to audit and fix.

Serialization uses the `borsh` npm package (v2) with schema-driven encoding that
mirrors derived `BorshSerialize` in Rust. Deserialization retains a lightweight
`BorshReader` for cases that need manual offset tracking (e.g. trailing-bytes
validation, remaining-bytes extraction).

Why not generate this from Rust like the RPC client:

- RPC generation is schema-driven from OpenRPC and produces transport types.
- The wire layer here is runtime code used directly in browsers and Node for
  payload construction, signing, and decoding.
- ABI-driven code generation can build on top of these primitives, but it does
  not remove the need for a small, browser-safe canonical byte layer inside the
  TypeScript SDK.

Scope:

- byte helpers such as hex/base64 conversion and cloning
- schema-driven Borsh serialization via the `borsh` npm package
- a lightweight `BorshReader` for deserialization with offset control

Non-goals:

- high-level payload construction
- generated RPC types or clients
- hiding Gen-specific framing behind a generic serialization abstraction

This package is an internal implementation detail of the TS SDK. Public
consumer-facing APIs should continue to come from packages like `@gen/signer`,
`@gen/payloads`, and `@gen/client-sdk`.
