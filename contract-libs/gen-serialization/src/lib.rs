//! Serialization traits for Gen blockchain types.
//!
//! This crate provides marker traits for types that are safe to serialize
//! and store in the Gen storage layer.
//!
//! This is a `no_std` crate that can be used in embedded environments and within
//! the Gen Virtual Machine (GVM) execution contexts.
//!
//! When the `std` feature is enabled, this crate also provides utilities for
//! generating JSON schemas for hex-encoded types.

#![cfg_attr(not(feature = "std"), no_std)]
// Serde feature requires alloc (hex_serde uses alloc::format!, String, etc.). The unused
// const ensures the compiler sees a use of alloc so the dependency is not dropped, and
// asserts that alloc is available when serde is enabled (e.g. in no_std without alloc, this fails to build).
#[cfg(feature = "serde")]
extern crate alloc;
#[cfg(feature = "serde")]
const _: usize = size_of::<alloc::collections::BTreeSet<u8>>();

use borsh::{BorshDeserialize, BorshSerialize};

mod packed_bytes;

/// Marker trait for types that are reviewed and approved for storage serialization.
///
/// Types implementing this trait have been verified to serialize safely and
/// deterministically using Borsh serialization. This serves as a security gate
/// to ensure only explicitly approved types can be stored in the storage layer.
///
/// # Safety
///
/// Implementations of this trait should only be added to types that:
/// - Have deterministic serialization (same input always produces same bytes)
/// - Have been reviewed for storage safety
/// - Do not contain sensitive data that should not be persisted
///
/// # Examples
///
/// ```ignore
/// use gen_serialization::GenSafeSerialize;
/// use borsh::{BorshSerialize, BorshDeserialize};
///
/// #[derive(BorshSerialize, BorshDeserialize)]
/// pub struct MyStorableType {
///     pub id: u64,
///     pub data: [u8; 32],
/// }
///
/// impl GenSafeSerialize for MyStorableType {}
/// ```
pub trait GenSafeSerialize: BorshSerialize + BorshDeserialize {}

// Serde macro for fixed-length hex types (no_std compatible)
#[cfg(feature = "serde")]
mod hex_serde;
#[cfg(feature = "std")]
mod numeric_string;

// JSON Schema utilities for hex-encoded types (only available with std feature)
#[cfg(feature = "std")]
mod json_schema;

#[cfg(feature = "std")]
pub use json_schema::{hex_json_schema, hex_string_len_with_prefix};

pub use packed_bytes::{
    PackedBytesError, PackedBytesResult, genzee_pack, genzee_unpack, genzee_unpack_into,
};
