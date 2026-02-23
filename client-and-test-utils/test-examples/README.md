# Gen Framework Test Examples

These tests are copies/adaptations of existing integration tests from Gen's closed-source repository, published here as runnable examples for framework partners.

## `event_parsing_from_blocks_test`

Demonstrates how to:
- deploy a fungible token contract with generated client bindings,
- execute mint/transfer/burn operations,
- poll blocks over RPC,
- parse events with `EventParser`,
- and build indexed token state from parsed user events.

## `genie_escrow_client_sdk_tests`

Demonstrates how to:
- deploy fungible token and escrow contracts with generated client bindings,
- install `local_escrow` via client-sdk,
- and validate escrow state through view entrypoints.

This example is migrated to validator execution via `gen-test-tools` (CLI-backed validator) and does not use `BlockchainMock`.

## Running

From this directory:

```bash
cargo test --test event_parsing_from_blocks_test
cargo test --test genie_escrow_client_sdk_tests
```

If `gen` is not on your `PATH`, set `GEN_CLI_PATH` to the CLI binary path before running tests.
