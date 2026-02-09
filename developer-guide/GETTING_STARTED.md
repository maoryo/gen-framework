# Getting Started with Gen Framework Development

This guide provides a complete A-Z walkthrough for developing smart contracts on the Gen Virtual Machine (GVM) using the Genie SDK.

## Table of Contents

- [Prerequisites](#prerequisites)
- [Step 1: Install cargo-genie](#step-1-install-cargo-genie)
- [Step 2: Initialize a New Contract](#step-2-initialize-a-new-contract)
- [Step 3: Understand the Generated Contract Structure](#step-3-understand-the-generated-contract-structure)
- [Step 4: Build the Contract](#step-4-build-the-contract)
- [Step 5: Test the Contract](#step-5-test-the-contract)
- [Next Steps](#next-steps)
- [Troubleshooting](#troubleshooting)

---

## Prerequisites

Before you begin, ensure you have the following installed:

### 1. Rust Toolchain

Install Rust using [rustup](https://rustup.rs/):

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

Add the RISC-V target for GVM compilation:

```bash
rustup target add riscv32im-unknown-none-elf
```

### 2. RISC-V GNU Toolchain

You need the RISC-V linker and objcopy tools. Install based on your platform:

**macOS (Homebrew):**
```bash
brew tap riscv-software-src/riscv
brew install riscv-gnu-toolchain
```

**Ubuntu/Debian:**
```sh
sudo apt-get install gcc-riscv64-unknown-elf binutils-riscv64-unknown-elf
```

Verify installation:
```bash
riscv64-unknown-elf-ld --version
riscv64-unknown-elf-objcopy --version
```

### 3. Clone the Gen Repository

```bash
git clone https://github.com/gen-bc/gen
cd gen
```

---

## Step 1: Install cargo-genie

`cargo-genie` is the build tool for Genie smart contracts. Install it locally from the repository:

```bash
cd metacomputer
cargo install --path tools/cargo-genie
```

> **Note:** If you've previously installed cargo-genie and need to update it, use:
> ```bash
> cargo install --path tools/cargo-genie --force
> ```

Verify the installation:

```bash
cargo genie --version
```

You should see version output confirming the tool is installed.

---

## Step 2: Initialize a New Contract

Navigate to the gen-framework directory and create a new contract:

```bash
cd gen-framework
cargo genie init-contract --name my-token --components 2
```

This creates a complete project with:
- **Contract directory** (`my-token/my-token/`) - the actual smart contract (no_std, no_main)
- **Test environment** (`my-token/tests/`) - ready-to-use test scaffold with client-sdk
- **Root component** (always included, index 0)
- **2 additional components** (component_1 and component_2)

### Interactive Mode

You can also run without arguments for interactive prompts:

```bash
cargo genie init-contract
```

The tool will ask for:
1. **Contract name:** Must be lowercase with underscores/hyphens (e.g., `my_token`)
2. **Number of components:** Besides the mandatory root component

### Output

```log
⚙ Creating contract 'my-token' with 2 component(s)...
✓ Created Cargo.toml
✓ Created src/lib.rs
✓ Created src/my_token_errors.rs
✓ Created src/my_token_contract.rs
✓ Created tests/.cargo/config.toml
✓ Created tests/Cargo.toml
✓ Created tests/build.rs
✓ Created tests/src/lib.rs
✓ Created tests/tests/my_token_test.rs

✓ Contract 'my-token' created successfully at /path/to/my-token

Next steps:
  cd my-token/my-token
  cargo genie build

To run tests:
  cd my-token/tests
  cargo test
```

---

## Step 3: Understand the Generated Contract Structure

After initialization, your project has this structure:

```
my-token/                           # Outer project directory
├── my-token/                       # Contract itself (no_std, no_main)
│   ├── Cargo.toml
│   └── src/
│       ├── lib.rs                  # Main library entry point
│       ├── my_token_errors.rs      # Error type definitions
│       └── my_token_contract.rs    # Protocol and component implementations
└── tests/                          # Test environment (std)
    ├── .cargo/
    │   └── config.toml             # Overrides RISC-V target for host builds
    ├── Cargo.toml                  # Test crate dependencies
    ├── build.rs                    # Auto-builds contract before tests
    ├── src/
    │   └── lib.rs                  # Test utilities (optional)
    └── tests/
        └── my_token_test.rs        # Generated test with client-sdk setup
```

### IDE Setup: Two Workspaces Required

> **Important:** The contract (`my-token/my-token/`) and tests (`my-token/tests/`) are separate Rust workspaces with different targets:
> - The **contract** compiles to RISC-V (`riscv32im-unknown-none-elf`, `no_std`)
> - The **tests** compile to your host machine (`std`)
>
> To get proper IDE support (lints, autocomplete, go-to-definition) for both, **open two separate IDE windows**:
> 1. One window with `my-token/my-token/` as the workspace root (for contract development)
> 2. One window with `my-token/tests/` as the workspace root (for test development)
>
> If you open only the outer `my-token/` directory, rust-analyzer may not correctly resolve dependencies for both projects.

### Key Files

#### `my-token/Cargo.toml` (Contract)

```toml
[package]
name = "my-token"
edition = "2024"
rust-version = "1.91.1"

[dependencies]
borsh = { version = ">=1.5, <1.6.0", default-features = false, features = ["derive"] }
genie = { path = "../../genie" }
thiserror = { version = "2.0.12", default-features = false }

[features]
genie_contract = []  # Required! Enables entry point compilation

[lib]
crate-type = ["rlib", "staticlib"]
```

> **Important:** The `genie_contract` feature is mandatory for all Genie contracts.

#### `src/my_token_contract.rs`

This file contains the `#[contract]` macro that defines your contract:

```rust
use genie::contract;

#[contract]
pub mod my_token {
    /// Root component - handles global state and coordination
    pub mod root {
        use genie::{Result, deploy, installation_request};

        /// Component struct with optional member fields for automatic storage.
        pub struct MyTokenSystem;

        impl MyTokenSystem {
            #[installation_request]
            pub async fn installation_request(
                &mut self,
                _component_type: MyTokenComponents,
            ) -> Result<()> {
                Ok(())
            }

            /// Deploy returns Self. Fields (if any) are saved automatically.
            #[deploy]
            pub async fn deploy() -> Result<Self> {
                Ok(Self)
            }
        }
    }

    /// Component 1 - user-defined functionality
    pub mod component_1 {
        use genie::{Result, install};

        pub struct Component1;

        impl Component1 {
            /// Install returns Self. Fields (if any) are saved automatically.
            #[install]
            pub async fn install(
                _installation_return_value: (),
            ) -> Result<Self> {
                Ok(Self)
            }
        }
    }

    /// Component 2 - user-defined functionality
    pub mod component_2 {
        // Similar structure...
    }
}
```

### Understanding the Component Model

| Macro | Purpose | Usage |
|-------|---------|-------|
| `#[contract]` | Defines the protocol module containing all components | Applied to the main module |
| `#[deploy]` | System deployment entry point (root component only), returns `Result<Self>` | `async fn deploy(...) -> Result<Self>` |
| `#[installation_request]` | Root handler for component installation requests | `async fn installation_request(&mut self, component_type: ComponentsEnum) -> Result<ReturnType>` |
| `#[install]` | Component installation handler, returns `Result<Self>` | `async fn install(...) -> Result<Self>` |
| `#[view]` | Read-only public method, takes `&self` | `fn get_balance(&self) -> Result<u64>` |
| `#[owner]` | Method restricted to component owner | `fn transfer(&mut self, ...) -> Result<()>` |
| `#[public]` | Public entry point callable by anyone | `fn get_info(&self) -> Result<Info>` |
| `#[private]` | Internal method for contract-internal coordination | `fn receive(&mut self, ...) -> Result<()>` |

---

## Step 4: Build the Contract

Navigate to your contract directory and build:

```bash
cd my-token/my-token
cargo genie build
```

### What Happens During Build

1. **Error Scanning:** Discovers `#[error_type]` enums for ABI generation
2. **Module Discovery:** Finds all modules in the `#[contract]` block
3. **Compilation:** Builds to RISC-V target (`riscv32im-unknown-none-elf`)
4. **Linking (3 steps):**
   - Creates intermediate relocatable object
   - Embeds ABI JSON into the object
   - Final link with linker script for correct offsets
5. **Manifest Generation:** Creates a JSON manifest describing the built module artifacts (object + ABI)

### Build Output

After successful build, find artifacts in the contract's `artifacts/` directory:

```
my_token_0_root.o             # Root module ELF object
my_token_0_root.abi.json      # Root module ABI
my_token_1_component_1.o      # Component 1 ELF object
my_token_1_component_1.abi.json
my_token_2_component_2.o      # Component 2 ELF object
my_token_2_component_2.abi.json
my_token_modules.json         # Module manifest
```

The manifest is a versioned JSON object with module entries and relative paths:

```json
{
  "schema_version": "1.0",
  "package_name": "my-token",
  "contract_name": "my_token",
  "modules": [
    {
      "name": "root",
      "component_type_index": 0,
      "object_path": "my_token_0_root.o",
      "abi_path": "my_token_0_root.abi.json"
    }
  ]
}
```

### Build Options

```bash
# Verbose output for debugging
cargo genie build -v

# Build only a specific module
cargo genie build --module system

# Skip linking (compile only)
cargo genie build --no-link
```

### Build All Contracts

To build all contracts in a directory:

```bash
cargo genie build-all path/to/contracts

# Continue even if some fail
cargo genie build-all --keep-going
```

---

## Step 5: Test the Contract

When you create a contract with `cargo genie init-contract`, a complete test environment is automatically generated.

### Using the Generated Test Scaffold

Navigate to the tests directory and run:

```bash
cd my-token/tests
cargo test
```

> **Note:** The first run can take several minutes as it builds the contract and all dependencies.

### Generated Test File Structure

The generated `tests/tests/my_token_test.rs` includes:

```rust
//! Integration tests for the MyToken contract.

use client_sdk_macros::generate_component_client;
use gvm_integration_tests::blockchain::BlockchainMock;
use gvm_integration_tests::local_transport::LocalTransport;
use gvm_integration_tests::test_all_modes;
use tracing::info;

// Generated clients for each component
#[generate_component_client(
    "../my-token/artifacts/my_token_0_root.abi.json"
)]
pub mod my_token_root {}

#[generate_component_client(
    "../my-token/artifacts/my_token_1_component_1.abi.json"
)]
pub mod my_token_component_1 {}

// Test with both Emulator and Loader modes (on supported platforms)
test_all_modes! {
async fn my_token_basic_test(mode: GvmExecutorMode) -> Result<()> {
    info!("Running MyToken basic test in mode: {:?}", mode);

    let mut blockchain = BlockchainMock::builder().mode(mode).build();
    blockchain.start().await?;

    // Move blockchain into LocalTransport for client-sdk calls
    let transport = LocalTransport::new(blockchain);

    // TODO: Deploy and test your contract here

    Ok(())
}
}
```

### How the Test Build Works

The `tests/build.rs` automatically:
1. Detects changes in your contract source files
2. Runs `cargo genie build` to compile the contract
3. Generates ABI files used by `#[generate_component_client]`

This means you can edit your contract and simply run `cargo test` - the contract will be rebuilt automatically.

### Advanced Testing: Manual Setup

For more complex test scenarios, you can also write tests in the main integration test suite. See:
`gvm-integration-tests/` (at repo root)

### Example: Complete Client SDK Test

Here's a complete test example using the generated client SDK:

```rust
//! Fungible token test using client-sdk LocalTransport
use anyhow::ensure;
use client_sdk::types::AmountInSubunits;
use client_sdk_macros::generate_component_client;
use gvm_integration_tests::blockchain::{BlockchainMock, default_entity_string};
use gvm_integration_tests::genie_test_helpers::fungible_token_helpers::{
    DeployParams, install_holders, install_issuer, setup_fungible_token_system,
};
use gvm_integration_tests::local_transport::LocalTransport;
use gvm_integration_tests::test_all_modes;

// Generate typed client from ABI
#[generate_component_client(
    "../../../gen-framework/genesis-framework/fungible-token/artifacts/fungible_token_1_issuer.abi.json"
)]
pub mod fungible_token_issuer {}

#[generate_component_client(
    "../../../gen-framework/genesis-framework/fungible-token/artifacts/fungible_token_2_holder.abi.json"
)]
pub mod fungible_token_holder {}

test_all_modes! {
async fn simple_transfer_test(mode: GvmExecutorMode) -> Result<()> {
    // Create blockchain mock
    let mut blockchain = BlockchainMock::builder().mode(mode).build();
    blockchain.start().await?;

    // Deploy the fungible token system
    let system = setup_fungible_token_system(&mut blockchain, None).await?;

    // Install components
    let holders = install_holders(
        &mut blockchain,
        &system,
        &[&default_entity_string(2), &default_entity_string(3)]
    ).await?;
    let issuer = install_issuer(&mut blockchain, &system, &default_entity_string(1)).await?;

    // Create LocalTransport for client SDK calls
    let transport = LocalTransport::new(blockchain);

    // Create typed clients
    let client = client_sdk::Client::builder().transport(transport.clone()).build();
    let issuer_client: fungible_token_issuer::FungibleTokenIssuer<_> = client.at(issuer.component_id);
    let holder_clients: Vec<fungible_token_holder::FungibleTokenHolder<_>> =
        holders.iter().map(|h| client.at(h.component_id)).collect();

    // Mint tokens to holder 1
    let mint_amount = 1000_000_000_000u128; // 1000 tokens with 9 decimals
    issuer_client
        .mint(holders[0].component_id, AmountInSubunits::new(mint_amount))
        .await?;

    // Transfer tokens to holder 2
    let transfer_amount = 400_000_000_000u128;
    holder_clients[0]
        .transfer(
            AmountInSubunits::new(transfer_amount),
            holders[1].component_id,
            true  // with_confirmation
        )
        .await?;

    // Verify balances
    let balance1 = holder_clients[0].balance().await?;
    let balance2 = holder_clients[1].balance().await?;

    ensure!(balance1 == 600_000_000_000, "Holder 1 balance mismatch");
    ensure!(balance2 == 400_000_000_000, "Holder 2 balance mismatch");

    Ok(())
}
}
```

### Key Testing Concepts

#### 1. BlockchainMock

The `BlockchainMock` simulates the blockchain environment:

```rust
let mut blockchain = BlockchainMock::builder()
    .mode(GvmExecutorMode::Rvemu)  // or RiscVStdNative
    .build();
blockchain.start().await?;
```

#### 2. LocalTransport

Enables client SDK calls to execute locally (no HTTP):

```rust
let transport = LocalTransport::new(blockchain);
```

**Accessing the BlockchainMock after creating LocalTransport:**

When you pass `BlockchainMock` to `LocalTransport::new()`, ownership is transferred. If you need to access the mock later (e.g., for direct RPC calls or inspecting state), use the `blockchain_mock()` method:

```rust
// Create transport (takes ownership of blockchain)
let transport = LocalTransport::new(blockchain);

// Get shared reference to the mock for direct access
let mock: SharedBlockchainMock = transport.blockchain();

// Use the mock for direct RPC calls
{
    let mut mock_ref = mock.borrow_mut();
    mock_ref.some_rpc_method().await?;
}

// Meanwhile, client SDK calls still work through the transport
let client = Client::builder().transport(transport.clone()).build();
```

This pattern is useful when you need to:
- Call RPC methods directly on the mock
- Inspect blockchain state outside of client SDK
- Mix client SDK calls with direct mock manipulation

#### 3. Generated Clients

The `#[generate_component_client]` macro creates typed clients from ABI JSON:

```rust
#[generate_component_client("path/to/contract.abi.json")]
pub mod my_contract {}

let sdk_client = client_sdk::Client::builder().transport(transport).build();
let client = my_contract::MyContract::new(sdk_client, component_id);
client.some_method(args).await?;
```

### Running Tests

From the metacomputer directory:

```bash
# Run all integration tests
cargo test -p gvm-integration-tests

# Run a specific test
cargo test -p gvm-integration-tests simple_transfer_test

# Run with output
cargo test -p gvm-integration-tests -- --nocapture
```

> **Important:** The first test run may take a while as it builds all required contracts.

---

## Next Steps

1. **Study the Fungible Token Example:**
   - `gen-framework/genesis-framework/fungible-token/` - Complete token implementation
   - Shows system, issuer, and holder components

2. **Read the SDK Documentation:**
   - `gen-framework/genie/README.md` - Genie SDK reference
   - `gen-framework/genesis-framework/README.md` - Component architecture

3. **Explore Storage APIs:**
   ```rust
   // Manual storage (for ad-hoc data)
   Storage::save(value)?;           // Save by type
   Storage::load::<T>()?;           // Load by type
   Storage::load_guarded::<T>()?;   // Auto-save on drop

   // Member storage (automatic for component struct fields)
   // Fields in your component struct are automatically loaded/saved
   fn increase_balance(&mut self, amount: u64) {
       self.balance += amount;
   }

   ```

4. **Learn Component Communication:**
   ```rust
   let client = ContractClient::new(target_id);
   client.holder.local.method()?;           // Same entity (sync)
   client.holder.remote.method().await?;    // Cross-entity (async)
   ```

---

## Troubleshooting

### "riscv64-unknown-elf-ld not found"

Install the RISC-V GNU toolchain for your platform.

### "Missing required 'genie_contract' feature"

Add to your `Cargo.toml`:
```toml
[features]
genie_contract = []
```

### "Could not find #[contract] module"

Ensure your contract has a module marked with `#[contract]`:
```rust
use genie::contract;

#[contract]
pub mod my_contract {
    // ...
}
```

### "ABI file not found"

The `#[contract]` macro generates ABI during build. Ensure:
1. The contract builds successfully
2. You're looking in the contract's `artifacts/` directory

### Build Timeouts

First builds can take 10-20 minutes due to compilation. Set appropriate timeouts for cargo commands.

### Lock File Issues

If you see "Timeout waiting for build lock", either:
- Wait for another build to complete
- Remove `target/.genie-locks/<contract>.lock` if no build is running

---

## Quick Reference

| Command | Description |
|---------|-------------|
| `cargo install --path tools/cargo-genie` | Install cargo-genie |
| `cargo genie init-contract --name X --components N` | Create new contract with test scaffold |
| `cargo genie build` | Build contract (from contract directory) |
| `cargo genie build -v` | Build with verbose output |
| `cargo genie build-all` | Build all contracts in directory |
| `cargo test` | Run generated tests (from tests directory) |
| `cargo test -p gvm-integration-tests` | Run main integration test suite |

---

## Reference Projects

| Project | Location | Description |
|---------|----------|-------------|
| Fungible Token | `genesis-framework/fungible-token/` | Complete token with mint/burn/transfer |
| Test Contracts | `test-contracts/` | Various example contracts |
| Integration Tests | `gvm-integration-tests/` (at repo root) | Full test suite |
