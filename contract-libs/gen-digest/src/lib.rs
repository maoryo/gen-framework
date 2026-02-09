//! Cryptographic digest trait for Gen blockchain types.
//!
//! This crate provides the `HashDigest` trait, a standardized interface for computing
//! cryptographic hashes of data structures within the Gen blockchain system.
//!
//! This is a `no_std` crate that can be used in embedded environments and within
//! the Gen Virtual Machine (GVM) execution contexts.

#![no_std]

extern crate alloc;

use alloc::{boxed::Box, string::String, vec::Vec};
#[cfg(feature = "bytes")]
use bytes::Bytes;
use digest::Digest;

/// Trait for types that can be cryptographically hashed using digest algorithms.
///
/// Provides a standardized interface for computing cryptographic hashes of data
/// structures within the Gen blockchain system. Implementations must ensure
/// deterministic ordering and consistent encoding for blockchain integrity.
///
/// # Examples
///
/// ```ignore
/// use gen_digest::HashDigest;
/// use sha2::{Sha256, Digest};
///
/// impl HashDigest for MyStruct {
///     fn hash_digest<D: Digest>(&self, state: &mut D) {
///         self.field1.hash_digest(state);
///         state.update(self.field2.to_le_bytes());
///     }
/// }
/// ```
pub trait HashDigest {
    /// Computes the cryptographic hash of this type using the provided digest algorithm.
    ///
    /// Feeds the type's data into the hasher state in a deterministic manner.
    /// Implementations must ensure consistent field ordering and encoding.
    ///
    /// # Arguments
    ///
    /// * `state` - Mutable reference to the hasher state to update
    ///
    /// # Returns
    ///
    /// Nothing. Implementations update the provided hasher in-place.
    fn hash_digest<D: Digest>(&self, state: &mut D);
}

/// Blanket implementation of HashDigest for Box<T> where T implements HashDigest.
///
/// This allows boxed types to be hashed by delegating to the inner type's implementation,
/// which is useful for optimizing enum variant sizes while maintaining hash consistency.
impl<T: HashDigest + ?Sized> HashDigest for Box<T> {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        (**self).hash_digest(state);
    }
}

// Implementations for common primitive types
impl HashDigest for bool {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        state.update([if *self { 1u8 } else { 0u8 }]);
    }
}

impl HashDigest for u8 {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        state.update([*self]);
    }
}

impl HashDigest for u16 {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        state.update(self.to_le_bytes());
    }
}

impl HashDigest for u32 {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        state.update(self.to_le_bytes());
    }
}

impl HashDigest for u64 {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        state.update(self.to_le_bytes());
    }
}

impl<T: HashDigest> HashDigest for Option<T> {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        match self {
            Some(v) => {
                state.update([1u8]);
                v.hash_digest(state);
            }
            None => {
                state.update([0u8]);
            }
        }
    }
}

impl HashDigest for String {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        state.update(self.as_bytes());
    }
}

#[cfg(feature = "bytes")]
impl HashDigest for Bytes {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        state.update(self.as_ref());
    }
}

impl<HD: HashDigest> HashDigest for &[HD] {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        for item in *self {
            item.hash_digest(state);
        }
    }
}

impl<HD: HashDigest> HashDigest for Vec<HD> {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        self.as_slice().hash_digest(state);
    }
}
