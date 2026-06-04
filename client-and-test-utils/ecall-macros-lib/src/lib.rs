//! ECall macros library for generating wrapper functions and user-side stubs
//!
//! This library provides functionality for:
//! - Generating wrapper functions for kernel-side ecall handling
//! - Generating user-side stub functions for ecall invocation
//! - Type validation and extraction utilities

pub mod loader_request_builders;
pub mod type_validation;
pub mod user_stubs;
pub mod wrapper_functions;

// Re-export the main public functions for backward compatibility
pub use wrapper_functions::generate_ecall_wrappers_from_trait;

pub use user_stubs::generate_user_side_stubs_from_trait;

pub use loader_request_builders::generate_loader_request_builders_from_trait;

pub use type_validation::extract_ecall_implementation_trait;
