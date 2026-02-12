#![cfg_attr(not(feature = "std"), no_std)]

// `alloc` is required for `no_std + alloc` builds.
#[cfg(not(feature = "std"))]
extern crate alloc;

// Unit tests in a `no_std` crate still run on the host and can use `std`,
// but `std` is not automatically in scope for the crate.
#[cfg(test)]
extern crate std;

pub mod abi;
pub mod access_modifiers;
pub mod artifacts_manifest;
pub mod describe_abi;
pub mod entry_point_configuration;
pub mod hex;
pub mod lifecycle;

pub use describe_abi::DescribeAbi;

/// Hidden re-exports for use by generated code from proc macros.
/// Not part of the public API.
#[doc(hidden)]
pub mod _private {
    #[cfg(not(feature = "std"))]
    pub use alloc::{collections::BTreeMap, vec::Vec};
    #[cfg(feature = "std")]
    pub use std::{collections::BTreeMap, vec::Vec};

    pub use crate::abi::abi_v1::{AbiTypeInfo, TypeName};
}
