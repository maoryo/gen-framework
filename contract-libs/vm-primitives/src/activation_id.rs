use borsh::{BorshDeserialize, BorshSerialize};
use core::fmt;
use digest::Digest;
use gen_digest::HashDigest;

use crate::{EntityId, H256};

pub const ACTIVATION_ID_BYTES_LENGTH: usize = 64;
pub const ACTIVATION_ID_ENTITY_ID_STARTS_BYTES_INDEX: usize = 32;

/// A unique identifier for an activation within the Gen blockchain system.
///
/// An activation ID uniquely identifies an activation across the entire network.
/// It is derived from a 256-bit hash and provides cryptographic uniqueness
/// guarantees for activation tracking and referencing.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, BorshSerialize, BorshDeserialize, Ord, PartialOrd,
)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct ActivationId {
    // IMPORTANT: `hash` must remain before `entity_id`.
    // `Ord`/PartialOrd and Borsh layout rely on this field order so that
    // mempool ordering is first by hash, then by entity_id (see `activation_ordering` test).
    pub(super) hash: H256,
    pub(super) entity_id: EntityId,
}

impl ActivationId {
    /// Creates a new activation ID from a 256-bit hash.
    ///
    /// # Arguments
    ///
    /// * `value` - A 256-bit hash value that will uniquely identify this activation
    ///
    /// # Returns
    ///
    /// A new `ActivationId` instance wrapping the provided hash
    ///
    /// # Examples
    ///
    /// ```ignore
    /// use vm_primitives::{ActivationId, H256};
    ///
    /// let hash = H256::from([42; 32]);
    /// let id = ActivationId::new(hash);
    /// ```
    pub const fn new(hash: H256, entity_id: EntityId) -> Self {
        Self { hash, entity_id }
    }

    /// Returns the activation ID as a 64-byte array.
    ///
    /// This method provides direct access to the underlying hash bytes
    /// for efficient serialization, hashing, and network transmission.
    ///
    /// # Returns
    ///
    /// A 64-byte array containing the activation ID
    ///
    /// # Examples
    ///
    /// ```ignore
    /// use vm_primitives::{ActivationId, H256};
    ///
    /// let hash = H256::from([1; 32]);
    /// let entity_id = EntityId::from_bytes([2; 32]);
    /// let id = ActivationId::new(hash, entity_id);
    /// let bytes = id.to_array();
    /// assert_eq!(bytes.len(), 64);
    /// ```
    pub fn to_array(&self) -> [u8; 64] {
        let mut bytes = [0u8; ACTIVATION_ID_BYTES_LENGTH];
        bytes[..ACTIVATION_ID_ENTITY_ID_STARTS_BYTES_INDEX].copy_from_slice(self.hash.as_array());
        bytes[ACTIVATION_ID_ENTITY_ID_STARTS_BYTES_INDEX..ACTIVATION_ID_BYTES_LENGTH]
            .copy_from_slice(self.entity_id.as_array());
        bytes
    }

    pub fn entity_id(&self) -> EntityId {
        self.entity_id
    }

    pub fn hash(&self) -> H256 {
        self.hash
    }
}

impl fmt::Display for ActivationId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "0x{}", hex::encode(self.to_array()))
    }
}

impl HashDigest for ActivationId {
    fn hash_digest<D: Digest>(&self, hasher: &mut D) {
        hasher.update(self.hash.as_bytes());
        hasher.update(self.entity_id.as_bytes());
    }
}

#[cfg(feature = "test-utils")]
impl ActivationId {
    /// Creates a random activation ID for testing purposes.
    ///
    /// This function is only available when the `test-utils` feature is enabled.
    /// It generates cryptographically random values for both the hash and entity ID
    /// components.
    ///
    /// # Returns
    ///
    /// A new `ActivationId` with randomly generated hash and entity ID.
    pub fn random() -> Self {
        use rand::Rng;
        let mut rng = rand::rng();
        Self {
            hash: H256::from_bytes(rng.random()),
            entity_id: EntityId::from_bytes(rng.random()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::Sha256;

    #[test]
    fn activation_id_as_array() {
        let bytes = [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
            24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45,
            46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 63,
        ];
        let hash = H256::from_bytes(bytes[..32].try_into().unwrap());
        let entity_id = EntityId::from_bytes(bytes[32..64].try_into().unwrap());

        assert_eq!(ActivationId::new(hash, entity_id).to_array(), bytes);
    }

    #[test]
    fn activation_id_hash_digest_eq() {
        let bytes = [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
            24, 25, 26, 27, 28, 29, 30, 31,
        ];
        let bytes2 = bytes;
        let entity_id = EntityId::from_bytes([2; 32]);
        let activation_id1 = ActivationId::new(H256::from_bytes(bytes), entity_id);
        let activation_id2 = ActivationId::new(H256::from_bytes(bytes2), entity_id);
        let mut hasher1 = Sha256::new();
        let mut hasher2 = Sha256::new();
        activation_id1.hash_digest(&mut hasher1);
        activation_id2.hash_digest(&mut hasher2);
        assert_eq!(hasher1.finalize().as_slice(), hasher2.finalize().as_slice());
    }

    #[test]
    fn activation_id_hash_digest_neq() {
        let bytes = [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
            24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45,
            46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 63,
        ];
        let bytes2 = [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 15, 17, 18, 19, 20, 21, 22, 23,
            24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45,
            46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 63,
        ];
        let hash = H256::from_bytes(bytes[..32].try_into().unwrap());
        let entity_id = EntityId::from_bytes(bytes[32..64].try_into().unwrap());
        let activation_id1 = ActivationId::new(hash, entity_id);
        let hash2 = H256::from_bytes(bytes2[..32].try_into().unwrap());
        let entity_id2 = EntityId::from_bytes(bytes2[32..64].try_into().unwrap());
        let activation_id2 = ActivationId::new(hash2, entity_id2);
        let mut hasher1 = Sha256::new();
        let mut hasher2 = Sha256::new();
        activation_id1.hash_digest(&mut hasher1);
        activation_id2.hash_digest(&mut hasher2);
        assert_ne!(hasher1.finalize().as_slice(), hasher2.finalize().as_slice());
    }

    #[test]
    fn activation_ordering() {
        let activation_id1 =
            ActivationId::new(H256::from_bytes([5; 32]), EntityId::from_bytes([8; 32]));
        let activation_id2 =
            ActivationId::new(H256::from_bytes([6; 32]), EntityId::from_bytes([7; 32]));
        // Check that activations are ordered first by hash and only then by entity_id
        assert!(activation_id1 < activation_id2);
    }
}
