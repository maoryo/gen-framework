# Gen CLI Wallet Guide

This guide documents the `gen wallet` workflow and the wallet-backed `gen client` flows.

Wallets live under:

```text
~/.gen/wallets/
```

Storage files:

- `config.toml`: active wallet and defaults
- `keystore.json`: stored wallet records

Encryption defaults:

- Interactive wallet creation/import prompts for a password. Leaving it blank stores the wallet in plaintext.
- `--plaintext` forces plaintext storage and skips password-backed encryption. This is unsafe and should only be used for disposable local automation.
- The wallet store never keeps the seed or recovery phrase after creation or import.

## Quick Start

Create a wallet:

```bash
gen wallet create
```

Create a named mnemonic wallet with a 12-word phrase:

```bash
gen wallet create alice --mnemonic --12-word
```

List wallets:

```bash
gen wallet list
```

Show the active wallet:

```bash
gen wallet show
```

Check the active wallet balance:

```bash
gen wallet balance
```

Check all token balances for the active wallet:

```bash
gen wallet balances
```

Transfer GEN from a selected wallet:

```bash
gen wallet transfer --wallet alice --to grd@... --amount 1000
```

Export an encrypted wallet bundle:

```bash
gen wallet export encrypted alice --output ./alice.wallet
```

Import an encrypted wallet bundle:

```bash
gen wallet import encrypted ./alice.wallet
```

## Wallet Commands

The wallet surface is grouped around nested subcommands for import and export:

- `gen wallet import ...`
- `gen wallet export ...`

### `gen wallet init`

Interactive onboarding flow.

What it does:

- lets you choose seed create/import, mnemonic create/import, or private-key import
- prompts for an optional wallet name
- defaults new wallets to a 32-byte seed
- prompts for a wallet password; leaving it blank stores the wallet in plaintext
- sets the resulting wallet as active

### `gen wallet create [NAME]`

Create a new wallet and print the root secret once.

By default, wallet creation uses a seed: 32 random bytes from OS-backed CSPRNG entropy, encoded as
hex, then derived through the default Gen BIP-44-style path. Use `--mnemonic` only when you
explicitly want a BIP-39 recovery phrase.

Because seed wallets are the default, `gen wallet create` prints the generated seed once unless
`--mnemonic` is supplied. Store that seed securely; it is the recovery material for the wallet.

The success output includes `Address:` as a 1-part account locator in `grd@...` format. Use that
value for the short `gen wallet transfer --to` form.

Wallet-facing hex output is rendered consistently with a `0x` prefix, including direct public and
private key prints plus `--json` fields such as `public_key_hex`, `private_key_hex`, and
`seed_hex`.

Flags:

- `--wallet <NAME>`: named form for the wallet name
- `--mnemonic`: generate a BIP-39 recovery phrase instead of a seed
- `--12-word`: with `--mnemonic`, generate a 12-word phrase instead of the default 24-word phrase
- `--plaintext`: store the private key without encryption

Examples:

```bash
gen wallet create
gen wallet create alice
gen wallet create alice --mnemonic
gen wallet create alice --mnemonic --12-word
gen wallet create alice --plaintext
```

### `gen wallet import seed [NAME]`

Import a wallet from an existing seed.

Flags:

- `--wallet <NAME>`: named form for the wallet name
- `--seed-file <PATH>`: read the seed hex from a file instead of prompting
- `--derivation-path <PATH>`: use a custom BIP-44 path such as `m/44'/218'/0'/0/7`
  (`purpose`, `coin_type`, and `account` are hardened; `change` and `address_index` are not)
- `--plaintext`: store the private key without encryption

Accepted formats:

- 64 hex characters
- `0x`-prefixed 64 hex characters

Examples:

```bash
gen wallet import seed alice
gen wallet import seed alice --seed-file ./alice.seed
gen wallet import seed alice --derivation-path "m/44'/218'/0'/0/7"
gen wallet import seed alice --plaintext
```

### `gen wallet import mnemonic [NAME]`

Import a wallet from an existing recovery phrase.

Flags:

- `--wallet <NAME>`: named form for the wallet name
- `--mnemonic-file <PATH>`: read the recovery phrase from a file instead of prompting
- `--derivation-path <PATH>`: use a custom BIP-44 path such as `m/44'/218'/0'/0/7`
  (`purpose`, `coin_type`, and `account` are hardened; `change` and `address_index` are not)
- `--plaintext`: store the private key without encryption

If no name is provided in interactive mode, the CLI prompts: `Wallet name (leave blank to auto-name)`.

Examples:

```bash
gen wallet import mnemonic alice
gen wallet import mnemonic alice --mnemonic-file ./alice.mnemonic
gen wallet import mnemonic alice --derivation-path "m/44'/218'/0'/0/7"
gen wallet import mnemonic alice --plaintext
```

### `gen wallet import private-key [NAME]`

Import a wallet from a private key.

Flags:

- `--wallet <NAME>`: named form for the wallet name
- `--private-key-file <PATH>`: read the private key from a file instead of prompting
- `--plaintext`: store the private key without encryption

If no name is provided in interactive mode, the CLI prompts: `Wallet name (leave blank to auto-name)`.

Accepted formats:

- raw hex
- `0x`-prefixed hex

Examples:

```bash
gen wallet import private-key alice
gen wallet import private-key alice --private-key-file ./alice.key
gen wallet import private-key alice --plaintext
```

### `gen wallet list`

Show all stored wallets.

Columns:

- `NAME`
- `ACTIVE`
- `STORAGE`
- `SOURCE`
- `ADDRESS`

### `gen wallet show [NAME]`

Show one wallet with metadata.

If `NAME` is omitted, this shows the active wallet.

Wallet output includes:

- `Address`: 1-part `grd@...` account locator for wallet-facing workflows and short transfer destinations
- `Public key`: the wallet's signing key as `0x`-prefixed hex

Flags:

- `--public-key-only`: print only the public key
- `--account-address-only`: print only the `grd@...` account locator

Examples:

```bash
gen wallet show
gen wallet show alice
gen wallet show alice --public-key-only
gen wallet show alice --account-address-only
```

### `gen wallet set-active <NAME>`

Set the active wallet.

### `gen wallet rename <OLD_NAME> <NEW_NAME>`

Rename a wallet.

If the renamed wallet was active, it stays active under the new name.

### `gen wallet remove <NAME>`

Remove a wallet from the local store.

If the removed wallet was active, the active wallet is cleared.

### `gen wallet export private-key <NAME> --unsafe`

Print the selected wallet private key to stdout as `0x`-prefixed hex.

Flags:

- `--unsafe`: required acknowledgement that this reveals the secret

This is the only wallet command that prints the private key to stdout. `gen wallet create` also
prints the generated seed by default, or the recovery phrase once when `--mnemonic` is supplied.

Examples:

```bash
gen wallet export private-key alice --unsafe
```

### `gen wallet export encrypted <NAME> --output <PATH>`

Export a portable encrypted wallet bundle.

What it does:

- writes a JSON bundle file containing wallet metadata and encrypted secret material
- if the wallet is already encrypted, the bundle keeps the wallet's existing password
- if the wallet is plaintext, the command prompts for a new bundle password and encrypts the exported bundle with it
- does not print secret material to stdout

Flags:

- `--output <PATH>`: file path to write the encrypted wallet bundle to

Examples:

```bash
gen wallet export encrypted alice --output ./alice.wallet
gen wallet export encrypted alice --output ./backup/alice.wallet
```

### `gen wallet import encrypted <PATH> [NAME]`

Import a wallet from a portable encrypted wallet bundle.

What it does:

- reads a bundle file produced by `gen wallet export encrypted`
- prompts for the bundle password
- validates that the decrypted private key matches the bundle metadata
- prompts for the destination wallet name when one is not provided
- stores the imported wallet locally using the chosen password; leaving the destination password blank stores it in plaintext
- sets the imported wallet as active

Flags:

- `--wallet <NAME>`: named form to override the imported wallet name

Examples:

```bash
gen wallet import encrypted ./alice.wallet
gen wallet import encrypted ./alice.wallet alice-restored
gen wallet import encrypted ./alice.wallet --wallet alice-restored
```

### `gen wallet balance [NAME]`

Check the token balance for the active wallet or a selected wallet.

If `NAME` is omitted, the active wallet is used.

Flags:

- `--token-contract <GVM_CONTRACT>`: query a specific token contract instead of the default GEN token

Notes:

- if `--token-contract` is omitted, the default GEN token contract from the genesis migration is used
- this command queries a single token contract at a time
- text output includes `Balance`, `Symbol`, and `Name`
- JSON output includes `account`, `token_contract`, `balance`, `symbol`, and `name`

Examples:

```bash
gen wallet balance
gen wallet balance alice
gen wallet balance alice --token-contract grd@...
gen wallet balance alice --json
```

### `gen wallet balances [NAME]`

Check all token balances for the active wallet or a selected wallet.

If `NAME` is omitted, the active wallet is used.

Output shape:

- text output prints one `grd@...` token contract block per balance with `Balance`, `Symbol`, and `Name`
- JSON output is keyed by token contract string and each value contains:

```json
{
  "balance": "1000",
  "symbol": "GEN",
  "name": "Genesis Token"
}
```

Examples:

```bash
gen wallet balances
gen wallet balances alice
gen wallet balances alice --json
```

### `gen wallet transfer [--wallet <NAME>] --to <RECIPIENT> --amount <SUBUNITS>`

Transfer tokens from the selected wallet.

Flags:

- `--wallet <NAME>`: optional source wallet name; if omitted, transfer uses the active wallet, which is debited and used as the signer
- `--to <RECIPIENT>`: a 1-part account locator (`grd@...`)
- `--amount <SUBUNITS>`: amount in token subunits as a decimal string
- `--token-contract <GVM_CONTRACT>`: deployed token contract to use for `--to`; defaults to the GEN token contract from the genesis migration and must expose a compatible holder transfer ABI
- `--with-confirmation`: wait for the receiving holder callback instead of fire-and-forget transfer mode
- `--no-wait`: return after submission without waiting for the activation result
- `--yes`: skip the interactive transfer confirmation prompt; required for non-interactive or JSON output

Notes:

- if `--wallet` is omitted, transfer uses the active wallet
- transfer prompts for confirmation before submitting unless `--yes` is supplied
- `--to` accepts only a `GvmAccount` in bech32m form (HRP `grd@`); any other input (raw `0x...` hex, multi-part component locators, etc.) is rejected at argv-parse time
- `--to` uses default routing:
  the CLI takes the recipient account locator and combines it with `--token-contract` or the default GEN token contract
- the command generates a fresh random activation tag for each transfer submission, so repeated transfers with the same parameters do not hit duplicate-activation replay protection
- advanced routing should use detached activation flow:
  `gen wallet build-activation` or `gen client build-activation`, then either
  `gen wallet sign-and-submit-activation` or `gen wallet sign-activation` followed by
  `gen wallet submit-activation`; `submit-activation` expects signed bytes, not the unsigned build output
- use the `Address:` value shown by `gen wallet show` or wallet creation output for the short 1-part destination form

Examples:

```bash
gen wallet transfer --wallet alice --to grd@... --amount 1000
gen wallet transfer --wallet alice --to grd@... --amount 1000 --yes
gen wallet transfer --wallet alice --to grd@... --amount 1000 --token-contract grd@... --yes
gen wallet transfer --wallet alice --to grd@... --amount 1000 --with-confirmation --no-wait --yes
```

### `gen wallet faucet`

Bootstrap (and optionally fund) an account via the well-known faucet. The faucet signs the activation; the wallet identifies the recipient.

Flags:

- recipient (one of, all optional):
  - `--to <RECIPIENT>`: a `GvmAccount` (`grd@...`) for the recipient
  - `--wallet <NAME>`: the named wallet's account is the recipient
  - if neither is set, the active wallet's account is used
- one of:
  - `--amount <SUBUNITS>`: amount in subunits to transfer from the faucet (must be `> 0`)
  - `--create-account-only`: create the recipient account without funding it
- `--token-contract <GVM_CONTRACT>`: defaults to the genesis FT (GEN); funded path only
- `--without-confirmation`: use fire-and-forget `transfer` instead of the default `transfer_with_confirmation`; funded path only
- `--no-wait`: return after submission without waiting for the activation result

Notes:

- with `--create-account-only` the faucet submits a bare account-creation activation, creating the recipient account (or no-op if it already exists)
- with `--amount` the faucet submits `transfer` (or `transfer_with_confirmation` by default, unless `--without-confirmation` is set); the FT contract auto-creates the recipient account, installs its holder, and credits the amount in a single activation
- funded faucet submissions generate a fresh random activation tag automatically, so repeated requests for the same amount do not hit duplicate-activation replay protection
- `--to` and `--wallet` are mutually exclusive

Examples:

```bash
gen wallet faucet --create-account-only
gen wallet faucet --to grd@... --create-account-only
gen wallet faucet --wallet alice --amount 1000
gen wallet faucet --to grd@... --amount 1000 --without-confirmation
```

### `gen wallet build-activation [NAME]`

Build a canonical unsigned activation for later signing or submission.

If `NAME` is omitted, the active wallet is used. The selected wallet's public key is embedded into
the unsigned activation, so the same wallet should later sign it.

Input modes:

- flags: `--component-id` + `--method` + optional `--params` or `--args`
- JSON request: `--request` or `--request-file`

Flags:

- `--wallet <NAME>`: named form for the wallet name
- `--component-id <COMPONENT_ID>`: target component ID when building from flags
- `--method <METHOD>`: contract method name when building from flags
- `--params <JSON_OBJECT>`: optional method parameters as a JSON object keyed by ABI parameter name
- `--args <JSON_ARRAY>`: optional method parameters as a JSON array in ABI parameter order
- `--request <JSON_OBJECT>`: inline JSON request with `component_id`, `function`, and optional `params`
- `--request-file <PATH>`: file containing the same JSON request

JSON request shape:

```json
{
  "component_id": "grd@...,grd@...",
  "function": "mint",
  "params": {
    "holder": "grd@...",
    "amount": ["1000"]
  }
}
```

Output:

- resolved component id
- function name
- activation id
- unsigned activation in hex

Examples:

```bash
gen wallet build-activation alice --component-id grd@...,grd@... --method mint
gen wallet build-activation alice --component-id grd@...,grd@... --method mint --params '{"holder": "grd@...", "amount": ["1000"]}'
gen wallet build-activation alice --component-id grd@...,grd@... --method mint --args '["grd@...",["1000"]]'
gen wallet build-activation alice --request '{"component_id":"grd@...,grd@...","function":"mint","params":{"holder":"grd@...","amount":["1000"]}}'
gen wallet build-activation alice --request-file ./activation-request.json --json
```

### `gen wallet sign-activation [NAME]`

Sign a canonical unsigned activation with the selected wallet and print the signed activation in hex.

This is the wallet alias for `gen client sign-activation [NAME]`.

If `NAME` is omitted, the active wallet is used.

Flags:

- `--wallet <NAME>`: named form for the wallet name
- `--unsigned-activation <HEX_OR_BASE64>`: inline unsigned activation text
- `--unsigned-activation-file <PATH>`: file containing unsigned activation text
- `--activation-tag <U32>`: override the activation tag before signing to make an otherwise-identical activation unique

Input format:

- canonical unsigned activation bytes
- encoded as 0x-prefixed hex or base64; hex is the canonical CLI format
- typically produced by `gen wallet build-activation`

Output:

- activation id
- signed activation in hex

Examples:

```bash
gen wallet sign-activation alice --unsigned-activation 0x...
gen wallet sign-activation --unsigned-activation-file ./unsigned-activation.txt
gen wallet sign-activation alice --unsigned-activation-file ./unsigned-activation.txt --activation-tag 77
gen wallet sign-activation alice --unsigned-activation-file ./unsigned-activation.txt --json
```

### `gen wallet submit-activation`

Submit a pre-signed canonical activation.

This is the wallet alias for `gen client submit-activation`. It does not use a wallet and is the
follow-up command for signed activation bytes produced by `gen wallet sign-activation` or
`gen client sign-activation`.

Flags:

- `--signed-activation <HEX_OR_BASE64>`: inline signed activation text
- `--signed-activation-file <PATH>`: file containing signed activation text
- `--no-wait`: return after submission without waiting for the activation result

Examples:

```bash
gen wallet submit-activation --signed-activation 0x...
gen wallet submit-activation --signed-activation-file ./activation.txt
gen wallet submit-activation --signed-activation-file ./activation.txt --no-wait
```

### `gen wallet sign-and-submit-activation`

Sign and submit a pre-built unsigned activation with the selected wallet.

If `NAME` is omitted, the active wallet is used.

Flags:

- `--wallet <NAME>`: named form for the wallet name
- `--unsigned-activation <HEX_OR_BASE64>`: inline unsigned activation text
- `--unsigned-activation-file <PATH>`: file containing unsigned activation text
- `--activation-tag <U32>`: override the activation tag before signing to make an otherwise-identical activation unique
- `--no-wait`: return after submission without waiting for the activation result

Input format:

- canonical unsigned activation bytes
- encoded as 0x-prefixed hex or base64
- typically produced by `gen wallet build-activation`

Examples:

```bash
gen wallet sign-and-submit-activation alice --unsigned-activation 0x...
gen wallet sign-and-submit-activation alice --unsigned-activation-file ./unsigned-activation.txt --activation-tag 77 --no-wait
gen wallet sign-and-submit-activation alice --unsigned-activation-file ./unsigned-activation.txt --json
```

## Wallet Selection Rules

Commands that require a wallet use this precedence:

1. `--wallet <NAME>`
2. active wallet from `~/.gen/wallets/config.toml`
3. error if neither exists

This applies to wallet-backed client commands such as:

- `gen client balance` when `--account` is not supplied
- `gen client balances` when `--account` is not supplied
- `gen client build-activation`
- `gen client sign-activation`
- `gen client sign-and-submit-activation`
- `gen client push`
- `gen client deploy`
- `gen client install`

Examples:

```bash
gen client build-activation --wallet alice --request-file ./activation-request.json
gen client sign-and-submit-activation --wallet alice --unsigned-activation-file ./unsigned-activation.txt
gen client push --wallet alice --account grd@... --file ./contract_modules.json
gen client deploy --wallet alice --account grd@... --contract-code-id grd@...
gen client install --wallet alice --account grd@... --contract grd@... --component-type-index 1
```

Exceptions:

- `gen client transfer` requires `--wallet <NAME>` explicitly

`gen client submit-activation` and `gen wallet submit-activation` are intentionally not listed above because they submit already-signed bytes and do not use a wallet.

## Client Commands

### Wallet-Backed Commands

#### `gen client build-activation [NAME]`

Build a canonical unsigned activation with the selected wallet.

This shares the same arguments and implementation as `gen wallet build-activation [NAME]`.

Behavior:

- if `NAME` is omitted, the active wallet is used

Flags:

- `--wallet <NAME>`: named form for the wallet name
- `--component-id <COMPONENT_ID>`: target component ID when building from flags
- `--method <METHOD>`: contract method name when building from flags
- `--params <JSON_OBJECT>`: optional method parameters as a JSON object keyed by ABI parameter name
- `--args <JSON_ARRAY>`: optional method parameters as a JSON array in ABI parameter order
- `--request <JSON_OBJECT>`: inline JSON request with `component_id`, `function`, and optional `params`
- `--request-file <PATH>`: file containing the same JSON request

Examples:

```bash
gen client build-activation alice --component-id grd@...,grd@... --method mint
gen client build-activation alice --component-id grd@...,grd@... --method mint --args '["grd@...",["1000"]]'
gen client build-activation alice --request '{"component_id":"grd@...,grd@...","function":"mint","params":{"holder":"grd@...","amount":["1000"]}}'
gen client build-activation alice --request-file ./activation-request.json
```

#### `gen client sign-activation [NAME]`

Sign a canonical unsigned activation with the selected wallet and print the signed activation in
hex.

This is the canonical client command. `gen wallet sign-activation [NAME]` is the wallet alias.

Behavior:

- if `NAME` is omitted, the active wallet is used

Flags:

- `--wallet <NAME>`: named form for the wallet name
- `--unsigned-activation <HEX_OR_BASE64>`: inline unsigned activation text
- `--unsigned-activation-file <PATH>`: file containing unsigned activation text
- `--activation-tag <U32>`: override the activation tag before signing to make an otherwise-identical activation unique

Examples:

```bash
gen client sign-activation alice --unsigned-activation 0x...
gen client sign-activation --unsigned-activation-file ./unsigned-activation.txt
gen client sign-activation alice --unsigned-activation-file ./unsigned-activation.txt --activation-tag 77
gen wallet sign-activation alice --unsigned-activation 0x...
```

#### `gen client sign-and-submit-activation [NAME]`

Sign and submit a canonical unsigned activation with the selected wallet.

This shares the same arguments and implementation as `gen wallet sign-and-submit-activation [NAME]`.

Behavior:

- if `NAME` is omitted, the active wallet is used

Flags:

- `--wallet <NAME>`: named form for the wallet name
- `--unsigned-activation <HEX_OR_BASE64>`: inline unsigned activation text
- `--unsigned-activation-file <PATH>`: file containing unsigned activation text
- `--activation-tag <U32>`: override the activation tag before signing to make an otherwise-identical activation unique
- `--no-wait`: return after submission without waiting for the activation result

Examples:

```bash
gen client sign-and-submit-activation alice --unsigned-activation 0x...
gen client sign-and-submit-activation --unsigned-activation-file ./unsigned-activation.txt --activation-tag 77 --no-wait
gen wallet sign-and-submit-activation alice --unsigned-activation-file ./unsigned-activation.txt
```

#### `gen client balance`

Check the token balance for one token contract.

Behavior:

- if `--account` is supplied, the balance is queried for that account
- otherwise, the selected wallet is used
- if `--wallet` is omitted, the active wallet is used

Flags:

- `--wallet <NAME>`: use a specific wallet
- `--account <ACCOUNT>`: query a specific `GvmAccount` (bech32m, HRP `grd@`) directly instead of using a wallet
- `--token-contract <GVM_CONTRACT>`: query a specific token contract instead of the default GEN token

Output:

- text output includes `Balance`, `Symbol`, and `Name`
- JSON output includes `account`, `token_contract`, `balance`, `symbol`, and `name`

Examples:

```bash
gen client balance
gen client balance --wallet alice
gen client balance --account grd@...
gen client balance --wallet alice --token-contract grd@...
```

#### `gen client balances`

Check all token balances for an account.

Behavior:

- if `--account` is supplied, the balances are queried for that account
- otherwise, the selected wallet is used
- if `--wallet` is omitted, the active wallet is used

Flags:

- `--wallet <NAME>`: use a specific wallet
- `--account <ACCOUNT>`: query a specific `GvmAccount` (bech32m, HRP `grd@`) directly instead of using a wallet

Output:

- text output prints one `grd@...` token contract block per balance with `Balance`, `Symbol`, and `Name`
- JSON output is keyed by token contract string with `balance`, `symbol`, and `name` values for each token

Examples:

```bash
gen client balances
gen client balances --wallet alice
gen client balances --account grd@...
```

#### `gen client transfer`

Transfer tokens from the selected wallet holder.

Flags:

- `--wallet <NAME>`: source wallet name; this account is debited and used as the signer
- `--to <RECIPIENT>`: a 1-part account locator (`grd@...`)
- `--amount <SUBUNITS>`: amount in token subunits as a decimal string
- `--token-contract <GVM_CONTRACT>`: deployed token contract to use for `--to`; defaults to the GEN token contract from the genesis migration and must expose a compatible holder transfer ABI
- `--with-confirmation`: wait for the receiving holder callback instead of fire-and-forget transfer mode
- `--no-wait`: return after submission without waiting for the activation result

Notes:

- `--to` accepts only a `GvmAccount` in bech32m form (HRP `grd@`); any other input (raw `0x...` hex, multi-part component locators, etc.) is rejected at argv-parse time
- `--to` uses default routing based on `--token-contract` or the default GEN token contract
- the command generates a fresh random activation tag for each transfer submission, so repeated transfers with the same parameters do not hit duplicate-activation replay protection
- advanced routing should use detached activation flow:
  `gen client build-activation` or `gen wallet build-activation`, then either
  `gen wallet sign-and-submit-activation` or `gen wallet sign-activation` followed by
  `gen wallet submit-activation`; `submit-activation` expects signed bytes, not the unsigned build output
- source wallet routing remains default-routed for now; full canonical `from` paths are not supported

Examples:

```bash
gen client transfer --wallet alice --to grd@... --amount 1000
gen client transfer --wallet alice --to grd@... --amount 1000 --token-contract grd@...
gen client transfer --wallet alice --to grd@... --amount 1000 --with-confirmation
```

#### `gen client faucet`

Bootstrap (and optionally fund) an account via the well-known faucet. The faucet signs the activation; the recipient is resolved from the flags below.

Flags:

- recipient (one of, all optional):
  - `--to <RECIPIENT>`: a `GvmAccount` (`grd@...`)
  - `--wallet <NAME>`: the named wallet's account is the recipient
  - if neither is set, the active wallet's account is used
- one of:
  - `--amount <SUBUNITS>`: amount in subunits to transfer from the faucet (must be `> 0`)
  - `--create-account-only`: create the recipient account without funding it
- `--token-contract <GVM_CONTRACT>`: defaults to the genesis FT (GEN); funded path only
- `--without-confirmation`: use fire-and-forget `transfer` instead of the default `transfer_with_confirmation`; funded path only
- `--no-wait`: return after submission without waiting for the activation result

Notes:

- shares its implementation with `gen wallet faucet`; the two commands accept the same flags and behave identically
- with `--create-account-only` the faucet submits a bare account-creation activation for the recipient
- with `--amount` the FT contract auto-creates the recipient account, installs its holder, and credits the amount in a single faucet-signed activation
- funded faucet submissions generate a fresh random activation tag automatically, so repeated requests for the same amount do not hit duplicate-activation replay protection

Examples:

```bash
gen client faucet --wallet alice --create-account-only
gen client faucet --to grd@... --create-account-only
gen client faucet --to grd@... --amount 1000
gen client faucet --to grd@... --amount 1000 --token-contract grd@... --without-confirmation
```

### Wallet-Free Raw Submission

#### `gen client submit-activation`

Submit a pre-signed canonical activation.

Flags:

- `--signed-activation <HEX_OR_BASE64>`: inline signed activation encoded as 0x-prefixed hex or base64
- `--signed-activation-file <PATH>`: file containing signed activation text encoded as 0x-prefixed hex or base64
- `--no-wait`: return after submission without waiting for the activation result

Examples:

```bash
gen client submit-activation --signed-activation 0x...
gen client submit-activation --signed-activation-file ./signed-activation.txt
gen client submit-activation --signed-activation-file ./signed-activation.txt --no-wait
```

## JSON Output

Wallet commands support:

```bash
gen wallet <subcommand> ... --json
```

Client commands support:

```bash
gen client <subcommand> ... --json
```

Use JSON mode for scripts, CI, and structured automation.

## Security Notes

- The seed or recovery phrase is shown once on wallet creation. Record it immediately.
- The wallet store does not keep the seed or mnemonic.
- Avoid `--plaintext` except for disposable local environments.
- `export private-key` prints the private key to stdout and should be used sparingly.
- Raw activation signing and submission are advanced flows. Only sign bytes you trust and understand.
