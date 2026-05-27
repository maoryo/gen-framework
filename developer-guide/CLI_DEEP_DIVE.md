# Gen CLI README

This document is a workflow-first guide for `gen` CLI usage.

It focuses on:
- practical end-to-end flows
- copy/paste-ready commands
- expected output shapes
- common failures and quick fixes

Use this alongside built-in help:

```bash
gen --help
gen client --help
gen client <subcommand> --help
```

Wallet-specific flows are documented in [WALLET.md](WALLET_DEEP_DIVE.md).

## Command Layout

`gen service validator local` and `gen service full-node local` run a manager + agent
in one process for dev/test. `gen service validator agent`,
`gen service validator manager`, `gen service full-node agent`, and
`gen service full-node manager` start the individual orchestrator processes for
production deployments. All six commands share the same config resolution. See
[Node Commands](#node-commands) below.

`gen wallet` contains the local wallet-management commands:
- `init`: Interactive setup flow for creating or importing a wallet and selecting storage mode.
- `create`: Generate a brand-new wallet with a fresh seed by default, or a mnemonic with `--mnemonic`.
- `import seed`: Import a wallet from a seed.
- `import mnemonic`: Import a wallet from a BIP-39 recovery phrase.
- `import private-key`: Import a wallet from a raw private key.
- `import encrypted`: Import a wallet from an encrypted export bundle.
- `list`: Show all wallets currently stored on disk.
- `show`: Display metadata for the active wallet or a selected wallet.
- `set-active`: Change which wallet is used by default for wallet-backed commands.
- `rename`: Rename an existing stored wallet.
- `remove`: Delete a stored wallet from the local wallet store.
- `export private-key`: Export raw private-key material.
- `export encrypted`: Export an encrypted wallet bundle.
- `build-activation`: Build a canonical unsigned activation for later signing or submission.
- `sign-activation`: Sign an unsigned activation and print the signed bytes for later submission.
- `submit-activation`: Submit already-signed activation bytes without using a wallet.
- `sign-and-submit-activation`: Sign and submit a pre-built unsigned activation with the selected wallet.
- `balance`: Query the default GEN balance (or a selected token) for the active or named wallet.
- `balances`: Query all token balances for the active or named wallet.
- `transfer`: Send tokens from the selected wallet holder to another entity holder, with a fresh activation tag generated on each submission.
- `faucet`: Fund an account from the faucet or create it without funding via `--create-account-only`. Funded requests generate a fresh activation tag automatically and default to the active wallet's account.

Use `gen wallet` when you want to manage wallets stored under `~/.gen/wallets`, inspect wallet identity material, or sign an unsigned activation before handing it off elsewhere.

`gen client` contains the validator RPC interaction commands:
- `get-activation`: Fetch execution details for a specific activation ID.
- `get-block`: Fetch block data by block identifier.
- `get-contract`: Fetch deployed contract metadata.
- `get-account`: Fetch account state and installed component information.
- `get-abi-by-contract-id`: Fetch all component ABIs for a deployed contract.
- `get-abi-by-contract-code-id`: Fetch all component ABIs for pushed contract code.
- `get-trace`: Fetch trace data for a specific trace ID.
- `get-component`: Fetch component metadata and ABI information for a specific component ID.
- `get-storage-at`: Read a raw storage value from a component at a specific key.
- `get-current-block-index`: Fetch the current finalized block index from the validator.
- `view`: Execute a read-only contract method call.
- `balance`: Query the GEN balance for a wallet or explicit entity.
- `balances`: Query all token balances for a wallet or explicit entity.
- `transfer`: Send GEN from the selected wallet holder to another entity holder.
- `build-activation`: Build a canonical unsigned activation with the selected wallet.
- `sign-activation`: Sign a canonical unsigned activation with the selected wallet.
- `sign-and-submit-activation`: Sign and submit a pre-built unsigned activation with the selected wallet.
- `submit-activation`: Submit already-signed activation bytes without using a wallet.
- `simulate-activation`: Dry-run a pre-built unsigned activation without submitting it to the network.
- `push`: Upload contract artifacts and produce a `contract_code_id`.
- `deploy`: Instantiate a contract from a pushed `contract_code_id`.
- `install`: Install a component or role from a deployed contract onto an entity.
- `faucet`: Fund an account from the faucet entity, or create it without funding via `--create-account-only`. Auto-creates the account if it does not exist.

Use `gen client` when you want to query validator state, run read-only calls, submit activations, or run wallet-backed write flows such as transfer, push, deploy, and install.

## Detached Activation Command Reference

The detached activation workflow splits write operations into explicit artifact stages:

1. `build-activation`: construct canonical unsigned bytes
2. `simulate-activation`: optionally dry-run those exact unsigned bytes
3. `sign-activation`: sign those bytes with a wallet
4. `sign-and-submit-activation`: shortcut for sign plus submit
5. `submit-activation`: submit already-signed bytes

Use these when you want a reviewable handoff between building, signing, and sending.

### `gen client build-activation [NAME]`

Build a canonical unsigned activation with the selected wallet.

Flags:
- `--wallet <NAME>`: select the wallet explicitly instead of using the active wallet
- `--component-id <COMPONENT_ID>`: target component ID when building from flags
- `--method <METHOD>`: contract method name when building from flags
- `--params <JSON_OBJECT>`: method parameters keyed by ABI parameter name
- `--args <JSON_ARRAY>`: method parameters in ABI parameter order
- `--request <JSON_OBJECT>`: inline request with `component_id`, `function`, and optional `params`
- `--request-file <PATH>`: file containing the same request JSON

Examples:

```bash
gen client build-activation alice --component-id grd@...,grd@... --method mint
gen client build-activation alice --request '{"component_id":"grd@...,grd@...","function":"mint","params":{"holder":"grd@...","amount":["1000"]}}'
gen client --json build-activation alice --request-file ./activation-request.json
```

Success output:
- human output prints wallet identity, component, function, activation ID, and the unsigned activation in hex
- JSON output includes `name`, `entity_id`, `public_key_hex`, `component_id`, `function`, `activation_id`, and `unsigned_activation_hex`

The returned `unsigned_activation_hex` value is the canonical artifact reused by `simulate-activation`, `sign-activation`, and `sign-and-submit-activation`.

Common errors:
- invalid build request JSON
- missing `--component-id` or `--method` when not using `--request`
- mixing `--request` or `--request-file` with flag-based inputs

### `gen client simulate-activation`

Dry-run a canonical unsigned activation without submitting it to the network.

Flags:
- `--unsigned-activation <HEX_OR_BASE64>`: inline unsigned activation text from `build-activation` (hex is the canonical CLI format)
- `--unsigned-activation-file <PATH>`: file containing unsigned activation text
- `--block-index <BLOCK_INDEX>`: optional finalized block index to simulate against

Examples:

```bash
gen client simulate-activation --unsigned-activation 0x...
gen client simulate-activation --unsigned-activation-file ./unsigned-activation.txt --block-index 42
gen client --json simulate-activation --unsigned-activation-file ./unsigned-activation.txt
```

Success output:
- human output prints the activation ID being simulated, target entity, and the simulation summary
- JSON output includes `activation_results`

Common errors:
- invalid unsigned activation encoding
- invalid `--block-index`
- transport failures while running the simulation

### `gen client sign-activation [NAME]`

Sign canonical unsigned activation bytes with the selected wallet.

Flags:
- `--wallet <NAME>`: select the wallet explicitly instead of using the active wallet
- `--unsigned-activation <HEX_OR_BASE64>`: inline unsigned activation text (hex is the canonical CLI format)
- `--unsigned-activation-file <PATH>`: file containing unsigned activation text
- `--activation-tag <U32>`: override the activation tag before signing to make an otherwise-identical activation unique

Examples:

```bash
gen client sign-activation alice --unsigned-activation 0x...
gen client sign-activation --unsigned-activation-file ./unsigned-activation.txt
gen client sign-activation alice --unsigned-activation-file ./unsigned-activation.txt --activation-tag 77
gen client --json sign-activation alice --unsigned-activation-file ./unsigned-activation.txt
```

Success output:
- human output prints wallet identity, activation ID, and the signed activation in hex
- JSON output includes `name`, `entity_id`, `public_key_hex`, `activation_id`, and `signed_activation_hex`

Common errors:
- invalid unsigned activation encoding
- selected wallet public key does not match the unsigned activation signer

### `gen client sign-and-submit-activation [NAME]`

Sign a pre-built unsigned activation with the selected wallet and submit it immediately.

Flags:
- `--wallet <NAME>`: select the wallet explicitly instead of using the active wallet
- `--unsigned-activation <HEX_OR_BASE64>`: inline unsigned activation text (hex is the canonical CLI format)
- `--unsigned-activation-file <PATH>`: file containing unsigned activation text
- `--activation-tag <U32>`: override the activation tag before signing to make an otherwise-identical activation unique
- `--no-wait`: return after submission without waiting for the activation result

Examples:

```bash
gen client sign-and-submit-activation alice --unsigned-activation 0x...
gen client sign-and-submit-activation --unsigned-activation-file ./unsigned-activation.txt --activation-tag 77 --no-wait
gen client --json sign-and-submit-activation alice --unsigned-activation-file ./unsigned-activation.txt
```

Success output:
- human output prints the target, a send confirmation, and the activation ID
- JSON output includes `activation_id`, `status`, and `outcome_result`

Common errors:
- invalid unsigned activation encoding
- selected wallet public key does not match the unsigned activation signer
- transport failures while sending the signed activation

### `gen client submit-activation`

Submit already-signed activation bytes without using a wallet.

Flags:
- `--signed-activation <HEX_OR_BASE64>`: inline signed activation text
- `--signed-activation-file <PATH>`: file containing signed activation text
- `--no-wait`: return after submission without waiting for the activation result

Examples:

```bash
gen client submit-activation --signed-activation 0x...
gen client submit-activation --signed-activation-file ./signed-activation.txt
gen client --json submit-activation --signed-activation-file ./signed-activation.txt --no-wait
```

Success output:
- human output prints a send confirmation and the activation ID
- JSON output includes `activation_id`, `status`, and `outcome_result`

Common errors:
- invalid signed activation encoding
- transport failures while sending the activation

## Node Commands

These commands start orchestrator processes. Use `gen <command> --help` for
per-command details (env var, default config path, flags).

| Command | Purpose |
|---------|---------|
| `service validator local` | Manager + agent in one process (dev/test) |
| `service full-node local` | Manager + agent in one process (dev/test) |
| `service validator agent` | Standalone validator agent |
| `service validator manager` | Standalone validator manager |
| `service full-node agent` | Standalone full-node agent |
| `service full-node manager` | Standalone full-node manager |

All six share the same config resolution (highest precedence wins):

1. `--embedded-config` — use the default config compiled into the binary
2. `-c <path>` — explicit file path
3. Env var (e.g. `VALIDATOR_AGENT_CONFIG`) — treated as a file path
4. Default path on disk — if not found, fall back to the embedded config and log that the fallback happened

Use `--print-embedded-config` to dump the compiled-in default to stdout:

---

## Install and Run

Build from source (from `metacomputer/`):

```bash
cargo build --release --package gen-cli
```

Binary path:

```text
metacomputer/target/release/gen
```

You can also run through cargo:

```bash
cargo gen --help
```

## Global Client Options

All `gen client` subcommands support:

- **Required**: none (global)
- **Optional**:
  - `--rpc-url`, `-s` (override the resolved RPC server URL)
  - `--json`, `-j` (single JSON envelope output)
  - `--header NAME=VALUE` (repeatable default HTTP header override)

Example:

```bash
gen client --rpc-url http://127.0.0.1:30001 --json get-account --account grd@1...
```

## Client RPC Config

`gen client` resolves its RPC settings from three sources, highest precedence first:

1. command-line flags such as `--rpc-url` and `--header`
2. local CLI client config file at `~/.gen/client_config.yml`
3. built-in defaults

Built-in defaults are:

- `rpc_url: http://127.0.0.1:30001`
- the shipped `x-gen-protocol-version` header

### Config File

```text
~/.gen/client_config.yml
```

Expected YAML shape:

```yaml
client:
  rpc_url: "http://127.0.0.1:30001"
  headers:
    authorization: "Bearer <token>"
    x-other-custom-header: "value"
```

Notes:
- The persisted CLI config type is separate from the runtime RPC transport config.
- Header names live under `client.headers` as a flat string-to-string map.
- The default RPC URL lives under `client.rpc_url`.
- Unknown YAML fields are rejected. For example, `client.header` is invalid;
  the key must be `client.headers`.
- Command-line `--rpc-url` overrides `client.rpc_url`.
- Command-line `--header` values are merged on top of the file config and win
  for duplicate header names.
- The spaced form must be quoted in most shells:
  `--header "Authorization: Bearer <token>"`.
- The unspaced form also works:
  `--header authorization=Bearer\ <token>`.
- `gen client` injects the current shipped
  `x-gen-protocol-version` header automatically, so users normally do not need
  to set it manually in the config file.

Example file:

```yaml
client:
  rpc_url: "https://devnet.example"
  headers:
    authorization: "Bearer dev-token"
    x-environment: "staging"
```

Example override from the command line:

```bash
gen client \
  --rpc-url http://127.0.0.1:30001 \
  --header "authorization: Bearer override-token" \
  get-current-block-index
```

### Config Commands

Use `gen config` to inspect and update the persisted CLI client config:

```bash
gen config init
gen config path
gen config show
gen config set rpc-url https://devnet.example
gen config set header authorization "Bearer dev-token"
gen config unset rpc-url
gen config unset header authorization
```

`gen config show` prints the effective CLI client RPC config after defaults are applied.

## JSON Output Envelope

When `--json` is set, all `gen client` commands return a single envelope.
This mode is designed for automation and reliable stdout parsing (for scripts, CI, and tests).
By contrast, normal mode is optimized for humans: it prints real-time progress and execution updates as they happen.

Hex values emitted by wallet-facing and detached-activation JSON fields use a `0x` prefix. This
includes fields such as `public_key_hex`, `private_key_hex`, `seed_hex`,
`unsigned_activation_hex`, and `signed_activation_hex`.

Success:

```json
{
  "ok": true,
  "command": "<subcommand-name>",
  "timestamp": "2026-02-22T11:58:25.985110Z",
  "result": { "...command-specific..." }
}
```

Error:

```json
{
  "ok": false,
  "command": "<subcommand-name>",
  "timestamp": "2026-02-22T11:58:25.985110Z",
  "error": "<message>",
  "code": "<exit-code-name>"
}
```

## Declarative Command Reference (Client)

### Read and Debug

#### `get-activation`
- **Required**: `--activation-id <activation-id>`

What this command does:
- Fetches full activation execution details by activation id.
- Useful to verify final status and inspect continuations/events after async operations.

Example:

```bash
gen client --json get-activation --activation-id 0x57dfbf81b8dddaaa10d0489f2dfb9372497dbd2f5a88464a4804008777e5461d2925a200b8210a504baf40c869b53d2d0dd59a9c7f85254a3db9849e8838aff3
```

Expected output:

```json
{"command":"get-activation","ok":true,"result":{"activation":{"activation":{},"activation_type":"","continuations":["0x77b6dc02e84e1e9e76971ae9da58156a2ca772d17bfe518cd3bff039ac747e042925a200b8210a504baf40c869b53d2d0dd59a9c7f85254a3db9849e8838aff3"],"end_block":"10","events":[{"event_name":"AsyncEntrypointCall","event_type":"GvmKernel","operation_index":0,"payload":"AQL/7b+RRpwHShXxnYt4NBPCevMJtZidFdSr60/2RX+sMgQAAABtaW50KSWiALghClBLr0DIabU9LQ3Vmpx/hSVKPbmEnog4r/MBAAAAAgAAACklogC4IQpQS69AyGm1PS0N1Zqcf4UlSj25hJ6IOK/zAQAAACklogC4IQpQS69AyGm1PS0N1Zqcf4UlSj25hJ6IOK/zAQAAAAEAAACEAAAABHMPdQ3s2iTrQRfZKn95FzBAD+Ou7mCCLn7hFGT/b3cAAAAAAQAAACklogC4IQpQS69AyGm1PS0N1Zqcf4UlSj25hJ6IOK/zAQAAACklogC4IQpQS69AyGm1PS0N1Zqcf4UlSj25hJ6IOK/zAQAAAAIAAAAAEKXU6AAAAAAAAAAAAAAAACklogC4IQpQS69AyGm1PS0N1Zqcf4UlSj25hJ6IOK/z","timestamp":"2025-01-01T00:00:00.100+00:00","version":1},{"event_name":"ExecutionYield","event_type":"GvmKernel","operation_index":0,"payload":"AQT/7b+RRpwHShXxnYt4NBPCevMJtZidFdSr60/2RX+sMoBSAAAAAAAAAQ==","timestamp":"2025-01-01T00:00:00.100+00:00","version":1}],"from":"0x0000000000000000000000000000000000000000000000000000000000000000","gas_used":{"cpu":"0","network":"0","storage_io":"0"},"parent_activation":null,"start_block":"10","status":"success","to":"0x2925a200b8210a504baf40c869b53d2d0dd59a9c7f85254a3db9849e8838aff3"}},"timestamp":"2026-03-04T14:18:32.202539Z"}
```

#### `get-account`

- **Required**: `--account grd@1...`
- **Optional**: `--expanded-info`

What this command does:
- Fetches current account state by `GvmAccount` (bech32m, HRP `grd@`).
- Useful to inspect owner and installed components for validation/debugging.
- `--expanded-info` includes richer component/header details.

```bash
gen client --json get-account --account grd@1...
```

What `--expanded-info` adds (vs regular mode):
- detailed component header fields (version/index/contract/component code id)
- richer per-component structure useful for debugging wiring/ownership/indexing
- additional metadata that is typically omitted in the compact/default account view

#### `get-trace` // TODO(GVM-850) - Complete get-trace test coverage and doc/readme sections
- **Required**: `--trace-id <trace-id>`
- **Optional**: `--expanded-info`

```bash
gen client --json get-trace --trace-id 0x<trace_id_hex>
```

#### `get-component`
- **Required**: `--gvm-component-id <component-id>`

What this command does:
- Fetches a specific component by component id.
- Returns component metadata (component id, owner) and ABI details (methods, events, errors, types).
- Useful for understanding callable methods/signatures and debugging component wiring.

```bash
gen client --json get-component --gvm-component-id grd@...
```

Example:

```bash
gen client --json get-component --gvm-component-id grd@19yj6yq9cyy99qja0gryxndfa95xatx5u07zj2j3ahxzfazpc4lesyqqqqqk34cpd,grd@19yj6yq9cyy99qja0gryxndfa95xatx5u07zj2j3ahxzfazpc4leszqqqqqmsdjvr,grd@19yj6yq9cyy99qja0gryxndfa95xatx5u07zj2j3ahxzfazpc4leszqqqqqmsdjvr,grd@1qyqqqqqj6jdqp
```

Expected output:

```json
{"command":"get-component","ok":true,"result":{"abi":{"V1":{"contract_name":"my_contract","encoding":"Borsh","module_name":"default","component_type_index":0,"contract_version":"1.0.0","methods":[{"name":"set_empty","access_modifier":"public","params":[{"name":"value","type":{"named":"Empty"}}],"returns":[],"is_async":false},{"name":"get_empty","access_modifier":"view","params":[],"returns":[{"name":"value","type":{"named":"Empty"}}],"is_async":false}],"types":[{"name":"Empty","docs":[],"def":{"struct":{"fields":[]}}}]}}},"timestamp":"2026-03-04T14:18:32.204832Z"}
```

### Contract Lifecycle

Contract lifecycle is a staged workflow where each step produces an output used by the next step.
Run these in order:

1. `push` -> publish artifact bundle, get `contract_code_id`
2. `deploy` -> instantiate contract from `contract_code_id`, get `contract`
3. `install` -> install a role/component from `contract` on an account, get `component_id`
4. `build-activation` -> construct a canonical unsigned activation for the state-changing method call
5. `sign-and-submit-activation` -> sign that activation with the selected wallet and submit it
6. `view` -> execute read-only methods on installed components

Why this structure exists:
- Separates code publication from contract instantiation and role installation.
- Supports reusing one pushed code bundle for multiple deploys/accounts.
- Keeps operational boundaries clear (publish code vs configure roles vs interact).

Step-specific details are documented in each subsection below.

#### `push`

- **Required**:
  - `--account grd@1...`
  - `--file <path/to/*_modules.json>`

What this step does:
- Uploads contract module artifacts (from the manifest) to chain storage.
- Produces a `contract_code_id` that identifies the uploaded code bundle.
- Validates that artifacts can be read and packaged before any deployment happens.

This is needed before `deploy`:
- `deploy` does not accept raw artifact files.
- `deploy` requires a previously created `contract_code_id` from `push`.
- In short: `push` publishes code; `deploy` instantiates that published code.

```bash
gen client --json push \
  --account grd@1... \
  --file metacomputer/gen-framework/contract-libs/genesis-framework/fungible-token/artifacts/fungible_token_modules.json
```

Expected `result` shape:

```json
{
  "activation_id": "0x...",
  "contract_code_id": "grd@..."
}
```

Example:

```bash
gen client push --account grd@1... --file path/to/contract/artifacts/my_contract.json
```

Expected output (normal output mode):

```text
Reading push configuration from: path/to/contract/artifacts/my_contract.json
  Contract: my_contract
✓ Loaded 3 artifact(s) from manifest
Sending push activation...
✓ Push activation sent successfully
Waiting for push to complete...
✓ Push completed successfully
  Activation ID: 0x3f52ffd26ce9bacb929901751b722676b92c92e571d9a77b54496206bd8b40c62925a200b8210a504baf40c869b53d2d0dd59a9c7f85254a3db9849e8838aff3
  Contract: my_contract (grd@19yj6yq9cyy99qja0gryxndfa95xatx5u07zj2j3ahxzfazpc4leszqqqqqmsdjvr)
  CodeIds: 3 module(s)

Use this ContractCodeId for deploy:
  contract_code_id: grd@19yj6yq9cyy99qja0gryxndfa95xatx5u07zj2j3ahxzfazpc4leszqqqqqmsdjvr
```

Expected output with `--json`:

```json
 {"command":"push","ok":true,"result":{"activation_id":"0x3f52ffd26ce9bacb929901751b722676b92c92e571d9a77b54496206bd8b40c62925a200b8210a504baf40c869b53d2d0dd59a9c7f85254a3db9849e8838aff3","contract_code_id":"grd@19yj6yq9cyy99qja0gryxndfa95xatx5u07zj2j3ahxzfazpc4leszqqqqqmsdjvr"},"timestamp":"2026-03-04T14:18:31.483865Z"}
```

#### `deploy`
- **Required**:
  - `--contract-code-id <contract-code-id>`
  - `--account grd@1...`
- **Optional**:
  - `--deploy-params '<json-object>'`

What this phase does:
- Creates a new contract instance from a previously pushed `contract_code_id`.
- Returns a concrete `contract` id and its `root_component_id`.

About deploy parameters:
- Each contract defines its own deploy signature (argument list and types).
- `--deploy-params` is the JSON object that maps parameter names to the contract's deploy arguments.
- This means the expected keys/types are contract-specific.

Example with a custom deploy signature:

Assume `my_contract` has:

```rust
pub async fn deploy(arg_1_string: String, arg_2_u8: u8)
```

Then deploy with params:

```bash
gen client --json deploy --contract-code-id grd@19yj6yq9cyy99qja0gryxndfa95xatx5u07zj2j3ahxzfazpc4leszqqqqqmsdjvr --account grd@1... --deploy-params '{"arg_1_string":"My String","arg_2_u8":42}'
```

Expected output:

```json
{"command":"deploy","ok":true,"result":{"activation_id":"0x2372fa9a395e8322cf8b6f0bbe0de282618a4f6039ff6ac1aad66da88d1fb75c2925a200b8210a504baf40c869b53d2d0dd59a9c7f85254a3db9849e8838aff3","contract":"grd@19yj6yq9cyy99qja0gryxndfa95xatx5u07zj2j3ahxzfazpc4leszqqqqqmsdjvr","root_component_id":"grd@19yj6yq9cyy99qja0gryxndfa95xatx5u07zj2j3ahxzfazpc4leszqqqqqmsdjvr,grd@19yj6yq9cyy99qja0gryxndfa95xatx5u07zj2j3ahxzfazpc4leszqqqqqmsdjvr,grd@19yj6yq9cyy99qja0gryxndfa95xatx5u07zj2j3ahxzfazpc4leszqqqqqmsdjvr,grd@1qqqqqqqrrzp3j"},"timestamp":"2026-03-04T14:18:31.599983Z"}
```

#### `install`
- **Required**:
  - `--contract <contract-id>`
  - `--account grd@1...`
  - `--component-type-index <u32>`
- **Optional**:
  - `--install-params '<json-object>'`

What this phase does:
- Installs a specific component/role from the deployed contract on a target account.
- Contracts can include multiple component types (root + additional roles/components).
- This step is typically needed for non-root components; root is created as part of deploy.

Example:

```bash
gen client --json install --contract grd@19yj6yq9cyy99qja0gryxndfa95xatx5u07zj2j3ahxzfazpc4leszqqqqqmsdjvr --account grd@1... --component-type-index 1
```

Expected output:

```json
{"command":"install","ok":true,"result":{"activation_id":"0x049a83e40826b11f6de257a0caf7e159fa503e88bd73a12fa9a8bd6a38d2dba02925a200b8210a504baf40c869b53d2d0dd59a9c7f85254a3db9849e8838aff3","component_id":"grd@19yj6yq9cyy99qja0gryxndfa95xatx5u07zj2j3ahxzfazpc4lesyqqqqqk34cpd,grd@19yj6yq9cyy99qja0gryxndfa95xatx5u07zj2j3ahxzfazpc4leszqqqqqmsdjvr,grd@19yj6yq9cyy99qja0gryxndfa95xatx5u07zj2j3ahxzfazpc4leszqqqqqmsdjvr,grd@1qyqqqqqj6jdqp"},"timestamp":"2026-03-04T14:18:31.709995Z"}
```

### Interaction

#### Detached activation flow for state-changing calls

Use the detached activation commands documented earlier in this README:

1. `build-activation` to construct canonical unsigned bytes for the target component and method
2. optional `simulate-activation` if you want to dry-run those exact bytes first
3. `sign-and-submit-activation` to sign with the selected wallet and submit

Example:

Assume your contract function is:

```rust
#[owner]
pub async fn my_function(&self, arg_1_amount: AmountInSubunits, arg_2_string: String)
```

Build the unsigned activation:

```bash
gen client --json build-activation --wallet alice --component-id grd@19yj6yq9cyy99qja0gryxndfa95xatx5u07zj2j3ahxzfazpc4lesyqqqqqk34cpd,grd@19yj6yq9cyy99qja0gryxndfa95xatx5u07zj2j3ahxzfazpc4leszqqqqqmsdjvr,grd@19yj6yq9cyy99qja0gryxndfa95xatx5u07zj2j3ahxzfazpc4leszqqqqqmsdjvr,grd@1qyqqqqqj6jdqp --method my_function --params '{"arg_1_amount":["1000000000000"],"arg_2_string":"My String Argument"}'
```

Then sign and submit it:

```bash
gen client --json sign-and-submit-activation --wallet alice --unsigned-activation-file ./unsigned-activation.txt
```

Use `--activation-tag <u32>` on `sign-activation` or `sign-and-submit-activation` when you need
to make an otherwise-identical activation unique.

#### `view`
- **Required**:
  - `--component-id <component-id>`
  - `--method <method-name>`
- **Optional**:
  - `--params '<json-object>'`

What this phase does:
- Executes a read-only contract function (no state changes).
- In JSON mode, output includes both:
  - raw return bytes (`result.bytes`)
  - decoded typed value (`decoded`)

Example:

Assume:

```rust
#[view]
pub fn my_view_function(&self) -> Result<AmountInSubunits>
```

Call:

```bash
gen client --json view --component-id grd@1q3es7agdandzf66pzlvj5lmezucyqrlr4mhxpq3w0ms3ge8ldamszqqqqqrgx4g2,grd@19yj6yq9cyy99qja0gryxndfa95xatx5u07zj2j3ahxzfazpc4leszqqqqqmsdjvr,grd@19yj6yq9cyy99qja0gryxndfa95xatx5u07zj2j3ahxzfazpc4leszqqqqqmsdjvr,grd@1qgqqqqqgcte6a --method my_view_function
```

Expected output:

```json
{"command":"view","ok":true,"result":{"decoded":["600000000000"],"result":{"bytes":"AHDJsosAAAAAAAAAAAAAAA=="}},"timestamp":"2026-03-04T14:18:32.206850Z"}
```

### Account Bootstrap

#### `faucet`

Submits either a faucet-signed `Account::create_entity_with_id` to create an
empty account, or a faucet-signed `transfer` (or `transfer_with_confirmation`)
from the faucet's holder to fund a recipient. **If the recipient account does
not exist, the funded faucet flow auto-creates it** (via the FT contract's
receive-failure callback). Recipient resolution mirrors `balance`/`transfer`:
- **Recipient (one of)**:
  - `--to grd@...` — explicit account locator. Raw entity IDs are rejected.
  - `--wallet <name>` — fund the named wallet's account. Mutually exclusive
    with `--to`.
  - Neither flag — defaults to the active wallet's account.
- **Required (one of)**:
  - `--amount <subunits>` (must be `> 0`)
  - `--create-account-only`
- **Optional**: `--without-confirmation`; uses fire-and-forget `transfer`
  instead of the default `transfer_with_confirmation`. Mirrors
  `gen client transfer --with-confirmation`.
- **Optional**: `--token-contract <gvm-contract>` (defaults to the genesis
  FT, GEN). The supplied contract must be a deployment of the genesis FT
  code.
- **Optional**: `--no-wait` (default behavior is wait)

Tip: `gen wallet --json show <wallet-name> --account-address-only` prints the
account locator for an existing wallet — pipe its `.result.account` field into
`--to`.

Example (create account only, explicit recipient):

```bash
gen client faucet --json --to grd@1qgqqqqqgcte6a --create-account-only
```

Expected output:

```json
{"command":"faucet","ok":true,"result":{"activation_id":"0xf0f37be6ebd90061b0827b7f8f46b83484a18f03a93c46c584833672a6dba9252925a200b8210a504baf40c869b53d2d0dd59a9c7f85254a3db9849e8838aff3","status":"success"},"timestamp":"2026-03-04T14:18:31.266759Z"}
```

Example (create account only, named wallet):

```bash
gen client faucet --json --wallet alice --create-account-only
```

Example (active wallet recipient):

```bash
gen client faucet --json --amount 1000000
```

Example (explicit recipient):

```bash
gen client faucet --json --to grd@... --amount 1000000
```

`gen wallet faucet` accepts the same flags and defaults to the active
wallet's account when neither `--wallet` nor `--to` is provided:

```bash
# Active wallet, fund
gen wallet faucet --json --amount 1000000

# Named wallet, fund
gen wallet faucet --json --wallet alice --amount 1000000

# Override the recipient explicitly even from the wallet subcommand
gen wallet faucet --json --to grd@... --amount 1000000
```

No-wait mode:

- Default (no `--no-wait`): CLI waits for completion and returns terminal `status`.
- With `--no-wait`: CLI returns once the validator acknowledges the request and returns `activation_id`.
- If you use `--no-wait`, call `get-activation` later to verify final success/failure.

```bash
gen client faucet --json --to grd@... --amount 1000000 --no-wait
```

## Workflow: Push -> Deploy -> Install -> Interact

Use this as a baseline operational sequence.

```bash
# 0) Bootstrap account (default waits) — pipe `gen wallet show <name> --account-address-only` if you have a wallet
gen client faucet --json --to grd@<deployer_account_locator> --create-account-only

# 1) Push contract artifacts
gen client --json push --account grd@1<deployer_account> --file <path/to/modules.json>

# 2) Deploy using contract_code_id from step 1
gen client --json deploy --contract-code-id "<contract_code_id>" --account grd@1<deployer_account> --deploy-params '<json>'

# 3) Install role component (issuer/holder/etc.)
gen client --json install --contract "<contract_id>" --account grd@1<target_account> --component-type-index <index>

# 4) Build state-changing activation
gen client --json build-activation --wallet <wallet_name> --component-id <component_id> --method <method> --params '<json>'

# 5) Sign and submit
gen client --json sign-and-submit-activation --wallet <wallet_name> --unsigned-activation-file ./unsigned-activation.txt

# 6) Read-only call
gen client --json view --component-id <component_id> --method <method> --params '<json>'
```

## Common Failures and Troubleshooting

### 1) `No such file or directory (os error 2)` when running CLI tests

Cause: test is in subprocess mode and `gen` binary is not found.

Fix:

```bash
cd metacomputer
cargo build -p gen-cli
cd ../integration-tests
GEN_VALIDATOR_MODE=subprocess GEN_CLI_PATH=../metacomputer/target/debug/gen cargo test --package validator-integration-tests --test genie_fungible_token_cli_test --all-features -- cli_fungible_token_test --exact --nocapture
```

### 2) `unexpected argument 'true' found` for no-wait flags

Cause: `--no-wait` is a flag, not a key-value option.

Fix:
- use `--no-wait` (no value) to skip waiting
- omit `--no-wait` to use default wait behavior

### 3) Invalid ID format errors

Typical cases:
- invalid `entity-id` length or missing `0x` prefix
- invalid component-id format

Fix:
- entity IDs must be hex with prefix: `0x<64_hex_chars>`
- component IDs should use current CLI-accepted format (example: `grd@...`)

### 4) `BadParameters` during deploy/install/build-activation/view

Cause: at least one argument in `--deploy-params`, `--install-params`, or `--params` does not match
the ABI type expected by the target function.

The error message will show which parameter failed and what type was expected.

Examples:
- `Type mismatch for 'arg_2_u8': expected u8, got string`
- `Type mismatch for 'amount': expected tuple of 1 elements, got number`
- `Type mismatch for 'destination': expected string, got object`

Fix:
- verify the exact function signature in ABI (`get-component` output)
- map each JSON field to the exact ABI parameter name and order
- encode newtypes/tuples exactly as declared (often array/tuple representation, not plain scalar)
- start with the smallest valid payload and then expand

## Quick Start (Minimal)

```bash
# Start local validator (separate terminal)
gen run-mockchain -r 5555

# Bootstrap an account (use `gen wallet show <name> --account-address-only` to get a recipient)
gen client --json faucet --to grd@<recipient_account_locator> --create-account-only

# Read entity
gen client --json get-account --account grd@1...
```
