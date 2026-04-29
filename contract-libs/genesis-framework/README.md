# Genesis-Framework ‑ Component-Based Smart Contract Primitives for the GVM

## Table of Contents

- [Overview](#overview)
- [How the GVM Component Architecture Works](#how-the-gvm-component-architecture-works)
  - [Core Concepts](#core-concepts)
  - [Component Lifecycle](#component-lifecycle)
  - [What makes Gen different?](#what-makes-gen-different)
  - [Architecture Example: Fungible Token](#architecture-example-fungible-token)
- [Protocol Index](#protocol-index)
- [Component Development Patterns](#component-development-patterns)
  - [1. Component-Based Design](#1-component-based-design)
  - [2. Installation Flow](#2-installation-flow)
  - [3. Cross-Component Communication](#3-cross-component-communication)
- [Contributing & Feedback](#contributing--feedback)

## Overview

Welcome to the **genesis-framework** source tree. Everything in this folder compiles to run on the **GVM (Gen Virtual Machine)** – the execution environment powering Metacomputer nodes with a modern component-role architecture.

The framework provides two essential capabilities:

1.  **Audited, reusable components** that smart-contract developers can install and compose instead of building complex protocol logic from scratch.
2.  **Reference implementations** showcasing best practices for the GVM component-role model, helping new contributors quickly understand real-world patterns.

---

## How the GVM Component Architecture Works

> 💡 **Note**: Throughout this documentation, we use the **Fungible Token protocol** as our primary example to illustrate these concepts and patterns.

### Core Concepts

- **Protocols** (`#[contract]`) define how a smart contract system operates, structuring all in-system behaviors and declaring entry points to the contract itself.
- **Components** are installable units within a protocol that can be installed on entities and interact with the system. Each protocol can have multiple components.
- **System Protocol** is derived from the implementation and can be reimplemented by other systems to integrate with the same protocol.
- **Entities** represent individual accounts that can own and install components.
- **Component Capabilities** determine what functionality a component installation provides (System = global state, Issuer = minting, Holder = balance management).

### Protocol & Component Lifecycle

1. **Protocol Definition** - Define how the smart contract system operates using the `#[contract]` macro, which structures behaviors and declares entry points
2. **Component Implementation** - Create installable units (components) within the protocol using various attribute macros (`#[entry]`, `#[view]`, `#[private]`, etc.)
3. **System Protocol Generation** - The framework derives a system protocol interface that other systems can implement for integration
4. **Installation** - Deploy components to entities with specific components using generated installer infrastructure
5. **Interaction** - Components communicate through generated router infrastructure for both local (sync) and remote (async) calls

### What makes Gen different?

- **Protocol-First Architecture** – smart contract systems are defined as protocols that structure behaviors and entry points, with components as installable units within those protocols.
- **Sharded & Asynchronous** – every `EntityId` represents its own synchronous unit. activating multiple components in the same entity can happen synchronously. Cross-entity calls are async and may be reordered by the scheduler.
- **Installation-time Configuration** – components receive configuration during installation and can return data for dependent components.
- **Type-Safe Component Communication** – generated client code ensures type-safe calls between components with compile-time and runtime verifications.

### Architecture Example: Fungible Token

```rust
// Protocol definition with component implementations
use genie::{Result, GvmComponentId, AmountInSubunits};

#[contract]
pub mod fungible_token {
    pub mod root {
        use genie::{deploy, installation_request, view};

        /// Root component with member fields for automatic storage.
        pub struct FungibleTokenSystem {
            metadata: Metadata,
            issuer_installed_flag: IssuerInstalledFlag,
        }

        impl FungibleTokenSystem {
            #[installation_request]
            pub async fn installation_request(
                &mut self,
                component_type: FungibleTokenComponents,
            ) -> Result<Metadata> {
                // Validate and approve component installation based on role
            }

            #[view]
            pub fn get_metadata(&self) -> Result<Metadata> {
                Ok(self.metadata.clone())
            }

            /// Deploy returns Self with initialized fields.
            /// Fields are automatically saved to storage after deployment.
            #[deploy]
            pub async fn deploy(name: String, symbol: String, ...) -> Result<Self> {
                Ok(Self {
                    metadata: Metadata::new(...),
                    issuer_installed_flag: IssuerInstalledFlag::default(),
                })
            }
        }
    }

    pub mod issuer {
        use super::root::Metadata;
        use genie::{install, Result};

        /// Stateless component - no member fields.
        pub struct FungibleTokenIssuer;

        impl FungibleTokenIssuer {
            #[owner]
            pub fn mint(destination: GvmComponentId, amount: AmountInSubunits) -> Result<()> {
                // Delegate minting to root component
            }

            /// Install returns Self. For stateless components, just return Self directly.
            #[install]
            pub async fn install(
                _metadata: Metadata,
            ) -> Result<Self> {
                Ok(Self)
            }
        }
    }

    pub mod holder {
        use super::root::Metadata;
        use genie::{install, Result};

        /// Holder component with member fields for balance tracking.
        pub struct FungibleTokenHolder {
            token_store: TokenStore,
            holder_metadata: HolderMetaData,
        }

        impl FungibleTokenHolder {
            #[owner]
            pub fn transfer_same_entity(&mut self, amount: AmountInSubunits, send_to: GvmComponentId) -> Result<()> {
                // Debit from self, credit to recipient
            }

            #[owner]
            pub fn transfer(&mut self, amount: AmountInSubunits, send_to: GvmComponentId) -> Result<()> {
                // fire-and-forget cross-entity transfer using spawn
            }

            #[owner]
            pub async fn transfer_with_confirmation(&mut self, amount: AmountInSubunits, send_to: GvmComponentId) -> Result<()> {
                // async cross-entity transfer with confirmation
            }

            #[view]
            pub fn balance(&self) -> Result<AmountInSubunits> {
                Ok(self.token_store.balance())
            }

            #[private]
            pub fn receive(&mut self, amount: AmountInSubunits) -> Result<()> {
                self.token_store.credit(amount)
            }

            /// Install returns Self with initialized fields.
            /// Fields are automatically saved to storage after installation.
            #[install]
            pub async fn install(
                metadata: Metadata,
            ) -> Result<Self> {
                Ok(Self {
                    token_store: TokenStore::new(),
                    holder_metadata: HolderMetaData::new(metadata),
                })
            }
        }
    }
}
```

Fully-qualified component call example:

```rust
// Generated client provides unified access to all components
let client = ContractClient::new(component_id);

// Access component methods through generated routers
client.holder.local.transfer_same_entity(amount, recipient_component);     // Local call (sync)
client.holder.local.transfer(amount, recipient_component); // Fire-and-forget remote call (sync, no await)
client.holder.remote.transfer_with_confirmation(amount, recipient_component).await; // Remote call with confirmation (async)

// Private methods have restricted visibility
client.holder.local.receive(amount); // pub(crate) - only accessible within same contract
```

- `client` – The protocol client instance providing unified access
- `holder` – The component being accessed
- `local`/`remote` – Router for sync/async method variants
- `transfer_same_entity` – The method defined in the component implementation

---

## Protocol Index

| Protocol | Description | Components |
|-----------|-------------|-------|
| **Fungible Token** | Standards-compliant token with mint/burn, transfer, and balance tracking | Root (metadata), Issuer (minting), Holder (balances) |
| … | More protocols are on the roadmap | _TBD_ |

Each directory contains:

- **Component implementations** (`*_contract.rs`) - Complete component implementations with all methods
- **Utilities** - Shared types, error definitions, and helper functions
- **Tests** - Unit and integration test suites
- **Generated infrastructure** - Automatically generated routers, clients, and installers

---

## Component Development Patterns

### 1. Component-Based Design

Components provide different capabilities within a protocol. Each component can be installed independently based on the installation logic defined in the root component.

Developers can define as many components as needed, but the root component is mandatory and must always be implemented.

A single root component will be similar to how smart contracts behave in other blockchains
where all the functionality sits on a single address.

- **Root Component**: Handles global state management and coordination logic, mandatory to implement
- **User Components**: Provide entity-specific functionality (e.g., Issuer, Holder) with different method visibility levels:
  - `#[public]` - Public entry points accessible externally
  - `#[view]` - Read-only methods for querying state
  - `#[owner]` - Methods accessible only by the component owner
  - `#[private]` - Internal methods with private permissions used for contract-internal coordination

#### Member Storage (Automatic Field Persistence)

Components can define struct fields that are automatically persisted to storage:

```rust
pub struct FungibleTokenHolder {
    token_store: TokenStore,       // Automatically loaded/saved
    holder_metadata: HolderMetaData, // Automatically loaded/saved
}
```

- **On load**: Fields are automatically loaded from storage before method execution
- **On save**: After mutable method execution (`&mut self`), fields are saved automatically
- **Installation/Deployment**: Methods annotated with `#[deploy]` or `#[install]` return `Result<Self>`, and fields are saved after successful completion

This eliminates manual `Storage::save()`/`Storage::load()` calls for component state management.

### 2. Installation Flow

#### System Installation (TBD)

See: [GF-155](https://linear.app/genlabs/issue/GF-155/add-installation-documentation-in-readme-files-inside-gen-framework)

System Installation Flow is yet to be defined.
We will add additional information in the future.

#### Component Installation

```rust
// Installation method for each component accepts by default 3 parameters,
// unless specified additional parameters in the #[install] method.
// 1. SystemId (The system unique address)
// 2. EntityId (To be installed on)
// 3. GenComponentId (The owning component)
fn install(&self, system_id: GenSystem, installed_on_entity: EntityId, owner: GenComponentId) -> impl Future<Output = Result<GenComponentId, GenieError>>

// Install components using generated installer infrastructure:

// Get the protocol installer
let installer = ContractClient::installer();

// Issuer component installation
let issuer_component = installer.issuer.install(
    system_id, installed_on_entity, owner).await?;

// Holder component installation
let holder_component = installer.holder.install(
    system_id, installed_on_entity, owner).await?;
```

### 3. Cross-Component Communication

```rust
// Generated client provides type-safe component access
let client = ContractClient::new(target_component_id);

// Call specific component implementations

// Same entity (synchronous calls)
client.holder.local.transfer_same_entity(amount, recipient_component)?;
client.holder.local.balance()?;

// Cross-entity (asynchronous calls)
client.holder.remote.transfer(amount, recipient_component).await?;
client.holder.remote.balance().await?;

// Private methods (restricted visibility)
client.holder.local.receive(amount)?; // Only accessible within same contract
```
