# Changelog

<!--
All notable changes to gen-framework will be documented in this file.

The format is based on Keep a Changelog (https://keepachangelog.com/en/1.1.0/),
and this project adheres to Semantic Versioning (https://semver.org/spec/v2.0.0.html).

Guiding Principles:
- Changelogs are for humans, not machines.
- There should be an entry for every single version.
- The same types of changes should be grouped.
- Versions and sections should be linkable.
- The latest version comes first.
- The release date of each version is displayed.

Types of Changes:
- Added: for new features.
- Changed: for changes in existing functionality.
- Deprecated: for soon-to-be removed features.
- Removed: for now removed features.
- Fixed: for any bug fixes.
- Security: in case of vulnerabilities.

Use the [Unreleased] section to track changes that haven't been released yet.
Move them under a new version header when cutting a release.
-->

<!-- Add new version sections below this line, newest first. Use the format: ## [vX.Y.Z] - YYYY-MM-DD -->

## [Unreleased]

## [v0.10.0] - 2026-04-29

### Added

- Published the `contract-libs/example-contracts` workspace, including `example-tests`, to give framework users runnable end-to-end contract examples.
- Added the `gen-reserved-entities` crate with typed helpers for reserved framework entities such as the faucet, fungible token, and governance contracts.

### Changed

- Refreshed the exported framework preview bundle to ship the latest shared crates, generated modules, helper scripts, and example contracts from `main`.
- Updated `init-contract` generated test scaffolding to better align with repository linting expectations during local development.

### Fixed

- Fixed ABI resolution for local-path dependencies so contracts depending on another local Gen project keep a single `gen-contract-metadata` identity during resolver builds.
- Reduced noisy Clippy diagnostics in generated `build.rs` and environment helpers for `init-contract` test crates.

## [v0.9.0] - 2026-03-17

### Fixed

- Fixed VS Code Rust Analyzer and Flycheck failures caused by stripped `PATH` handling in Gen Framework cargo wrapper scripts.

## [v0.8.0] - 2026-03-16

### Added

- **gen-crypto crate** — ECDSA (secp256k1, recoverable signatures) and EdDSA (Ed25519) key pairs, signing, verification; BIP-44 HD derivation; keccak256 and SHA-256 hashers
- `getCurrentBlockIndex` RPC method (`gen_getCurrentBlockIndex`) returning the latest finalized block index
- Local validator scripts: `cargo-with-local-validator.sh`, `ensure-local-validator.sh`, `test-with-local-validator.sh`, `genie-build.sh`
- VSCode configuration with cargo shim for transparent local validator integration
- Docker image build support (`build_docker_image`) in `install.sh`
- Stale artifact cleanup in `genie build` — automatically removes leftover `.o` and `.abi.json` files from modules that no longer exist after renames

### Changed

- **Entity Manager → Account rename** across the entire framework: `EntityManagerClient` → `AccountClient`, `entity_manager` module → `account`, `ENTITY_MANAGER_*` constants → `ACCOUNT_*`, `entity_manager_for()` → `account_for()`, `entity_manager_component_id()` → `account_component_id()`
- **Contract macro client API split**: `client(dest)` scoped to same-component type, `contract_client(dest)` for full contract routing, `root_client()` convenience for root component access
- `run_trace` RPC renamed to `simulate_activation` (`RunTraceRequest` → `SimulateActivationRequest`, `RunTraceJsonResponse` → `SimulateActivationResponse`, `RunTraceActivationResponse` → `SimulationActivationResult`)
- `send_activation` RPC renamed to `submit_activation` across the client API
- Devcontainer updated with `GEN_VALIDATOR_MODE=external`, `VALIDATOR_RPC_URL`, and PATH preference for `.vscode/bin`
- `install.sh` refactored with Docker image building and improved asset download/checksum verification
- gen-test-tools supports `GEN_VALIDATOR_MODE` for validator configuration

### Removed

- `GvmComponentIndex::ENTITY_MANAGER` variant (replaced by `ACCOUNT`)
- `is_entity_manager()` method on `GvmComponentHeader` (replaced by `is_account()`)

## [v0.7.0] - 2026-03-10

### Fixed

- Internal bugfixes

## [v0.6.0] - 2026-03-05

### Added

- `simulate_activation` RPC method (`gen_simulateActivation`) for simulating activations at an optional block height (defaults to the latest finalized block) with full BFS continuation tracing
- `EddsaSignature` type in vm-primitives for typed signature representation
- Changelog for tracking gen-framework release notes

### Changed

- Fungible token contract now uses typed self-refs (`Holder`) instead of raw `GvmComponentId` for mint and transfer destinations
- Fungible token issuer and holder installation no longer requires a `Metadata` parameter
- Cfg-gated `component_refs` and instance/implementation code generation out of RISC-V contract builds
- RPC method names switched to camelCase (`gen_getEntity`, `gen_submitActivation`, etc.) and spec bumped to v1.0.0
- `Transaction` renamed to `Trace` across the RPC layer (`TransactionId` → `TraceId`, `get_transaction` → `get_trace`)
- External activation wire format restructured — replaced `sender_entity_id`/`nonce`/`max_block` with `signer`/`signature`/`version`/`chain_id`/`valid_until_block`/`payload_encoding_version`
- `send_activation` RPC no longer takes a separate `signature` parameter (signature is now part of the activation payload)

## [v0.5.2] - 2026-03-04

### Added

- Optional release notes support to the release workflow
- Release notes are now read from `gen-framework/CHANGELOG.md` during `xtask release-gen-framework`
- `--include-release-notes` flag (default: `true`) on `release-gen-framework` xtask command
- `extract_release_notes` in xtask parses version-specific sections from this file
- `include_release_notes` checkbox in the GitHub Actions release UI

### Changed

- Workflow passes `--include-release-notes=<true|false>` through to xtask
