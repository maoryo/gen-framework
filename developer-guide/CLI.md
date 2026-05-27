# CLI Onboarding

**[Gen Framework](../README.md)** &nbsp;›&nbsp; **Onboarding** &nbsp;›&nbsp; CLI

> **Other guides:** [Smart Contracts](SMART_CONTRACTS.md) &nbsp;·&nbsp; [Client SDK](CLIENT_SDK.md)

This guide walks you through your first five minutes with the `gen` CLI: creating a
wallet, connecting to a chain, funding your account, and sending your first
transaction. It's aimed at users who want to interact with Gen without writing Rust
code — operators, end-users, and anyone driving the chain from a shell.

For exhaustive command-by-command reference (every flag, every output shape) see
[`CLI_DEEP_DIVE.md`](CLI_DEEP_DIVE.md). This guide is the on-ramp;
that one is the manual.

## Contents

- [Prerequisites](#prerequisites)
- [Verify the Install](#verify-the-install)
- [Upgrading to a Newer Release](#upgrading-to-a-newer-release)
- [Create Your First Wallet](#create-your-first-wallet)
- [Connect to a Chain](#connect-to-a-chain)
- [Get Some GEN](#get-some-gen)
- [Send Your First Transfer](#send-your-first-transfer)
- [Detached Activation Workflow](#detached-activation-workflow)
- [Running a Node](#running-a-node)
- [Further Reading](#further-reading)

## Prerequisites

- Shared setup from the [framework README](../README.md#setup) is complete.
- The `gen` binary is on your `PATH` — installed via `install.sh` or supplied by the
  devcontainer.

## Verify the Install

```bash
gen --version
gen --help
```

`gen --help` prints the top-level command tree. The two surfaces you'll use the most
are:

- `gen wallet ...` — local wallet store under `~/.gen/wallets/`. Create / import /
  export keys, query your balance, send transfers signed by the active wallet.
- `gen config ...` — manage the persisted CLI client config at
  `~/.gen/client_config.yml`: set the RPC URL, attach default HTTP headers
  (e.g. an `Authorization` bearer token), and inspect the effective values.

`gen service validator local` is the convenience command for running a
single-node chain locally for development. Other node operations (full-nodes,
split manager/agent processes for production deployments) are grouped under
`gen service` — see [Running a Node](#running-a-node).

## Upgrading to a Newer Release

If `gen --version` shows an older release, upgrade in place:

```bash
gen --upgrade
```

This downloads the latest binary for your platform from the framework release
repo, verifies its checksum, and replaces the installed `gen` binary. Run
`gen --version` again to confirm. See
[Upgrading (Existing Users)](../README.md#upgrading-existing-users) in the
framework README for notes on devcontainer / Codespaces users.

## Create Your First Wallet

The interactive setup is the simplest path:

```bash
gen wallet init
```

It will prompt you to either generate a fresh wallet or import an existing one,
and pick a storage mode. The new wallet is written under
`~/.gen/wallets/` and becomes the **active** wallet — `gen wallet *` and the
wallet-backed `gen client *` commands use it by default.

Inspect what you just created:

```bash
gen wallet show                              # active wallet metadata (address + public key)
gen wallet show --account-address-only       # account locator (grd@...) only
gen wallet show --public-key-only            # public key (0x-prefixed hex) only
gen wallet list                              # all wallets on disk
```

If you'd rather skip the prompts:

```bash
gen wallet create alice                      # fresh seed-based wallet, prints seed once
```

`gen wallet create` uses a 32-byte seed: 32 random bytes from OS-backed CSPRNG
entropy, derived through the default Gen BIP-44-style path. The new wallet is
also set as the active wallet automatically — `gen wallet set-active <name>` is
only needed when you want to switch between wallets you've already created.
Store the seed that prints to stdout securely — it is the recovery material for
the wallet.

The import/export surface is grouped under nested subcommands:

```bash
gen wallet import seed alice                 # restore from a seed hex
gen wallet import private-key alice          # restore from a raw private key
gen wallet import encrypted ./alice.wallet   # restore from an encrypted bundle
gen wallet export encrypted alice --output ./alice.wallet
gen wallet export private-key alice --unsafe # prints the raw key — guard carefully
```

For deeper coverage (encryption defaults, derivation paths, advanced storage
modes), see [`WALLET_DEEP_DIVE.md`](WALLET_DEEP_DIVE.md).

## Connect to a Chain

The CLI reads its RPC endpoint from three sources, in order of precedence:

1. `--rpc-url` (`-s`) flag on the command line
2. `~/.gen/client_config.yml` (managed by `gen config`)
3. Built-in default: `http://127.0.0.1:30001`

### Local development

In another terminal, start a single-node chain:

```bash
gen service validator local
```

It listens on the default RPC port. Your wallet is already pointed there.

### Pointing at a remote endpoint

Persist the URL in your config:

```bash
gen config set rpc-url https://devnet.example
gen config show                      # confirm the effective config
```

Or pass `--rpc-url` per command for one-off targeting:

```bash
gen wallet --rpc-url https://devnet.example transfer --to grd@... --amount 100
```

#### Authenticating with a JWT (or other bearer token)

Most remote endpoints require an `Authorization` header. Two ways to wire it up:

**Persist it in the config file** so every `gen client` and `gen wallet` call sends it:

```bash
gen config set header authorization "Bearer <your-jwt>"
gen config show
```

This stores the header under `client.headers` in `~/.gen/client_config.yml`:

```yaml
client:
  rpc_url: "https://devnet.example"
  headers:
    authorization: "Bearer <your-jwt>"
```

To remove it later: `gen config unset header authorization`.

**Pass it per command** when you want to override the persisted value or run a
one-off against a different endpoint:

```bash
gen wallet \
  --rpc-url https://devnet.example \
  --header "authorization: Bearer <your-jwt>" \
  transfer --to grd@... --amount 100
```

Notes:

- `--header` can be repeated to add multiple headers.
- The colon-spaced form (`"name: value"`) is the most readable; quote it in
  shells that would otherwise split on the space.
- Command-line `--header` values win over duplicates from the config file.
- If you rotate JWTs frequently, drive the value from the environment at call
  time, e.g. `--header "authorization: Bearer $GEN_RPC_JWT"`.

### Verify the connection

```bash
gen wallet balance
```

A successful response (even `0 GEN` for a freshly created wallet) means the
CLI ↔ chain plumbing works, and confirms any persisted auth headers are
accepted by the endpoint. A connection or auth error surfaces here before you
try to spend gas on a real activation.

## Get Some GEN

The local validator (and any dev/test chain) ships with a faucet. Fund the active
wallet:

```bash
gen wallet faucet --amount 1000000
gen wallet balance                   # confirm
```

If the active wallet's account doesn't exist on chain yet, `faucet` auto-creates it
before transferring. To fund someone else:

```bash
gen wallet faucet --to grd@... --amount 1000000
```

To see every token you hold, not just GEN:

```bash
gen wallet balances
```

## Send Your First Transfer

```bash
gen wallet transfer --to grd@<recipient-account-locator> --amount 100
```

The CLI signs with the active wallet, submits the activation, waits for it to
finalize, and prints the resulting status. Use `--no-wait` to fire-and-forget and
poll later with `gen client get-activation --activation-id ...`.

## Detached Activation Workflow

For workflows where building, signing, and submitting an activation happen in
different places — multi-party signing, hardware-wallet handoff, audit trails, or
offline signing — the CLI exposes each step as its own command:

```bash
gen wallet build-activation              # produce canonical unsigned bytes (hex)
gen wallet sign-activation               # sign the unsigned bytes with a wallet
gen wallet submit-activation             # submit already-signed bytes (no wallet needed)
gen wallet sign-and-submit-activation    # convenience: sign + submit in one call
```

The unsigned bytes are the canonical artifact moved between parties. Full reference
in [`CLI_DEEP_DIVE.md`](CLI_DEEP_DIVE.md#detached-activation-command-reference).

## Running a Node

Node operations are grouped under `gen service`. The local convenience command
for running a single-node chain in development is:

```bash
gen service validator local
```

This starts a validator manager and agent in one process, listening on the
default RPC port. It's the same command used for "Local development" above.

Other `gen service` subcommands cover full-node operation and split
manager/agent processes for production deployments — see
[`CLI_DEEP_DIVE.md`](CLI_DEEP_DIVE.md#node-commands) for the
full command surface, config resolution rules, and per-command flags.

## Further Reading

- [`CLI_DEEP_DIVE.md`](CLI_DEEP_DIVE.md) — Full command reference: every subcommand, every flag, the JSON output envelope, RPC config resolution rules, troubleshooting catalog.
- [`WALLET_DEEP_DIVE.md`](WALLET_DEEP_DIVE.md) — Wallet operations in depth: encrypted portable bundles, derivation paths, account locator vs entity ID, advanced storage modes.
- [Client SDK Onboarding](CLIENT_SDK.md) — for moving past one-shot CLI commands into Rust scripts that build, sign, and submit programmatically.

---

**[Gen Framework](../README.md)** &nbsp;›&nbsp; **Onboarding** &nbsp;›&nbsp; CLI

> **Other guides:** [Smart Contracts](SMART_CONTRACTS.md) &nbsp;·&nbsp; [Client SDK](CLIENT_SDK.md)
