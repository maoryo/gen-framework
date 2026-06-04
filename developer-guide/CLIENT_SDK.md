# Client SDK Onboarding

**[Gen Framework](../README.md)** &nbsp;›&nbsp; **Onboarding** &nbsp;›&nbsp; Client SDK

> **Other guides:** [Smart Contracts](SMART_CONTRACTS.md) &nbsp;·&nbsp; [CLI](CLI.md)

This guide walks you through writing your first script that talks to a Gen chain
using the Rust client SDK. It is aimed at developers building dApps, indexers,
agentic apps, or automation scripts that consume the SDK as a Cargo dependency.

By the end you will have a standalone Rust binary that connects to a Gen RPC
endpoint, executes a read-only call, and submits a state-changing call signed by a
wallet you control.

## Contents

- [Prerequisites](#prerequisites)
- [Create a New Project From Scratch](#create-a-new-project-from-scratch)
- [Set Up a Client](#set-up-a-client)
- [Set Up a Signer](#set-up-a-signer)
- [Funding accounts](#funding-accounts)
- [Your First View Call](#your-first-view-call)
- [Your First Write Call](#your-first-write-call)
- [Step Up: Fetch the ABI at Runtime](#step-up-fetch-the-abi-at-runtime)
- [Step Up to Typed Clients](#step-up-to-typed-clients)
- [Further Reading](#further-reading)

## Prerequisites

- Shared setup from the [framework README](../README.md#setup) is complete.
- `gen --version` prints a version (used for spinning up a local chain in step 4 and
  for fetching ABIs in step 3).
- A working Rust toolchain (`rustc --version`).
- A running Gen RPC endpoint. Either:
  - a local validator started with `gen service validator local` in another
    terminal — listens on `http://127.0.0.1:8080` by default, no auth needed; or
  - a remote RPC URL — make sure you have a JWT (or other bearer token) if the
    endpoint is behind auth, and pass it via the `Authorization` header on
    every request (see [Set Up a Client](#set-up-a-client) below).

## Create a New Project From Scratch

```bash
cargo new my-gen-script --bin
cd my-gen-script
```

Edit `Cargo.toml` and add the SDK as a git dependency pinned to the framework
release you intend to target. Use the same `0.15.0` you used in
the [framework README](../README.md) setup.

> **Why a git URL and not crates.io?** Gen Framework crates are not (yet)
> published to crates.io. We currently use the
> [`gen-bc/gen-framework-preview`](https://github.com/gen-bc/gen-framework-preview)
> repo as the distribution channel — every release tag (`v0.15.0`
> and friends) is an exported workspace you depend on directly via Cargo's
> `git = ...` source. Once Gen ships to crates.io this will switch to a
> normal `version = ...` reference; for now, every dependency below points at
> the preview repo and pins to the release tag.

```toml
[dependencies]
client-sdk = { git = "https://github.com/gen-bc/gen-framework-preview", tag = "v0.15.0", features = ["http"] }
client-sdk-macros = { git = "https://github.com/gen-bc/gen-framework-preview", tag = "v0.15.0" }
tokio = { version = "1", features = ["full"] }
borsh = "1"
serde = { version = "1", features = ["derive"] }
serde_json = "1"
async-trait = "0.1"
rand = "0.9"
```

Notes on the dependency choices:

- The `http` feature on `client-sdk` enables `GenClient::new_json_rpc(...)` and the
  JSON-RPC client runtime (jsonrpsee over HTTP or WebSocket). Without it the client is RPC-agnostic and you would have to
  wire your own transport.
- `client-sdk-macros` provides `#[generate_component_client]` and
  `#[generate_contract_client]`, which read an ABI/manifest at compile time and emit
  typed payload builders for you.
- `tokio` is required because `GenClient` exposes async methods.
- `borsh` is the on-chain encoding; you only need it explicitly when constructing
  custom typed values that the macros do not already wrap.
- `serde` is required by the code that the typed-client macros generate; you
  don't have to use it directly in the manual-encoding flows.
- `async-trait` is only needed when implementing the `EddsaSigner` trait
  yourself for an external signer (KMS / HSM / hardware wallet); skip it for
  the in-process `GenSigner` flow.
- `serde_json` is used in the runtime-ABI flow to build JSON parameter objects
  for `encode_args_from_object`.
- `rand` is only used by the "freshly generated random key" signer example.

Pin to a release tag (not a branch) for reproducible builds. Branch references can
silently change underneath you.

## Set Up a Client

Pass the RPC URL explicitly to `GenClient::new_json_rpc(...)`:

```rust
let gen_client = client_sdk::GenClient::new_json_rpc("http://127.0.0.1:8080")?;
```

For a remote endpoint, swap the URL:

```rust
let gen_client = client_sdk::GenClient::new_json_rpc("https://devnet.example")?;
```

### Authenticating with a JWT (or other bearer token)

If the remote endpoint is behind auth, attach the `Authorization` header on
every request by building a `ClientConfig` explicitly and handing it to
`GenClient::new_json_rpc_with_rpc_config`:

```rust
use std::collections::BTreeMap;
use client_sdk::{ClientConfig, GenClient};

let mut headers = BTreeMap::new();
headers.insert("authorization".to_string(), "Bearer <your-jwt>".to_string());

let config = ClientConfig::builder()
    .server_url("https://devnet.example".to_string())
    .headers(headers)
    .build();

let gen_client = GenClient::new_json_rpc_with_rpc_config(config)?;
```

Notes:

- The header map is `BTreeMap<String, String>` — repeat any header by adding
  another entry, but use lowercase header names.
- Don't hardcode the JWT in source you commit. Read it from wherever your app
  stores secrets (env var, secret manager, config loader, KMS) and inject it
  at construction time.

## Set Up a Signer

Any state-changing call needs a signer. The SDK ships an in-process
`GenSigner` plus an `EddsaSigner` trait you can implement to delegate signing
to an external oracle. Four ways to obtain one, in order of recommended:

### From a wallet you manage with the CLI

This is the recommended path for anything beyond throwaway demos. Create the
wallet once with the [CLI guide](CLI.md), then export the private key for use
in your script:

```bash
gen wallet create my-script-wallet
gen wallet export private-key my-script-wallet --unsafe
```

In code:

```rust
let private_key_hex = "<your 0x-prefixed private key hex>";
let signer = client_sdk::GenSigner::from_private_key_hex(private_key_hex)?;
```

`from_private_key_hex` accepts the string with or without the `0x` prefix —
no manual `hex::decode` needed.

Notes:

- Don't hardcode the private key in source you commit. Read it from wherever
  your app stores secrets (env var, secret manager, config loader, KMS) and
  inject it at construction time.

### From an external signer (KMS, HSM, hardware wallet)

If you can't put raw private key bytes in your script's process — for example
you're running in production and the key lives in AWS KMS, an HSM, or a
hardware wallet — implement the [`EddsaSigner`](../client-and-test-utils/client-sdk/client-sdk/src/gen_signer/eddsa_signer.rs)
trait on a wrapper around your signing oracle. The SDK builds the canonical
82-byte activation pre-image and asks your adapter to sign it with raw Ed25519
(RFC 8032) — no hashing or domain separation in your code.

```rust
use client_sdk::{EddsaSigner, EddsaSignature, GenPublicKey};

struct KmsSigner {
    kms: my_kms::Client,        // your signing oracle
    cached_pk: GenPublicKey,    // fetched once at construction
}

#[async_trait::async_trait(?Send)]
impl EddsaSigner for KmsSigner {
    type Error = my_kms::Error;

    fn public_key(&self) -> &GenPublicKey {
        &self.cached_pk
    }

    async fn sign_bytes(&self, message: &[u8]) -> Result<EddsaSignature, Self::Error> {
        let sig_bytes: [u8; 64] = self.kms.sign(message).await?;
        Ok(EddsaSignature::new(sig_bytes))
    }
}
```

Only `type Error`, `public_key`, and `sign_bytes` need to be implemented —
`sign_activation` and `as_any` have default impls that take the 82-byte
activation pre-image, hand it to your `sign_bytes`, and attach the resulting
signature to the wire payload.

Pass the impl to the same activation execute path the in-process signer uses.
If your signing oracle can't be wrapped in an async trait impl, the
`eddsa_signer.rs` module documents a step-by-step manual flow using
`build_signable_activation_with_options` + `submit_activation`.

### From a freshly generated random key

For ephemeral demo scripts where you don't care about persistence:

```rust
let bytes: [u8; 32] = rand::random();
let signer = client_sdk::GenSigner::from_private_key_bytes(&bytes)?;
```

The resulting account isn't in the CLI wallet store and starts with a zero
balance. Fund it before submitting writes — see [Funding accounts](#funding-accounts).

### From hardcoded bytes (test-only)

The SDK reference uses `GenSigner::from_private_key_bytes(&[7; 32])?` in its
examples. This is fine for tests against a fresh local validator but should never
appear in production code.

## Funding accounts

The SDK signs and submits activations but never funds accounts itself —
funding is a CLI concern. Use the [`gen` CLI](CLI.md#get-some-gen) to fund
whichever account your signer derives:

- If your signer comes from a CLI-managed wallet (`gen wallet create alice`,
  exporting its private key into the SDK), `gen wallet faucet --amount …`
  funds the active wallet's account directly. Set the wallet active first
  with `gen wallet set-active alice` if needed.
- If your signer comes from random bytes, an external KMS, or anything else
  outside the wallet store, get the account locator from the SDK
  (`signer.account()`) and pass it explicitly:

  ```bash
  gen client faucet --to grd@<your-account-locator> --amount 1000000
  ```

`gen client faucet` auto-creates the account if it doesn't exist yet, so a
fresh signer doesn't need a separate `create-account` step.

The next three sections walk the same fungible-token (`FT`) example through
three layers, in increasing order of investment:

1. **Manual encoding (this section + the next)** — you read the contract's
   Rust signature once, encode args yourself with Borsh, and decode the
   response. No ABI fetch, no compile-time codegen.
2. **Runtime ABI** — fetch the ABI over RPC, pass args as a JSON object, let
   the SDK type-check against the live contract.
3. **Compile-time typed clients** — feed an ABI/manifest into a macro and get
   typed methods with autocomplete and auto-decoded results.

The genesis fungible-token contract ships with every chain, so any of the
examples below run against a `Holder` you got from `gen wallet faucet`.

## Your First View Call

The genesis FT `Holder` component exposes:

```rust
#[view]
pub fn balance(&self) -> Result<AmountInSubunits>
```

`AmountInSubunits` is a `u128` newtype, and Borsh encodes newtypes the same as
their inner type — the `borsh` dep added in the initial setup is enough:

```rust
use client_sdk::GenClient;
use client_sdk::payload::{ViewPayload, encode_args};
use client_sdk::types::{GvmAccount, GvmContract};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let gen_client = GenClient::new_json_rpc("http://127.0.0.1:8080")?;

    // Account locator from `gen wallet show --account-address-only`.
    let account: GvmAccount = "grd@<your-account-locator>".parse()?;
    // GEN token contract id (or any FT contract id you want to query).
    let token_contract: GvmContract = "grd@<token-contract-id>".parse()?;

    let holder_component_id = account.component_id_for(token_contract, None);

    // 1. balance() takes no args, so we encode the unit value.
    let args_bytes = encode_args(&())?;

    // 2. Build the view payload and execute it.
    let payload = ViewPayload::builder()
        .component_id(holder_component_id)
        .function("balance")
        .args_bytes(args_bytes)
        .sender_account(account)
        .build();
    let result_bytes = gen_client.view(&payload).await?;

    // 3. Decode with Borsh — the contract returns the inner u128.
    let balance: u128 = borsh::from_slice(&result_bytes)?;
    println!("balance: {balance}");
    Ok(())
}
```

Views are read-only, so no signer is needed — `sender_account` is just the
caller identity used for attribution.

## Your First Write Call

Same shape, but build an `ActivationPayload` and submit it through the signer.
The `Holder` write side has:

```rust
#[owner]
pub fn transfer(&mut self, amount: AmountInSubunits, destination: Holder) -> Result<()>
```

Two args, encoded as a Borsh tuple in declaration order:

```rust
use client_sdk::{GenClient, GenSigner};
use client_sdk::payload::{ActivationPayload, encode_args};
use vm_primitives::gvm::GvmComponentId;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let gen_client = GenClient::new_json_rpc("http://127.0.0.1:8080")?;
    let signer = GenSigner::from_private_key_hex("<your 0x-prefixed key>")?;

    let holder_component_id: GvmComponentId = "grd@<holder_component_id>".parse()?;
    let destination_holder_id: GvmComponentId = "grd@<recipient_holder_component_id>".parse()?;
    let amount: u128 = 100;

    // Args are encoded in declaration order; tuple layout matches the
    // contract's `(amount, destination)` signature on the wire.
    let args_bytes = encode_args(&(amount, destination_holder_id))?;

    let payload = ActivationPayload::builder()
        .component_id(holder_component_id)
        .function("transfer")
        .args_bytes(args_bytes)
        .build();
    let outcome = gen_client
        .sign_and_submit_and_wait_activation(&signer, &payload)
        .await?;

    println!("transfer outcome: {outcome:?}");
    Ok(())
}
```

`sign_and_submit_and_wait_activation` builds the canonical activation, signs
it with raw Ed25519, submits, polls the trace, and returns a `TraceOutcome`
once the activation finalizes. If you want to break that into pieces (build
now, sign later, submit elsewhere), use `build_signable_activation_with_options`
+ `submit_activation` — see the SDK reference under "Shared Payload Surface".

> **Why this works without an ABI** — you read the contract's Rust source
> once, noted that `transfer` takes `(AmountInSubunits, Holder)` in that
> order, and encoded a matching Borsh tuple. The contract decodes the same
> layout on the other side. No metadata round-trip needed.

## Step Up: Fetch the ABI at Runtime

Hardcoding method names and arg orders works when you wrote the contract or
read its source. When the contract is opaque to you — discovered at runtime,
called across many contracts, or evolving without your script being
recompiled — fetch the ABI over RPC, pass args as a named JSON object, and
let the SDK validate against the live contract.

```rust
use client_sdk::{Abi, GenClient, GenSigner, decode_result, encode_args_from_object};
use client_sdk::payload::{ActivationPayload, ViewPayload};
use serde_json::json;
use vm_primitives::gvm::GvmComponentId;

// `Abi` currently has only a `V1` variant, so the `if let` filter below is
// effectively irrefutable today. Allowing the lint keeps the example compiling
// warning-free without sacrificing forward compatibility for future Abi versions.
#[allow(irrefutable_let_patterns)]
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let gen_client = GenClient::new_json_rpc("http://127.0.0.1:8080")?;
    let signer = GenSigner::from_private_key_hex("<your 0x-prefixed key>")?;

    let holder_component_id: GvmComponentId = "grd@<holder_component_id>".parse()?;
    let contract = *holder_component_id.header().contract();
    let component_type_index = holder_component_id.header().component_code_id().component_type_index();

    // 1. Fetch all ABIs for the contract, then pick the one for this component.
    //    Filter to the V1 variant via `if let` so the example keeps compiling
    //    when future Abi variants (V2, V3, …) are added.
    let abi_response = gen_client.get_abi_by_contract_id(contract).await?;
    let holder_abi = abi_response
        .abis
        .into_iter()
        .filter_map(|abi| if let Abi::V1(a) = abi { Some(a) } else { None })
        .find(|a| a.component_type_index == component_type_index.as_u32())
        .ok_or("ABI for this component not found")?;

    // 2. View — `balance` takes no args, but you still encode through the ABI.
    let view_args = encode_args_from_object(&holder_abi, "balance", json!({}).as_object().unwrap())?;
    let view_payload = ViewPayload::builder()
        .component_id(holder_component_id)
        .function("balance")
        .args_bytes(view_args)
        .sender_account(signer.account())
        .build();
    let result_bytes = gen_client.view(&view_payload).await?;

    // 2a. Decode the response through the same ABI you used to encode the call.
    //     `decode_result` returns a DynamicValue you can render as JSON
    //     without writing a typed Rust definition for the return shape.
    let balance = decode_result(&holder_abi, "balance", &result_bytes)?;
    println!("balance: {}", balance.to_json());

    // 3. Write — `transfer` takes amount + destination, addressed by name.
    let transfer_args = encode_args_from_object(
        &holder_abi,
        "transfer",
        json!({
            "amount": ["100"],
            "destination": "grd@<part1>,grd@<part2>,grd@<part3>,grd@<part4>",
        }).as_object().unwrap(),
    )?;
    let activation_payload = ActivationPayload::builder()
        .component_id(holder_component_id)
        .function("transfer")
        .args_bytes(transfer_args)
        .build();
    let outcome = gen_client
        .sign_and_submit_and_wait_activation(&signer, &activation_payload)
        .await?;

    // 3a. Decode the activation's return through the ABI — `transfer` returns
    //     `Result<()>` so the rendered JSON is `null` on success, but the
    //     same call shape works for activations that return real values.
    let transfer_return = decode_result(&holder_abi, "transfer", outcome.result_bytes())?;
    println!("transfer return: {}", transfer_return.to_json());
    Ok(())
}
```

`encode_args_from_object` validates the JSON shape against the ABI: missing
fields, extras, or type mismatches surface as `DynamicCodecError`. The names
and types you pass in the JSON object must match what the ABI declares — dump
it with `gen client get-abi-by-contract-id --contract grd@... --json` to
see the canonical shape.

## Step Up to Typed Clients

Both flows above hand you raw `Vec<u8>` results and trust you to keep arg
order, types, and decoding in sync with the contract by hand. Typed clients
solve that by reading an ABI/manifest **at compile time** and emitting a typed
payload-builder module: every method becomes a function with the right
argument types, and the response gets decoded into a typed value automatically.

### Get the Artifacts You'll Call Against

The macros need an ABI or contract manifest JSON file at compile time. Three
ways to source one:

#### Option 1: use a shipped framework artifact

For the genesis fungible-token, build the shipped contract once with
`gen genie build` and use the resulting `fungible_token_modules.json` as the
input for `generate_contract_client`. The framework also ships smoke-test
targets under `gen-framework/async-counter/` and
`gen-framework/simple-token-holder/`.

#### Option 2: build a contract locally

If you are also developing the contract you'll be calling, follow the
[Smart Contracts onboarding guide](SMART_CONTRACTS.md) and run `gen genie build`. The
manifest lands at `target/genie/<contract>_modules.json`. Reference it from your
script with a relative path:

```rust
#[client_sdk_macros::generate_contract_client("../my-contract/target/genie/my_contract_modules.json")]
pub mod my_contract {}
```

#### Option 3: pull the ABI from a chain

If the contract is already deployed somewhere you have RPC access to:

```bash
# By deployed contract id
gen client get-abi-by-contract-id --contract grd@... --json > artifacts/my_contract.json

# Or by pushed code id (before deploy)
gen client get-abi-by-contract-code-id --contract-code-id grd@... --json > artifacts/my_contract.json
```

Save the JSON next to your project and reference it from the macro:

```rust
#[client_sdk_macros::generate_contract_client("artifacts/my_contract.json")]
pub mod my_contract {}
```

### The same view + write, with a typed client

```rust
use client_sdk::{GenClient, GenSigner};

#[client_sdk_macros::generate_contract_client("artifacts/fungible_token_modules.json")]
pub mod fungible_token {}

#[tokio::main]
async fn main() -> Result<(), client_sdk::SdkError> {
    let gen_client = GenClient::new_json_rpc("http://127.0.0.1:8080")?;
    let signer = GenSigner::from_private_key_hex("<your 0x-prefixed key>")?;

    let holder_id = "grd@<holder_component_id>".parse().expect("paste your holder id");
    let holder = fungible_token::holder::Holder::at(holder_id);

    // View — typed return value, no manual Borsh decode.
    let balance = holder.balance(signer.account())?.execute(&gen_client).await?;
    println!("balance: {balance:?}");

    // Write — same .execute shape, but takes the signer too.
    let recipient_id = "grd@<recipient_holder_component_id>".parse().expect("paste your recipient");
    // The contract's `transfer` signature takes a `Holder` value (a typed
    // wrapper around a component id), not the callable client. The macro
    // emits these wrappers in `self_refs` for every component-typed param.
    let recipient = fungible_token::self_refs::Holder::new(recipient_id);
    holder.transfer(100u128.into(), recipient)?.execute(&gen_client, &signer).await?;

    Ok(())
}
```

The macro cuts out the manual ABI fetch, the JSON-object encoding, and the
result decoding — at the cost of pinning your binary to one ABI snapshot at
compile time.

## Further Reading

- [`client-and-test-utils/client-sdk/README.md`](../client-and-test-utils/client-sdk/README.md) — Full SDK reference: payload mental model, generated client shape, `TypedViewPayload` / `TypedActivationPayload` / `PushPayload` / `DeployPayload` / `InstallPayload`, error variants (`SdkError::Transport`, `Server`, `ActivationPolling`, etc.), and the `dynamic-codecs` crate for runtime ABI work.
- [CLI Onboarding Guide](CLI.md) — for the wallet operations referenced above (`gen wallet create`, `gen wallet export private-key`, `gen client faucet`).
- [Smart Contracts Onboarding Guide](SMART_CONTRACTS.md) — for building the contracts you call from your script.

---

**[Gen Framework](../README.md)** &nbsp;›&nbsp; **Onboarding** &nbsp;›&nbsp; Client SDK

> **Other guides:** [Smart Contracts](SMART_CONTRACTS.md) &nbsp;·&nbsp; [CLI](CLI.md)
