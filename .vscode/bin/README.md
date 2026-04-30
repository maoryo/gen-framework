# VS Code cargo wrapper

This directory contains the lightweight `cargo` shim used by the bundled VS Code
workspace settings.

## `cargo`

Purpose:

- forwards IDE-triggered Cargo invocations to
  `../../scripts/cargo-with-local-validator.sh`
- ensures Rust Analyzer run/debug actions use the same validator-aware flow as
  manual shell commands

How it is used:

- `.vscode/settings.json` prepends this directory to the runnable `PATH`
- Rust Analyzer then resolves `cargo` to this wrapper instead of the system
  Cargo binary

Usage:

```bash
.vscode/bin/cargo <cargo-args...>
```

Examples:

```bash
.vscode/bin/cargo test -p my-contract-tests -- --nocapture
.vscode/bin/cargo clippy --workspace --all-targets
```

Behavior:

- resolves `SCRIPT_DIR` from the wrapper location
- invokes `/bin/bash "${SCRIPT_DIR}/../../scripts/cargo-with-local-validator.sh" "$@"`
- forwards all original arguments unchanged

## `gen`

Purpose:

- resolves the real `gen` CLI binary from `GEN_CLI_PATH`, `~/bin/gen`,
  `~/.local/bin/gen`, or the current `PATH`
- gives rust-analyzer and generated build scripts a stable executable path that
  does not depend on editor-side `${env:...}` expansion

Side effects:

- none — the wrapper simply resolves and `exec`s the real `gen` binary
