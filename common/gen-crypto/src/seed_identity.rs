//! Deterministic identity derivation from an arbitrary seed.
//!
//! [`SeedIdentity`] derives an Ed25519 keypair (and corresponding
//! signer-owned [`EntityId`]) from a caller-supplied seed via SHA-256. It is the
//! single source of truth for any "well-known" identity whose key
//! material must be reproducible on both the server and client side
//! (e.g. the genesis faucet entity, a CLI wallet, etc.).

use sha2::{Digest, Sha256};
use vm_primitives::EddsaPublicKey as VmEddsaPublicKey;
use vm_primitives::EntityId;

use crate::eddsa::{EddsaError, EddsaPrivateKey, EddsaPublicKey};

/// An identity derived deterministically from a byte seed.
///
/// The private key bytes are `SHA-256(seed)`.  All other values
/// (public key, entity id, keypair) are derived from that private key.
pub struct SeedIdentity {
    private_key: EddsaPrivateKey,
    public_key: EddsaPublicKey,
    entity_id: EntityId,
}

impl SeedIdentity {
    /// Creates a new identity from `seed`.
    ///
    /// # Arguments
    ///
    /// * `seed` - Arbitrary bytes hashed with SHA-256 to produce the
    ///   32-byte Ed25519 private key.
    ///
    /// # Returns
    ///
    /// `Ok(SeedIdentity)` on success, or `Err(EddsaError)` if the
    /// SHA-256 output is somehow rejected by the Ed25519 constructor
    /// (should not happen in practice since any 32-byte value is a
    /// valid Ed25519 private key).
    ///
    /// # Errors
    ///
    /// Returns `EddsaError::InvalidKeyBytes` if the derived bytes
    /// cannot be parsed as an Ed25519 private key.
    pub fn new(seed: &[u8]) -> Result<Self, EddsaError> {
        let hash: [u8; 32] = Sha256::digest(seed).into();
        let private_key = EddsaPrivateKey::from_bytes(&hash)?;
        let public_key = EddsaPublicKey::from_private_key(&private_key);
        let entity_id = EntityId::from(VmEddsaPublicKey::new(public_key.to_bytes()));
        Ok(Self {
            private_key,
            public_key,
            entity_id,
        })
    }

    /// The Ed25519 private key (SHA-256 of the seed).
    pub fn private_key(&self) -> &EddsaPrivateKey {
        &self.private_key
    }

    /// The Ed25519 public key derived from the private key.
    pub fn public_key(&self) -> &EddsaPublicKey {
        &self.public_key
    }

    /// The signer-owned entity ID derived from the public key.
    pub fn entity_id(&self) -> EntityId {
        self.entity_id
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_SEED: &[u8] = b"test-seed";

    #[test]
    fn deterministic_derivation() {
        let a = SeedIdentity::new(TEST_SEED).expect("valid seed");
        let b = SeedIdentity::new(TEST_SEED).expect("valid seed");
        assert_eq!(a.private_key().to_bytes(), b.private_key().to_bytes());
        assert_eq!(a.public_key().to_bytes(), b.public_key().to_bytes());
        assert_eq!(a.entity_id(), b.entity_id());
    }

    #[test]
    fn different_seeds_yield_different_identities() {
        let a = SeedIdentity::new(b"seed-a").expect("valid seed");
        let b = SeedIdentity::new(b"seed-b").expect("valid seed");
        assert_ne!(a.entity_id(), b.entity_id());
    }

    #[test]
    fn private_key_is_sha256_of_seed() {
        let expected: [u8; 32] = Sha256::digest(TEST_SEED).into();
        let identity = SeedIdentity::new(TEST_SEED).expect("valid seed");
        assert_eq!(identity.private_key().to_bytes(), expected);
    }
}
