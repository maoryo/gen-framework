use borsh::{BorshDeserialize, BorshSerialize};
use core::any::TypeId;
use core::hash::{Hash, Hasher};
use sha2::{Digest, Sha256};
use twox_hash::XxHash64;

extern crate alloc;
use alloc::vec::Vec;

/// A storage key represented as raw bytes.
#[derive(Debug, Clone, PartialEq, Eq, BorshSerialize, BorshDeserialize, Hash, PartialOrd, Ord)]
pub struct StorageKey(pub Vec<u8>);

impl From<Vec<u8>> for StorageKey {
    fn from(v: Vec<u8>) -> Self {
        StorageKey(v)
    }
}

impl From<&[u8]> for StorageKey {
    fn from(s: &[u8]) -> Self {
        StorageKey(s.to_vec())
    }
}

impl AsRef<[u8]> for StorageKey {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

impl StorageKey {
    /// Generates a deterministic storage key by combining an object type with an optional storage key.
    ///
    /// This function creates a deterministic 32-byte key for database storage by:
    /// 1. When `key` is `None`: Uses the TypeId hash (8 bytes, zero-padded to 32 bytes)
    /// 2. When `key` is `Some`: Combines TypeId hash with the provided key using SHA-256 (32 bytes)
    ///
    /// The combination ensures that:
    /// - Different types produce different keys (type-based namespacing)
    /// - Same types with different StorageKeys produce different keys
    /// - The key generation is deterministic and reproducible
    /// - All instances of the same type share the same base key (when no StorageKey provided)
    ///
    /// # Arguments
    /// * `key` - Optional additional key material to include in the hash
    ///
    /// # Returns
    /// A fixed 32-byte array containing the deterministic hash
    pub fn generate_key<T: 'static>(key: Option<StorageKey>) -> [u8; 32] {
        let type_id = TypeId::of::<T>();
        let mut h = XxHash64::with_seed(0);
        type_id.hash(&mut h);
        let type_hash = h.finish();

        match key {
            None => {
                let mut result = [0u8; 32];
                result[..8].copy_from_slice(&type_hash.to_le_bytes());
                result
            }
            Some(storage_key) => {
                let mut sha = Sha256::new();
                sha.update(type_hash.to_le_bytes());
                sha.update(storage_key.as_ref());
                let digest = sha.finalize();
                digest.into()
            }
        }
    }
}
