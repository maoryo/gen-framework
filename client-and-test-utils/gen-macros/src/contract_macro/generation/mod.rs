//! Code generation phase for the contract macro.
//!
//! This module orchestrates all code generation for the contract macro system.
//! It is organized into focused submodules, each responsible for generating
//! specific parts of the contract infrastructure.
//!
//! # Submodules
//!
//! | Module         | Responsibility                                    |
//! |----------------|---------------------------------------------------|
//! | `helpers`      | Naming conventions, serialization, common utils   |
//! | `entry_points` | FFI wrapper generation for GVM runtime            |
//! | `routers`      | Local/Remote/Callback router structures           |
//! | `installers`   | Component installation infrastructure             |
//! | `contract`     | Contract-level client, traits, and enums          |
//!
//! # Generation Flow
//!
//! ```text
//! ParsedContract
//!       │
//!       ▼
//! ┌─────────────────────────────────────────────────────────────┐
//! │                    For each ComponentInfo                   │
//! │  ┌─────────────┐  ┌─────────────┐  ┌─────────────┐          │
//! │  │ Entry Points│  │   Routers   │  │  Installers │          │
//! │  │  (FFI)      │  │ (L/R/CB)    │  │ (non-root)  │          │
//! │  └─────────────┘  └─────────────┘  └─────────────┘          │
//! └─────────────────────────────────────────────────────────────┘
//!       │
//!       ▼
//! ┌─────────────────────────────────────────────────────────────┐
//! │                   Contract-Level Items                      │
//! │  ┌─────────────┐  ┌─────────────┐  ┌─────────────┐          │
//! │  │   Client    │  │   Traits    │  │ Components  │          │
//! │  │ (unified)   │  │ (per-comp)  │  │   (enum)    │          │
//! │  └─────────────┘  └─────────────┘  └─────────────┘          │
//! └─────────────────────────────────────────────────────────────┘
//! ```

pub(crate) mod components;
pub(crate) mod contract;
pub(crate) mod contract_refs;
pub(crate) mod entry_points;
pub(crate) mod helpers;
pub(crate) mod installers;
pub(crate) mod routers;

// Re-export items used by orchestration and other modules
pub(crate) use components::generate_all_components;
pub(crate) use contract::{
    build_role_map_and_components_metadata, generate_component_traits,
    generate_component_type_names, generate_contract_infrastructure,
};
pub(crate) use contract_refs::{
    OuterScopeReexportContext, SelfRefComponentInfo, generate_implementation_type,
    generate_instance_types, generate_outer_scope_reexports, generate_provider_component_refs,
    generate_self_ref_types,
};
