# gen-test-tools

Testing utilities for Gen integration tests.

## Dependency policy

**Goal:** All workspace (path) dependencies of this crate should live under `gen-framework/` only—no dependencies on other folders in `metacomputer/` (e.g., `network/`, `execution/`).

- **Currently in gen-framework:** `gen-rpc-client`, `gen-digest`, `vm-primitives` (dev).
- **Current exception:** `client-sdk` (lives in `metacomputer/client-sdk/`). It is used for `EntityId`, `Client`, `HttpTransport`, `TokioSleepStrategy`, and `AmountInSubunits`. To satisfy the policy, either move `client-sdk` into gen-framework or introduce a gen-framework facade that re-exports the minimal types and that gen-test-tools will use instead.

External crates (e.g., `tokio`, `bytes`, `bon`) are fine; this policy applies only to workspace path dependencies.

## Overview

This crate provides utilities for writing integration tests against Gen validators:

- **TestSeed** - Deterministic seed for reproducible test entity generation
- **EntityFactory** - Factory for generating unique entity IDs
- **TestContext** - Main context object providing RPC client and entity factory
- **ValidatorSubprocess** - Manages a local validator subprocess
- **ValidatorContainer** - Manages a validator in a Docker container via testcontainers
- **ValidatorMode** - Enum representing validator execution modes
- **fixture::test_context** - rstest fixture for easy test setup

## Quick Start

The easiest way to write tests is using the `test_context` fixture:

```rust
use gen_test_tools::fixture::test_context;
use gen_test_tools::TestContext;
use rstest::rstest;

#[rstest]
#[tokio::test]
async fn my_test(#[future] test_context: TestContext) {
    let ctx = test_context.await;

    // Generate a new entity and bootstrap it
    let (entity_id, activation_id) = ctx
        .new_bootstrapped_entity()
        .await
        .expect("bootstrap should succeed");

    // Create an SDK client for the entity
    let client = ctx.sdk_client(entity_id);

    // Use the RPC client directly
    let http_client = ctx.http_client();
}
```

## Validator Modes

Control the validator mode via `GEN_VALIDATOR_MODE`:

| Mode | Value | Description |
|------|-------|-------------|
| Subprocess | `subprocess` (default) | Runs validator as a local subprocess |
| TestContainer | `test-container` | Runs validator in Docker via testcontainers |
| External | `external` | Connects to an already-running validator |

### Subprocess Mode (Default)

```bash
cargo test
# or explicitly:
GEN_VALIDATOR_MODE=subprocess cargo test
```

This mode starts a shared validator subprocess using `gen run-local-validator`.

### TestContainer Mode

```bash
# Build the Docker image first (from metacomputer directory)
docker build --target gen -t gen-cli:latest .

# Run tests with testcontainers
GEN_VALIDATOR_MODE=test-container cargo test
```

This mode provides better isolation by running the validator in Docker.

### External Mode

```bash
# Uses default RPC URL (http://127.0.0.1:30001)
GEN_VALIDATOR_MODE=external cargo test

# Or specify a custom URL
VALIDATOR_RPC_URL=http://my-validator:30001 GEN_VALIDATOR_MODE=external cargo test
```

Useful when testing against a specific validator deployment or keeping the validator running between test runs.

## Deterministic Entity Generation

Use `TestSeed` and `EntityFactory` for reproducible entity IDs:

```rust
use gen_test_tools::{TestSeed, EntityFactory};

let seed = TestSeed::new(12345);
let factory = EntityFactory::new(seed);

let entity_1 = factory.new_entity();
let entity_2 = factory.new_entity();
// entity_1 and entity_2 are deterministic based on the seed
```

To reproduce a failed test:

```bash
TEST_SEED=1234567890 cargo test
```

## Environment Variables

| Variable | Description | Default |
|----------|-------------|---------|
| `GEN_VALIDATOR_MODE` | Validator mode: `subprocess`, `test-container`, `external` | `subprocess` |
| `VALIDATOR_RPC_URL` | RPC endpoint URL for `external` mode | `http://127.0.0.1:30001` |
| `GEN_CLI_PATH` | Path to `gen` CLI binary | `gen` |
| `GEN_VALIDATOR_CONFIG` | Custom validator config file | CLI default |
| `GEN_CONTAINER_IMAGE` | Docker image name for `test-container` mode | `gen-cli` |
| `GEN_CONTAINER_TAG` | Docker image tag for `test-container` mode | `latest` |
| `TEST_SEED` | Fixed seed for deterministic entity generation | Random |
