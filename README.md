# Gen Framework

Genie smart contract SDK and libraries for the Gen Virtual Machine (GVM).

## Contents

- [What is Gen?](#what-is-gen)
- [What is Gen Framework?](#what-is-gen-framework)
- [Setup for Contract Developers](#setup-for-contract-developers)
  - [Flow 1: Devcontainer](#flow-1-devcontainer)
    - [1A) GitHub Codespaces](#1a-github-codespaces)
    - [1B) Local Devcontainer (VS Code / Cursor)](#1b-local-devcontainer-vs-code--cursor)
  - [Flow 2: Local Toolchain + `gen` Binary (No Devcontainer)](#flow-2-local-toolchain--gen-binary-no-devcontainer)
- [Initialize a Contract](#initialize-a-contract)
- [Build and Test](#build-and-test)
  - [Recommended test workflows](#recommended-test-workflows)
  - [Troubleshooting contract tests](#troubleshooting-contract-tests)
- [More Information](#more-information)

> **Version**: This documentation is for gen-framework **v0.10.3**.
> All commands below use this version. To use a different version, replace `0.10.3` with the desired version number, or omit `--tag` / `--version` flags entirely to get the latest release.

## What is Gen?

Gen is a decentralized blockchain platform designed for **sharded, asynchronous** execution of smart contracts.

At a high level:

- **Sharded architecture**: contract state and execution can scale across multiple shards.
- **Async interaction model**: cross-entity and cross-shard calls are asynchronous by design.
- **GVM runtime**: contracts run on the Gen Virtual Machine (GVM).
- **Modular contract model**: contracts are built from components/roles that can interact locally and remotely.
- **Developer tooling**: the `gen` CLI and SDKs support scaffolding, building, deployment, and testing.

## What is Gen Framework?

Gen Framework is the full contract development stack for Gen.

At its core is **Genie**, our Rust RISC-V smart contract framework: you write contracts in Rust with Genie APIs/macros, then compile them into GVM-compatible artifacts.

Around Genie, Gen Framework also provides:

- **Contract libraries and primitives**: shared crates used by contracts for common patterns and interfaces.
- **Client SDK + macros (`client-sdk`, `client-sdk-macros`)**: typed clients for calling contract components from tests and off-chain code.
- **Test tooling (`gen-test-tools`)**: utilities for integration-style contract testing.
- **`gen genie` CLI workflows**: project scaffolding (`init-contract`), environment setup (`install-env`), and contract builds (`build`, `build-all`).
- **Project templates/scaffolds**: generated workspace structure with a contract crate and matching tests crate, already wired to framework dependencies.

## Setup for Contract Developers

This guide is for contract developers working in their own repository, where `gen-framework` is consumed as a dependency source in generated `Cargo.toml` files.

Choose one top-level flow. They are independent.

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

1. Create your contract repository directory and download the devcontainer bundle:

   ```bash
   mkdir my-contracts-repo && cd my-contracts-repo
   git init
   gh release download v0.10.3 -R gen-bc/gen-framework-preview -p "devcontainer.tar.gz"
   tar -xzf devcontainer.tar.gz && rm devcontainer.tar.gz
   ```

2. Create an initial commit, then create the GitHub repository and push it:

   ```bash
   git add .
   git commit -m "Initial commit"
   gh repo create my-contracts-repo --private --source . --push
   ```

3. Create a Codespaces user secret named `GH_TOKEN` and associate it with your contract repository.
   The secret value must be a GitHub token that can read `gen-bc/gen-framework-preview`.

   Using GitHub CLI:

   ```bash
   gh auth refresh -h github.com -s codespace
   gh secret set GH_TOKEN --user --app codespaces --repos <your-github-user>/my-contracts-repo --body "$(gh auth token)"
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
   - Set repository access to `<your-github-user>/my-contracts-repo`

4. Create a Codespace from the repository:

   ```bash
   gh codespace create -R <your-github-user>/my-contracts-repo
   ```

   Or open the repository on GitHub and click **Code > Codespaces > New with options**.
   If `GH_TOKEN` is not already configured for this repository, GitHub will
   prompt you for it on that page because this devcontainer recommends it.

5. Wait for the devcontainer setup to complete.
6. Initialize your contract using the example in [Initialize a Contract](#initialize-a-contract).
   For the devcontainer bundle, use `--extract-here` so the generated Rust
   workspace lives in the current repository root instead of a nested folder.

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

##### Steps

1. Create your contract repository directory (this is where you will run and test your contracts), then download and extract `devcontainer.tar.gz`:

   ```bash
   mkdir my-contracts-repo && cd my-contracts-repo
   git init
   gh release download v0.10.3 -R gen-bc/gen-framework-preview -p "devcontainer.tar.gz"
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

4. Click **Reopen in Container**.
5. Initialize your contract using the example in [Initialize a Contract](#initialize-a-contract).
   For the devcontainer bundle, use `--extract-here` so the generated Rust
   workspace lives in the current repository root instead of a nested folder.

If `GH_TOKEN` is missing, devcontainer setup now fails explicitly so the
missing GitHub auth is visible immediately. Set `GH_TOKEN` on the host, reopen
in container, or run `gh auth login` inside the container and re-run
`.devcontainer/post-create.sh`.

The extracted bundle also includes the IDE integration and helper scripts
(the same files that `init-contract` scaffolds automatically):

- `.vscode/launch.json` — Run and Debug panel entries for building the contract and running contract tests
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
   gh release download v0.10.3 -R gen-bc/gen-framework-preview -p "install.sh" && bash install.sh --version 0.10.3
   ```

   If Docker is installed and reachable, `install.sh` also builds a local
   `gen-cli:latest` Docker image so `gen-test-tools` can use `test-container`
   mode without a manual `docker build`.

2. Create your contract repository directory (this is where you will run and test your contracts):

   ```bash
   mkdir my-contracts-repo && cd my-contracts-repo
   git init
   ```

3. Initialize your contract using the example in [Initialize a Contract](#initialize-a-contract).

`init-contract` scaffolds the IDE integration (`.vscode/`) and helper scripts
(`scripts/`) automatically — no extra setup needed.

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
     gh release download v0.10.3 -R gen-bc/gen-framework-preview -O ~/.local/bin/gen -p "gen-darwin-arm64"
     chmod +x ~/.local/bin/gen
     ```

   - Linux (x86_64):

     ```bash
     gh release download v0.10.3 -R gen-bc/gen-framework-preview -O ~/.local/bin/gen -p "gen-linux-x86_64"
     chmod +x ~/.local/bin/gen
     ```

   - Linux (arm64):

     ```bash
     gh release download v0.10.3 -R gen-bc/gen-framework-preview -O ~/.local/bin/gen -p "gen-linux-arm64"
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

## Initialize a Contract

`init-contract` writes workspace dependencies (`genie`, `client-sdk`, `gen-test-tools`, etc.) into your generated `Cargo.toml`.

By default, `init-contract` creates a new workspace directory named after the
contract (for example `my-contract/`). If you are using the exported
devcontainer bundle, pass `--extract-here` to write the workspace into the
current repository root instead.

### Pin to a specific framework version (recommended for reproducibility)

If you are using the exported devcontainer bundle, initialize directly into the
current repository root:

```bash
gen genie init-contract \
  --extract-here \
  --name my-contract \
  --components 2 \
  --gen-framework-path https://github.com/gen-bc/gen-framework-preview#v0.10.3
```

Otherwise, use the default nested layout:

```bash
gen genie init-contract \
  --name my-contract \
  --components 2 \
  --gen-framework-path https://github.com/gen-bc/gen-framework-preview#v0.10.3
```

To list available release versions (tags):

```bash
gh release list -R gen-bc/gen-framework-preview
```

Avoid floating references (`#main` or no ref) for production projects, because generated dependencies can change unexpectedly over time.

## Build and Test

If you used `--extract-here`, the current directory is already the workspace
root. Otherwise, `init-contract` creates a workspace directory inside your
contracts repository, and build/test commands run from that generated folder:

```bash
cd my-contract
gen genie build my-contract
```

To run tests:

```bash
cargo test -p my-contract-tests
```

By default the test fixture starts a validator subprocess for each test run and
tears it down when it finishes — no extra setup required. The IDE integration
and helper scripts improve on this by keeping a single validator running across
runs (see [Recommended test workflows](#recommended-test-workflows)).

### Recommended test workflows

`init-contract` scaffolds `.vscode/` and `scripts/` so the workflows below
work out of the box (the devcontainer bundle includes the same files).

| Environment | Recommended workflow | Notes |
|-------------|----------------------|-------|
| VS Code / Cursor | Click **Run Test** or **Debug** on any `#[test]`, or use the Run and Debug panel entries | The `.vscode/bin/cargo` shim starts a local validator automatically via `scripts/ensure-local-validator.sh` |
| Terminal | `./scripts/test-with-local-validator.sh -p my-contract-tests` | Same as the IDE flow: starts a background validator, sets `GEN_VALIDATOR_MODE=external`, runs `cargo test` |
| Docker (test-container) | `GEN_VALIDATOR_MODE=test-container cargo test -p my-contract-tests` | Requires `gen-cli:latest` image; `install.sh` builds it automatically when Docker is reachable |
| Manual | Run `gen run-local-validator` in one terminal, then `GEN_VALIDATOR_MODE=external cargo test -p my-contract-tests` in another | Full control; no helper scripts needed |

### Troubleshooting contract tests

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

## More Information

See [developer-guide/GETTING_STARTED.md](developer-guide/GETTING_STARTED.md) for a full walkthrough, contract structure, and troubleshooting.
