# Smart Contract Onboarding

**[Gen Framework](../README.md)** &nbsp;›&nbsp; **Onboarding** &nbsp;›&nbsp; Smart Contracts

> **Other guides:** [Client SDK](CLIENT_SDK.md) &nbsp;·&nbsp; [CLI](CLI.md)

This guide takes you from a clean machine to a working smart contract built and tested
locally. It assumes you have already completed the shared setup in the
[Gen Framework README](../README.md#setup) — i.e. you have the `gen` binary on your
`PATH`, Rust installed, and (for contract development) the RISC-V toolchain.

If you are inside an exported devcontainer bundle, all of the prerequisites are already
available inside the container.

## Contents

- [Prerequisites](#prerequisites)
- [Initialize a Contract](#initialize-a-contract)
- [Build and Test](#build-and-test)
- [Recommended Test Workflows](#recommended-test-workflows)
- [Troubleshooting](#troubleshooting)
- [Further Reading](#further-reading)

## Prerequisites

- Shared setup from the [framework README](../README.md#setup) is complete.
- The `gen` binary is on your `PATH` — verify with `gen --version`.
- The RISC-V toolchain is installed (handled automatically by `install.sh` and inside
  the devcontainer). Required to compile contracts to GVM artifacts.

## Initialize a Contract

`gen genie init-contract` writes workspace dependencies (`genie`, `client-sdk`,
`gen-test-tools`, etc.) into the generated `Cargo.toml`. What else it does
depends on the directory you run it from:

- **Inside an exported devcontainer bundle root** — the bundle already ships
  with the IDE integration (`.vscode/`) and helper scripts (`scripts/`).
  `init-contract` detects the bundle and scaffolds the shared workspace **in
  place**, plugging your contract into the existing layout.
- **Inside an existing Genie workspace root** — adds the new contract and its
  test crate as workspace members. IDE integration and scripts are reused if
  already present.
- **Anywhere else (e.g. a fresh directory created by Flow 2 of the setup)** —
  creates a new nested workspace directory named after the contract (for
  example `my-contract/`) and scaffolds the IDE integration (`.vscode/`) and
  helper scripts (`scripts/`) itself, so no extra setup is needed beyond the
  shared `gen` binary install.

### Pin to a specific framework version (recommended for reproducibility)

```bash
gen genie init-contract \
  --name my-contract \
  --components 2 \
  --gen-framework-path https://github.com/gen-bc/gen-framework-preview#v0.14.0
```

To list available release versions (tags):

```bash
gh release list -R gen-bc/gen-framework-preview
```

Avoid floating references (`#main` or no ref) for production projects, because
generated dependencies can change unexpectedly over time.

## Build and Test

If `init-contract` created a nested workspace, change into that generated directory
first. If it scaffolded a devcontainer/shared workspace in place, the current
directory is already the workspace root.

```bash
# Only needed for nested workspaces
cd my-contract

# From the workspace root
gen genie build my-contract
```

The build emits the contract bundle and module manifest under `target/genie/`. The
manifest (e.g. `target/genie/my_contract_modules.json`) is the artifact you pass to
`gen client push` later, and the same JSON other tools (the [Client SDK](CLIENT_SDK.md))
read to generate typed clients.

To run tests:

```bash
cargo test -p my-contract-tests
```

By default the test fixture starts a validator subprocess for each test run and tears
it down when it finishes — no extra setup required. The IDE integration and helper
scripts improve on this by keeping a single validator running across runs (see
[Recommended Test Workflows](#recommended-test-workflows)).

## Recommended Test Workflows

`init-contract` scaffolds `.vscode/` and `scripts/` so the workflows below work out of
the box (the devcontainer bundle includes the same files).

| Environment | Recommended workflow | Notes |
|-------------|----------------------|-------|
| VS Code / Cursor | Click **Run Test** or **Debug** on any `#[test]`, or use the Run and Debug panel entries | The `.vscode/bin/cargo` shim starts a local validator automatically via `scripts/ensure-local-validator.sh` |
| Terminal | `./scripts/test-with-local-validator.sh -p my-contract-tests` | Same as the IDE flow: starts a background validator, sets `GEN_VALIDATOR_MODE=external`, runs `cargo test` |
| Docker (test-container) | `GEN_VALIDATOR_MODE=test-container cargo test -p my-contract-tests` | Requires `gen-cli:latest` image; `install.sh` builds it automatically when Docker is reachable |
| Manual | Run `gen service validator local` in one terminal, then `GEN_VALIDATOR_MODE=external cargo test -p my-contract-tests` in another | Full control; no helper scripts needed |

## Troubleshooting

- **`cargo test` in the devcontainer fails because the validator is unavailable**
  - The bundled devcontainer exports `GEN_VALIDATOR_MODE=external`.
  - IDE test/debug buttons should start the validator automatically through the cargo wrapper.
  - Direct shell `cargo test` should also use the wrapper because the devcontainer PATH prefers `.vscode/bin`.
  - If you bypass that PATH ordering, start the validator first with `./scripts/ensure-local-validator.sh`.
- **Docker is installed but tests still fall back to subprocess mode**
  - Make sure the Docker daemon is running.
  - Make sure `gen-cli:latest` exists locally. Re-run `install.sh` if needed.
- **You want deterministic mode selection**
  - Set `GEN_VALIDATOR_MODE` explicitly to `external`, `test-container`, or `subprocess`.
- **You are not using VS Code**
  - Use `./scripts/test-with-local-validator.sh` instead of relying on editor tasks.

## Further Reading

- [`contract-libs/example-contracts/README.md`](../contract-libs/example-contracts/README.md) — 12-step guided tutorial from a root contract to cross-contract composition.
- [`contract-libs/genie/README.md`](../contract-libs/genie/README.md) — Genie SDK reference: components, roles, storage, async messaging.
- [`contract-libs/genesis-framework/README.md`](../contract-libs/genesis-framework/README.md) — Genesis primitives (fungible token and friends).
- [`client-and-test-utils/gen-test-tools/README.md`](../client-and-test-utils/gen-test-tools/README.md) — Validator modes, test fixtures, integration testing patterns.
- [`tools/cargo-genie/README.md`](../../tools/cargo-genie/README.md) — `cargo genie` build tool reference (alternative invocation surface to `gen genie`).

---

**[Gen Framework](../README.md)** &nbsp;›&nbsp; **Onboarding** &nbsp;›&nbsp; Smart Contracts

> **Other guides:** [Client SDK](CLIENT_SDK.md) &nbsp;·&nbsp; [CLI](CLI.md)
