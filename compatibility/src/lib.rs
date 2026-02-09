//! Compatibility crate for cross-target allocation support.
//!
//! This crate provides a unified interface to allocation types that works
//! across both RISC-V (no_std) and native (std) targets.
//!
//! # Usage
//!
//! On any target, use the [prelude](prelude) for allocation types (std on host, alloc on riscv32):
//!
//! ```rust
//! use compatibility::prelude::*;
//!
//! // Vec and String work on both std and no_std targets
//! let _v: vec::Vec<i32> = vec::Vec::new();
//! let _s: String = String::from("hello");
//! ```
#![cfg_attr(target_arch = "riscv32", no_std)]

// 2. Conditionally pull in the alloc crate for no_std targets
#[cfg(target_arch = "riscv32")]
extern crate alloc;

/// 3. Create a module to unify exports
pub mod prelude {
    #[cfg(target_arch = "riscv32")]
    pub use alloc::{boxed::Box, string::String, vec};

    #[cfg(not(target_arch = "riscv32"))]
    pub use std::{boxed::Box, string::String, vec};
}
