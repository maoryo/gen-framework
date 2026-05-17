# gen-test-tools

Testing utilities for Gen integration tests.

## Dependency policy

**Goal:** All workspace (path) dependencies of this crate should live under `gen-framework/` only—no dependencies on other folders in `metacomputer/` (e.g., `network/`, `execution/`).

- **Currently in gen-framework:** `gen-rpc-client`, `gen-digest`, `vm-primitives` (dev).
- **Current exception:** `client-sdk` (lives in `metacomputer/client-sdk/`). It is used for `EntityId`, `GenClient`, `GenSigner`, polling helpers, and `AmountInSubunits`. To satisfy the policy, either move `client-sdk` into gen-framework or introduce a gen-framework facade that re-exports the minimal types and that gen-test-tools will use instead.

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

    // Create a payload-first Gen client for SDK interactions
    let gen_client = ctx.gen_client().expect("Gen client creation should succeed");

    // Use the RPC client directly
    let json_rpc_client = ctx.json_rpc_client();
}
```

## Run and Debug panel entries

The bundled workspace also includes `.vscode/launch.json` with:

- `gen-framework: build contract`
- `gen-framework: run contract tests`

The contract-test launch entry uses plain `cargo test`, and the cargo wrapper
ensures or reuses the validator before tests begin. It remains useful as a
manual Run and Debug panel integration even though the inline Rust Analyzer
buttons use the same cargo-wrapper path directly.
The build launch entry uses `scripts/genie-build.sh`, which respects
`GEN_CLI_PATH` with a fallback to `gen`.

## IDE test and debug buttons

The bundled workspace settings also hook the Rust Analyzer **Run Test** and
**Debug** buttons into the shared-validator flow:

- `.vscode/bin/cargo` delegates to `scripts/cargo-with-local-validator.sh`
- `.vscode/settings.json` puts that wrapper first in the runnable PATH
- in the `.devcontainer`, the remote PATH also prefers the wrapper

As a result, IDE-triggered test and debug actions use the same validator-aware
Cargo entrypoint instead of bypassing the startup logic.

This integration is available when your repository includes the bundled
`.vscode/` and `scripts/` files (for example via the released `devcontainer.tar.gz`
bundle or by working directly in this repository).

## Shell workflow

For non-VS Code users, the same shared-validator flow is available via:

```bash
./scripts/test-with-local-validator.sh -p my-contract-tests
```

This wrapper:

1. runs `./scripts/ensure-local-validator.sh`
2. reuses the validator if it is already reachable
3. exports the environment for `external` mode
4. executes `cargo test` with your arguments

You can also run the bootstrap step directly:

```bash
./scripts/ensure-local-validator.sh
```

## Validator Modes

Control the validator mode via `GEN_VALIDATOR_MODE`.

| Mode | Value | Description |
|------|-------|-------------|
| Subprocess | `subprocess` (default) | Runs validator as a local subprocess |
| TestContainer | `test-container` | Runs validator in Docker via testcontainers |
| External | `external` | Connects to an already-running validator |

### Subprocess Mode

```bash
cargo test
# or explicitly:
GEN_VALIDATOR_MODE=subprocess cargo test
```

This mode starts a shared validator subprocess using `gen service validator local`.

### TestContainer Mode

```bash
# install.sh builds gen-cli:latest automatically when Docker is available
GEN_VALIDATOR_MODE=test-container cargo test
```

This mode provides better isolation by running the validator in Docker. The
expected image is `gen-cli:latest`, which `install.sh` now builds automatically
when Docker is installed and reachable.

### External Mode

```bash
# Uses default RPC URL (http://127.0.0.1:30001)
GEN_VALIDATOR_MODE=external cargo test

# Or specify a custom URL
VALIDATOR_RPC_URL=http://my-validator:30001 GEN_VALIDATOR_MODE=external cargo test
```

Useful when testing against a specific validator deployment or keeping the validator running between test runs.
This is the configured mode inside the bundled `.devcontainer` and IDE helper
flows, where a shared validator process is expected to be reused between test executions.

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

## Troubleshooting

- **Devcontainer + plain `cargo test` fails immediately**
  - The bundled devcontainer should route `cargo test` through the validator-aware cargo wrapper.
  - If your shell bypasses the bundled PATH ordering, start the validator first with `./scripts/ensure-local-validator.sh`.
- **Docker is installed but test-container mode is not selected**
  - Ensure the Docker daemon is reachable.
  - Ensure `gen-cli:latest` exists locally. `install.sh` builds it automatically when Docker is available.
- **Need deterministic behavior**
  - Set `GEN_VALIDATOR_MODE` explicitly.
