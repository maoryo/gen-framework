//! Contract macro implementation.
//!
//! This module implements the `#[contract]` procedural macro, which transforms
//! annotated Rust modules into fully-functional GVM smart contracts.
//!
//! # Pipeline Architecture
//!
//! The macro operates in three distinct phases:
//!
//! ```text
//! ┌─────────────────┐     ┌─────────────────┐     ┌─────────────────┐
//! │   Phase 1       │     │   Phase 2       │     │   Phase 3       │
//! │   PARSING       │ ──> │   VALIDATION    │ ──> │   GENERATION    │
//! │                 │     │                 │     │                 │
//! │ - Extract AST   │     │ - Check root    │     │ - Entry points  │
//! │ - Find modules  │     │ - Validate sigs │     │ - Routers       │
//! │ - Collect info  │     │ - Check limits  │     │ - Installers    │
//! └─────────────────┘     └─────────────────┘     │ - Clients       │
//!                                                 │ - ABI           │
//!                                                 └─────────────────┘
//! ```
//!
//! # Module Structure
//!
//! ```text
//! contract_macro/
//! ├── mod.rs           <- This file (public API)
//! ├── types.rs         <- Shared data types
//! ├── parsing.rs       <- Phase 1: AST extraction
//! ├── validation.rs    <- Phase 2: Contract validation
//! ├── orchestration.rs <- Pipeline coordination
//! └── generation/      <- Phase 3: Code generation
//!     ├── mod.rs
//!     ├── components.rs   <- Per-component generation
//!     ├── helpers.rs
//!     ├── entry_points.rs
//!     ├── routers.rs
//!     ├── installers.rs
//!     └── contract.rs
//! ```
//!
//! # Usage
//!
//! ```ignore
//! use gen_macros::contract;
//!
//! #[contract]
//! pub mod my_contract {
//!     pub mod root {
//!         pub struct MyRoot;
//!         impl MyRoot {
//!             #[installation_request]
//!             pub async fn installation_request(
//!                 &mut self,
//!                 _component_type: MyContractComponents,
//!             ) -> Result<()> { ... }
//!
//!             #[deploy]
//!             pub async fn deploy() -> Result<Self> { ... }
//!
//!             #[view]
//!             pub fn get_value(&self) -> Result<u64> { ... }
//!         }
//!     }
//! }
//! ```
//!
//! # Module Contents
//!
//! The macro is organized into focused submodules:
//!
//! | Module            | Contents                                           |
//! |-------------------|----------------------------------------------------|
//! | `types.rs`        | `ComponentInfo`, `FunctionInfo`, `SelfKind`, etc.  |
//! | `parsing.rs`      | `parse_contract_module`, `extract_component_info`  |
//! | `validation.rs`   | Contract and function validation rules             |
//! | `orchestration.rs`| Main entry point and pipeline coordination         |
//! | `generation/`     | All code generation helpers and generators         |

pub(crate) mod generation;
pub(crate) mod metadata;
pub(crate) mod orchestration;
pub(crate) mod parsing;
pub(crate) mod types;
pub(crate) mod validation;

// Re-export the main implementation
pub(crate) use orchestration::contract_macro_impl;
