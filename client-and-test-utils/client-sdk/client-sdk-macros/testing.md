# Testing `client-sdk-macros`

This crate relies on procedural macro tests to guarantee that generated client modules stay stable and produce actionable compiler errors. Everything runs with a single command:

```shell
cargo test -p client-sdk-macros --lib
```

That invocation runs both the unit/snapshot suite as well as the compile-fail (`trybuild`) UI tests.

## Test Suite Overview

- **Unit & Snapshot tests (`src/tests.rs`)**
  These tests exercise the code generator directly. Many tests call helpers such as `render_module_from_fixture` and compare the pretty-printed tokens against `insta` snapshots stored in `tests/snapshots`. The inputs live under `tests/fixtures/*.abi.json`. Additional unit tests cover edge cases for identifier sanitisation, tuple/return generation, and error reporting.

- **Snapshot coverage guard**
  `test_all_fixtures_have_snapshot_tests` ensures every fixture (except items listed in `SNAPSHOT_EXCLUSIONS`) has a corresponding case in `FIXTURE_CASES`. This prevents stale fixtures or forgotten snapshots from silently drifting.

- **Compile-fail UI tests (`tests/ui`)**
  `trybuild` drives Rustc to compile macros against intentionally broken inputs (e.g. missing literal paths, invalid JSON). Each test has a `.rs` source and a companion `.stderr` file with the expected compiler diagnostics. Supporting modules that multiple tests need live under `tests/ui/support`.

## Adding or Updating Tests

### Snapshot-based tests

1. Add or modify an ABI fixture in `tests/fixtures/foo.abi.json`.
2. Register the new case in the `FIXTURE_CASES` array inside `src/tests.rs` (include the fixture name, module name, and the desired snapshot stem).
3. Run `INSTA_UPDATE=always cargo test -p client-sdk-macros --lib` to write or refresh the snapshot under `tests/snapshots/*.snap`.
4. Inspect the diff and keep only deterministic, reviewer-friendly changes. Use `cargo insta review` if you prefer the interactive workflow.

### Unit tests

- Add new `#[test]` functions to `src/tests.rs`. Reuse helpers like `module_config`, `render_module_from_fixture`, or `sample_method` to keep the tests concise.

### UI compile-fail tests

1. Create `tests/ui/my_case.rs` that invokes the macro in the failing manner you want to guard.
2. Run `cargo test -p client-sdk-macros --lib ui` to verify the test fails with expected errors.
3. Optionally run `TRYBUILD=overwrite cargo test -p client-sdk-macros --lib ui` to generate/update the `.stderr` file for documentation purposes.
4. Review the `.stderr` file for completeness.

### Snapshot exclusions

- If a fixture cannot produce a stable snapshot (for example, because it exercises error paths that change frequently), add its stem to `SNAPSHOT_EXCLUSIONS` in `src/tests.rs`. Document the reason in-code so future contributors know whether it is safe to remove.

## CI Expectations

- All changes touching the macro should run `cargo test -p client-sdk-macros --lib`.
- When snapshots change, include the updated files from `tests/snapshots` in the same commit so reviewers see the before/after diff.
- The first build can be slow due to proc-macro dependencies, so allow plenty of time when running tests in a fresh environment.
