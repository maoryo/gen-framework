# Gen framework helper scripts

This directory contains shell helpers used by the bundled contract-development
workspace. They provide a consistent entrypoint for building contracts and for
running contract tests against a reusable local validator.

## Scripts

### `genie-build.sh`

Builds the current contract workspace by invoking `gen genie build`.

Usage:

```bash
./scripts/genie-build.sh <contract-directory-name>
```

Examples:

```bash
./scripts/genie-build.sh my-contract
GEN_CLI_PATH=/custom/path/gen ./scripts/genie-build.sh my-contract
```

Behavior:

- uses `GEN_CLI_PATH` when set
- falls back to `gen` from `PATH`
- replaces the current shell process with the `gen` CLI via `exec`

### `cargo-with-local-validator.sh`

Wraps `cargo` so test-oriented commands automatically ensure a local validator
is running before they execute.

Usage:

```bash
./scripts/cargo-with-local-validator.sh <cargo-args...>
```

Examples:

```bash
./scripts/cargo-with-local-validator.sh test -p my-contract-tests -- --nocapture
./scripts/cargo-with-local-validator.sh nextest run -p my-contract-tests
./scripts/cargo-with-local-validator.sh build
```

Behavior:

- for `cargo test` and `cargo nextest`, runs `ensure-local-validator.sh` first
- exports `GEN_VALIDATOR_MODE=external` by default unless already set
- exports `VALIDATOR_RPC_URL` by default unless already set
- resolves the real cargo binary using `GEN_REAL_CARGO_PATH` or the current `PATH`
- replaces the current shell process with the real cargo binary via `exec`

### `test-with-local-validator.sh`

Convenience wrapper around `cargo-with-local-validator.sh test`.

Usage:

```bash
./scripts/test-with-local-validator.sh <cargo-test-args...>
```

Example:

```bash
./scripts/test-with-local-validator.sh -p my-contract-tests -- --nocapture
```

Behavior:

- exports `GEN_VALIDATOR_MODE=external` by default unless already set
- exports `VALIDATOR_RPC_URL` by default unless already set
- forwards all remaining arguments to `cargo test`

### `ensure-local-validator.sh`

Starts or reuses a background local validator process and waits for it to become
ready on the configured RPC endpoint.

Usage:

```bash
./scripts/ensure-local-validator.sh
```

Optional environment variables:

- `VALIDATOR_RPC_URL` - RPC endpoint to probe, default `http://127.0.0.1:30001`
- `GEN_CLI_PATH` - path to the `gen` binary, default `gen`
- `GEN_VALIDATOR_CONFIG` - optional config path forwarded as `--config`
- `STATE_DIR` - directory for lock, PID, and log files, default `.gen-test-tools`
- `READY_TIMEOUT_IN_SECONDS` - readiness wait timeout, default `30`

Behavior and side effects:

- creates `STATE_DIR` when needed
- writes:
  - `local-validator.pid`
  - `local-validator.log`
  - `local-validator.lock`
- starts `gen service validator local` in the background with `nohup`
- uses a lock directory to avoid concurrent duplicate starts
- leaves the validator process running for later test reuse

Cleanup:

- stop the validator using the PID in `${STATE_DIR}/local-validator.pid`
- remove `${STATE_DIR}` if you want to clear the PID/log/lock files
