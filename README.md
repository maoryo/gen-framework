# Gen Framework

Genie smart contract SDK and libraries for the Gen Virtual Machine (GVM).

## Prerequisites

- **Rust** (e.g. via [rustup](https://rustup.rs/))
- **GitHub CLI (`gh`)** — used to download the `gen` and `cargo-genie` binaries from releases. Install from [cli.github.com](https://cli.github.com/) or your package manager.

## Set up GitHub CLI and download tools

1. Install **gh** if you have not already (`brew install gh`), then log in and configure Git:

   ```bash
   gh auth login
   gh auth setup-git
   ```

2. Download the latest **gen** and **cargo-genie** binaries from this repository’s releases:

   ```bash
   gh release download -R gen-bc/eyal-gen-framework -D ~/bin -p "*"
   chmod +x ~/bin/gen
   chmod +x ~/bin/cargo-genie
   cp ~/bin/cargo-genie ~/.cargo/bin/
   ```

   This downloads the release assets into the current directory. Move the `gen` and `cargo-genie` binaries to a directory on your `PATH`, or set **`GEN_CLI_PATH`** to the full path of the `gen` binary so that tests and tooling can find it:

   ```bash
   export GEN_CLI_PATH=~/bin/gen
   ```

## Toolchain (Rust target and RISC-V tools)

**cargo-genie** can check and install the rest of the toolchain (RISC-V target, linker, objcopy) for you. From this repository root, run:

```bash
cargo genie install-env
```

Use `cargo genie install-env --install` to install missing dependencies non-interactively.

## Initialize a new contract

From this repository root, run:

```bash
cargo genie init-contract --gen-framework-path https://github.com/gen-bc/eyal-gen-framework
```

You will be prompted for the contract name and number of components. Or pass them directly:

```bash
cargo genie init-contract --name genie-contract --components 2
```

This creates a new contract directory (e.g. `genie-contract/`) with the contract crate and a test harness.

Default **`--gen-framework-path`** is `.` (current directory), so the new contract will use this repo as the framework. To use a different path or a git URL, pass `--gen-framework-path`.

## Build and test

```bash
cd genie-contract/genie-contract
cargo genie build
```

To run tests, the `gen` CLI must be available. Either add it to your `PATH` or set `GEN_CLI_PATH`:

```bash
cd genie-contract/tests
GEN_CLI_PATH=~/bin/gen cargo test -p my_contract_tests
```

## More information

See [developer-guide/GETTING_STARTED.md](developer-guide/GETTING_STARTED.md) for a full walkthrough, contract structure, and troubleshooting.
