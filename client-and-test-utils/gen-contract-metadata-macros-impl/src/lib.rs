//! Implementation helpers for `gen-contract-metadata` procedural macros.
//!
//! This crate is a normal Rust library (not a `proc-macro` crate) so it can be
//! called directly from tests to snapshot generated code.

mod describe_abi;

pub use crate::describe_abi::expand_describe_abi;
