//! System type registry and canonical ABI layouts for framework-provided types.
//!
//! This crate is the single source of truth for the set of system types exposed to
//! contracts via `genie`, and for the ABI layouts of those types used by tooling.

pub mod system_types;

pub use system_types::{
    SystemType, extract_type_name, get_layout, is_system_type, system_type_names,
};
