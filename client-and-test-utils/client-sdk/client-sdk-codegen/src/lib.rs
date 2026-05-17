//! Shared code generation logic for the Gen client SDK.
//!
//! This library crate contains the core generation logic that is shared between:
//! - The `client-sdk-macros` proc-macro crate (compile-time macro expansion)
//! - The `cargo-genie` CLI tool (file-based code generation)
//!
//! The proc-macro crate uses `CARGO_MANIFEST_DIR` for path resolution, while the CLI
//! tool provides paths directly.

pub mod generator;
pub(crate) mod manifest;
pub(crate) mod reserved_names;
pub mod type_conversion;

mod file_generator;
pub use file_generator::{
    GenerationError, generate_contract_client_file, generate_contract_client_file_with_base_dir,
};
