# Gen Framework

Genie smart contract SDK and libraries for the Gen Virtual Machine (GVM).

## Devcontainer (recommended)

The fastest way to get started is with the included devcontainer, which installs Rust, the RISC-V toolchain, and the `gen` CLI automatically.

### Quick start: new contract from scratch

If you're starting a new contract project (not working inside the gen-framework repo):

1. Create your project folder and download the devcontainer config from the [latest release](https://github.com/gen-bc/gen-framework-preview/releases/latest):

   Download `devcontainer.tar.gz` manually from the link above, or use the GitHub CLI:

   ```bash
   mkdir my-contract && cd my-contract
   git init
   gh release download -R gen-bc/gen-framework-preview -p "devcontainer.tar.gz"
   tar -xzf devcontainer.tar.gz && rm devcontainer.tar.gz
   ```

2. Follow the [VS Code / Cursor](#vs-code--cursor-local) or [Codespaces](#github-codespaces) instructions below to open the folder in a devcontainer.

3. Once inside the container, initialize your contract:

   ```bash
   gen genie init-contract --name my-contract --components 1 --gen-framework-path https://github.com/gen-bc/gen-framework-preview
   ```

### VS Code / Cursor (local)

1. Install the **Dev Containers** extension

2. Set `GH_TOKEN` so the devcontainer can access private repos and download the gen CLI:

   ```bash
   # Generate a token from your existing gh session
   export GH_TOKEN=$(gh auth token)
   ```

   Add this to your shell profile (`~/.zshrc` or `~/.bashrc`) so it persists:

   ```bash
   echo 'export GH_TOKEN=$(gh auth token)' >> ~/.zshrc
   ```

3. Open the repository **from the terminal** so VS Code inherits the environment:

   ```bash
   code .
   ```

   Then click **Reopen in Container** when prompted.

4. The devcontainer will automatically install Rust, the RISC-V toolchain, and the gen CLI. You're ready to go — skip to [Initialize a new contract](#initialize-a-new-contract).

> **Alternative:** If you don't set `GH_TOKEN`, the setup will pause and ask you to run `gh auth login` inside the container. Your credentials are stored in a persistent Docker volume, so you only need to do this once.

### GitHub Codespaces

Open your contract repository (the one containing the `.devcontainer` folder from step 1) in a Codespace. Authentication is handled automatically — the Codespace has read access to gen-framework-preview for fetching dependencies and downloading the gen CLI.

---

## Manual setup

If you prefer not to use the devcontainer, install the prerequisites manually.

### Prerequisites

- **Rust** (e.g. via [rustup](https://rustup.rs/))
- **GitHub CLI (`gh`)** — used to download the `gen` CLI binary from releases. Install from [cli.github.com](https://cli.github.com/) or your package manager.

### Set up GitHub CLI and download tools

1. Install **gh** if you have not already, then log in and configure Git:

   ```bash
   brew install gh
   gh auth login
   gh auth setup-git
   ```

2. Download the latest **gen** CLI binary from this repository's releases:

   ```bash
   gh release download -R gen-bc/gen-framework-preview -D ~/bin -p "gen"
   chmod +x ~/bin/gen
   ```

   Move the `gen` binary to a directory on your `PATH`, or set **`GEN_CLI_PATH`** to the full path so that tests and tooling can find it:

   ```bash
   export PATH="$HOME/bin:$PATH"
   ```

   Persist it in your shell profile:

   ```bash
   echo 'export PATH="$HOME/bin:$PATH"' >> ~/.zshrc
   # or for bash:
   echo 'export PATH="$HOME/bin:$PATH"' >> ~/.bashrc
   ```

   ```bash
   export GEN_CLI_PATH=~/bin/gen
   ```

### Toolchain (Rust target and RISC-V tools)

The `gen` CLI can check and install the rest of the toolchain (RISC-V target, linker, objcopy) for you. Run:

```bash
gen genie install-env
```

Use `gen genie install-env --install` to install missing dependencies non-interactively.

## Initialize a new contract

Run:

```bash
gen genie init-contract --gen-framework-path https://github.com/gen-bc/gen-framework-preview
```

You will be prompted for the contract name and number of components. Or pass them directly:

```bash
gen genie init-contract --name genie-contract --components 2
```

This creates a new contract directory (e.g. `genie-contract/`) with the contract crate and a test harness.

Default **`--gen-framework-path`** is `.` (current directory), so the new contract will use this repo as the framework. To use a different path or a git URL, pass `--gen-framework-path`.

## Build and test

```bash
cd genie-contract
gen genie build genie-contract
```

To run tests, the `gen` CLI must be available. Either add it to your `PATH` or set `GEN_CLI_PATH`:

```bash
GEN_CLI_PATH=~/bin/gen cargo test -p genie-contract-tests
```

## More information

See [developer-guide/GETTING_STARTED.md](developer-guide/GETTING_STARTED.md) for a full walkthrough, contract structure, and troubleshooting.
