# Gen Framework

The unified entrypoint for working with the Gen blockchain — write smart contracts
with Genie, build off-chain scripts and dApps with the client SDK, or operate
accounts and submit transactions with the `gen` CLI.

## Contents

- [What is Gen?](#what-is-gen)
- [What is the Gen Framework?](#what-is-the-gen-framework)
- [Setup](#setup)
  - [Flow 1: Devcontainer](#flow-1-devcontainer)
    - [1A) GitHub Codespaces](#1a-github-codespaces)
    - [1B) Local Devcontainer (VS Code / Cursor)](#1b-local-devcontainer-vs-code--cursor)
  - [Flow 2: Local Toolchain + `gen` Binary (No Devcontainer)](#flow-2-local-toolchain--gen-binary-no-devcontainer)
- [Upgrading (Existing Users)](#upgrading-existing-users)
- [Choose Your Path](#choose-your-path)
- [More Information](#more-information)

> **Version**: This documentation is for gen-framework **v0.15.0**.
> All commands below use this version. To use a different version, replace `0.15.0` with the desired version number, or omit `--tag` / `--version` flags entirely to get the latest release.

## What is Gen?

Gen is a decentralized blockchain platform designed for **sharded, asynchronous** execution of smart contracts.

At a high level:

- **Sharded architecture**: contract state and execution can scale across multiple shards.
- **Async interaction model**: cross-entity and cross-shard calls are asynchronous by design.
- **GVM runtime**: contracts run on the Gen Virtual Machine (GVM).
- **Modular contract model**: contracts are built from components/roles that can interact locally and remotely.
- **Developer tooling**: the `gen` CLI and SDKs support scaffolding, building, deployment, and testing.

## What is the Gen Framework?

Gen Framework is the umbrella that ships every toolkit you need to work with the
Gen blockchain. One release, three primary use cases:

- **Genie SDK** — write Rust smart contracts that compile to GVM-compatible artifacts. Macros for components/roles, async messaging, storage primitives, and project scaffolds.
- **Client SDK (`client-sdk`, `client-sdk-macros`)** — typed Rust clients for off-chain code: build payloads, sign with a `GenSigner`, submit via `GenClient`. Use it from scripts, dApps, indexers, or integration tests.
- **`gen` CLI** — wallet management, contract lifecycle (`push` → `deploy` → `install`), reads, transfers, and node operation. Drives the chain from a shell.

Supporting infrastructure used by all three:

- Contract libraries and primitives (Genesis framework, common roles).
- Test tooling (`gen-test-tools`, validator-mode helpers).
- Build tooling (`gen genie` / `cargo genie`) for contract compilation and project scaffolding.

## Setup

This setup gets you everything you need for **any** of the three usage paths below.
You only run it once. Pick one of the two flows — they are independent.

### Flow 1: Devcontainer

#### 1A) GitHub Codespaces

##### Prerequisites

- A GitHub account with access to create Codespaces.
- GitHub CLI (`gh`) installed and authenticated:

  ```bash
  brew install gh
  gh auth login
  gh auth setup-git
  ```

- A GitHub token that can read `gen-bc/gen-framework-preview`.
  For external users, this is required because the Codespace downloads
  release assets from `gen-bc/gen-framework-preview` during
  `.devcontainer/post-create.sh`.

##### Steps

1. Create your working directory and download the devcontainer bundle:

   ```bash
   mkdir my-gen-workspace && cd my-gen-workspace
   git init
   gh release download v0.15.0 -R gen-bc/gen-framework-preview -p "devcontainer.tar.gz"
   tar -xzf devcontainer.tar.gz && rm devcontainer.tar.gz
   ```

2. Create an initial commit, then create the GitHub repository and push it:

   ```bash
   git add .
   git commit -m "Initial commit"
   gh repo create my-gen-workspace --private --source . --push
   ```

3. Create a Codespaces user secret named `GH_TOKEN` and associate it with your repository.
   The secret value must be a GitHub token that can read `gen-bc/gen-framework-preview`.

   Using GitHub CLI:

   ```bash
   gh auth refresh -h github.com -s codespace
   gh secret set GH_TOKEN --user --app codespaces --repos <your-github-user>/my-gen-workspace --body "$(gh auth token)"
   ```

   If `gh auth refresh` says `GH_TOKEN` is already being used for authentication,
   unset it first and retry:

   ```bash
   unset GH_TOKEN
   gh auth refresh -h github.com -s codespace
   ```

   Or in the GitHub web UI:

   - Go to **Settings > Codespaces > Secrets**
   - Create a new secret named `GH_TOKEN`
   - Set repository access to `<your-github-user>/my-gen-workspace`

4. Create a Codespace from the repository:

   ```bash
   gh codespace create -R <your-github-user>/my-gen-workspace
   ```

   Or open the [Codespaces page for your repository](https://github.com/codespaces/new?repo=<your-github-user>/my-gen-workspace)
   and click **Create codespace**. If `GH_TOKEN` is not already configured for this
   repository, GitHub will prompt you for it on that page because this devcontainer
   recommends it.

5. Wait for the devcontainer setup to complete.
6. Continue at [Choose Your Path](#choose-your-path).

#### 1B) Local Devcontainer (VS Code / Cursor)

##### Prerequisites

- GitHub CLI (`gh`) installed and authenticated:

  ```bash
  brew install gh
  gh auth login
  gh auth setup-git
  ```

- Docker Desktop installed and running:

  ```bash
  docker --version
  docker info
  ```

  If Docker is not installed, install Docker Desktop first: <https://www.docker.com/products/docker-desktop/>.

- Dev Containers extension installed in VS Code/Cursor: <https://marketplace.visualstudio.com/items?itemName=ms-vscode-remote.remote-containers>.
  This extension is what surfaces the **Reopen in Container** action in step 4 below — without it, the option will not appear.

##### Steps

1. Create your working directory, then download and extract `devcontainer.tar.gz`:

   ```bash
   mkdir my-gen-workspace && cd my-gen-workspace
   git init
   gh release download v0.15.0 -R gen-bc/gen-framework-preview -p "devcontainer.tar.gz"
   tar -xzf devcontainer.tar.gz && rm devcontainer.tar.gz
   ```

2. Set `GH_TOKEN` so the container can fetch private dependencies and install the `gen` CLI:

   ```bash
   export GH_TOKEN=$(gh auth token)
   echo 'export GH_TOKEN=$(gh auth token)' >> ~/.zshrc
   ```

3. Open from terminal so the editor inherits env vars:

   ```bash
   code .
   # or
   cursor .
   ```

4. Click **Reopen in Container**. If you don't see this option, install the
   [Dev Containers extension](https://marketplace.visualstudio.com/items?itemName=ms-vscode-remote.remote-containers)
   and reload the window.
5. Continue at [Choose Your Path](#choose-your-path).

If `GH_TOKEN` is missing, devcontainer setup now fails explicitly so the
missing GitHub auth is visible immediately. Set `GH_TOKEN` on the host, reopen
in container, or run `gh auth login` inside the container and re-run
`.devcontainer/post-create.sh`.

The extracted bundle also includes IDE integration and helper scripts (the
same files that `gen genie init-contract` scaffolds automatically when you start a
contract project):

- `.vscode/launch.json` — Run and Debug panel entries for building contracts and running contract tests
- `.vscode/settings.json` — routes Rust Analyzer test/debug buttons through the validator-aware cargo wrapper
- `.vscode/bin/cargo` — cargo shim that ensures a local validator for test commands
- `scripts/` — `genie-build.sh`, `ensure-local-validator.sh`, `cargo-with-local-validator.sh`, `test-with-local-validator.sh`

### Flow 2: Local Toolchain + `gen` Binary (No Devcontainer)

#### Prerequisites

- GitHub CLI (`gh`) installed and authenticated ([install instructions](https://cli.github.com)):

  ```bash
  brew install gh   # macOS — for Linux, see link above
  gh auth login
  ```

#### Steps

1. Run the install script — it downloads the correct `gen` binary for your OS/architecture, adds it to your PATH, and installs Rust + the RISC-V toolchain:

   ```bash
   gh release download v0.15.0 -R gen-bc/gen-framework-preview -p "install.sh" && bash install.sh --version 0.15.0
   ```

   If Docker is installed and reachable, `install.sh` also builds a local
   `gen-cli:latest` Docker image so `gen-test-tools` can use `test-container`
   mode without a manual `docker build`.

2. Continue at [Choose Your Path](#choose-your-path).

<details>
<summary>Manual setup (without install script)</summary>

If you prefer to install manually:

1. Install Rust (via [rustup](https://rustup.rs/)):

   ```bash
   curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
   source "$HOME/.cargo/env"
   ```

2. Download the `gen` CLI for your OS/architecture:

   - macOS (Apple Silicon / arm64):

     ```bash
     gh release download v0.15.0 -R gen-bc/gen-framework-preview -O ~/.local/bin/gen -p "gen-darwin-arm64"
     chmod +x ~/.local/bin/gen
     ```

   - Linux (x86_64):

     ```bash
     gh release download v0.15.0 -R gen-bc/gen-framework-preview -O ~/.local/bin/gen -p "gen-linux-x86_64"
     chmod +x ~/.local/bin/gen
     ```

   - Linux (arm64):

     ```bash
     gh release download v0.15.0 -R gen-bc/gen-framework-preview -O ~/.local/bin/gen -p "gen-linux-arm64"
     chmod +x ~/.local/bin/gen
     ```

3. If `~/.local/bin` is not already on your `PATH`, add it:

   ```bash
   export PATH="$HOME/.local/bin:$PATH"
   # Persist (adjust for your shell config file):
   echo 'export PATH="$HOME/.local/bin:$PATH"' >> ~/.zshrc
   ```

4. Install the development dependencies (`protoc`, Rust, and the RISC-V toolchain):

   ```bash
   gen genie install-env --install
   ```

</details>

## Upgrading (Existing Users)

There are three independent upgrade activities — apply the ones that match
your setup, and keep all three at the same release tag:

1. **The `gen` CLI binary** on your machine — for local-toolchain users, or
   for devcontainer / Codespaces users who want a quick in-container bump
   without rebuilding.
2. **The devcontainer bundle** (`.devcontainer/`, `.vscode/`, `scripts/`,
   `.gen-framework-version`) — for devcontainer / Codespaces users only.
   The rebuild's `post-create.sh` reinstalls `gen` to the new release
   automatically, so devcontainer / Codespaces users typically do this
   *instead of* step 1.
3. **The framework / SDK crates** your project depends on via Cargo —
   needed by any project that consumes the SDK.

### Upgrade the `gen` CLI binary

```bash
gen --upgrade
```

Downloads the latest `gen` binary for your platform, verifies its checksum,
and replaces the binary in place. Run `gen --version` afterwards to confirm.

- **Devcontainer / Codespaces users:** running `gen --upgrade` inside the
  container bumps just the binary on the container's writable layer — it does
  not survive a `Rebuild Container`. To make the upgrade persist across
  rebuilds, refresh the bundle (next section).
- **Local-toolchain users** who installed via `install.sh`: `gen --upgrade`
  is the fastest path; re-running `install.sh --version v<NEW>` also works.

### Refresh the devcontainer bundle (devcontainer / Codespaces only)

Picks up any changes to `.devcontainer/`, `.vscode/`, or `scripts/` between
releases, and re-pins the in-container `gen` install via the bundle's
version-templated `post-create.sh`. Run these from your **workspace root**
(host or container — the workspace is a bind mount):

1. Download and extract the new bundle (overwrites `.devcontainer/`,
   `.vscode/`, `scripts/`, and `.gen-framework-version`):

   ```bash
   gh release download v<NEW> -R gen-bc/gen-framework-preview -p "devcontainer.tar.gz"
   tar -xzf devcontainer.tar.gz && rm devcontainer.tar.gz
   ```

2. Commit the refresh so the version pin is tracked:

   ```bash
   git add .devcontainer .vscode scripts .gen-framework-version
   git commit -m "Bump devcontainer bundle to v<NEW>"
   ```

3. Rebuild the container so the new `post-create.sh` runs:
   - VS Code / Cursor: Command Palette → **Dev Containers: Rebuild Container**.
   - Codespaces: Command Palette → **Codespaces: Rebuild Container**.

Named-volume caches survive the rebuild (`~/.cargo`, `~/.rustup`,
`~/.config/gh`, `devcontainer_target`), so Rust toolchains, cargo registry,
and `gh` auth don't re-fetch.

### Upgrade the framework / SDK crates in your project

The framework crates (`genie`, `client-sdk`, `client-sdk-macros`,
`gen-test-tools`, …) are git dependencies pinned to a release tag in your
`Cargo.toml`. Bump the `tag` value to the new version and run `cargo update`.
Keep the CLI version and the crate tag in sync — running an older `gen`
against contracts built with newer SDK crates (or vice versa) is not
supported.

> Access to private releases requires a GitHub token that can read
> `gen-bc/gen-framework-preview` — the same token used during initial setup.

## Choose Your Path

Setup done. Pick the toolkit that matches what you want to do next — each path
has a dedicated onboarding guide that takes you from zero to a working first
action, plus links to the full reference docs once you're ready.

| If you want to... | Onboarding guide | Reference docs |
|---|---|---|
| Manage a wallet, send transactions, run a node | [CLI](developer-guide/CLI.md) | [CLI_DEEP_DIVE](developer-guide/CLI_DEEP_DIVE.md), [WALLET_DEEP_DIVE](developer-guide/WALLET_DEEP_DIVE.md) |
| Write a script or app that talks to the chain | [Client SDK](developer-guide/CLIENT_SDK.md) | [client-sdk](client-and-test-utils/client-sdk/README.md) |
| Write smart contracts in Rust | [Smart Contracts](developer-guide/SMART_CONTRACTS.md) | [example-contracts](contract-libs/example-contracts/README.md), [genie](contract-libs/genie/README.md) |

The three paths are independent — pick whichever fits the task at hand, or follow
multiple in sequence (e.g. build a contract, then write a script that calls it,
then operate it from the CLI).

## More Information

- [CLI onboarding](developer-guide/CLI.md) — your first five minutes with `gen` (wallet → faucet → transfer).
- [Client SDK onboarding](developer-guide/CLIENT_SDK.md) — write your first off-chain script in Rust.
- [Smart Contracts onboarding](developer-guide/SMART_CONTRACTS.md) — initialize, build, and test a contract from scratch.
