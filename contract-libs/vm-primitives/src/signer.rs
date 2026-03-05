use borsh::{BorshDeserialize, BorshSerialize};
use digest::Digest;
use gen_contract_metadata_macros::DescribeAbi;
use gen_digest::HashDigest;

use crate::entity_id::EntityId;

/// Trait representing a signer, in possession of a private key.
///
/// This trait provides an abstraction over different signer implementations,
/// allowing the system to work with various identity types while maintaining
/// a consistent interface for identity retrieval and serialization.
///
/// # Implementors
///
/// Implementors must also implement `HashDigest`, `BorshSerialize`, and `BorshDeserialize`.
pub trait Signer: HashDigest + BorshSerialize + BorshDeserialize
where
    Self::Identity: BorshSerialize + BorshDeserialize,
{
    type Identity;

    /// Return a reference to the identity
    fn identity(&self) -> &Self::Identity;
}

#[derive(
    Clone,
    Copy,
    Debug,
    Hash,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    DescribeAbi,
    serde::Serialize,
    serde::Deserialize,
)]
#[cfg_attr(feature = "std", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct EddsaSignature {
    bytes_lo: [u8; 32],
    bytes_hi: [u8; 32],
}

impl EddsaSignature {
    const TOTAL_BYTES_LEN: usize = 64;
    const HALF_BYTES_LEN: usize = 32;

    pub fn new(bytes: [u8; 64]) -> Self {
        let mut bytes_lo = [0u8; Self::HALF_BYTES_LEN];
        bytes_lo.copy_from_slice(&bytes[..Self::HALF_BYTES_LEN]);
        let mut bytes_hi = [0u8; Self::HALF_BYTES_LEN];
        bytes_hi.copy_from_slice(&bytes[Self::HALF_BYTES_LEN..Self::TOTAL_BYTES_LEN]);
        Self { bytes_lo, bytes_hi }
    }

    pub fn to_bytes(&self) -> [u8; 64] {
        let mut bytes = [0u8; Self::TOTAL_BYTES_LEN];
        bytes[..Self::HALF_BYTES_LEN].copy_from_slice(&self.bytes_lo);
        bytes[Self::HALF_BYTES_LEN..Self::TOTAL_BYTES_LEN].copy_from_slice(&self.bytes_hi);
        bytes
    }
}

/// A Signer implementation that wraps an EntityId
#[derive(
    Clone,
    Copy,
    Debug,
    Hash,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    DescribeAbi,
    serde::Serialize,
    serde::Deserialize,
)]
#[cfg_attr(feature = "std", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct EntityIdSigner(EntityId);

impl EntityIdSigner {
    pub fn new(entity_id: EntityId) -> Self {
        Self(entity_id)
    }

    /// Returns the identifier as a byte slice.
    pub fn as_bytes(&self) -> &[u8] {
        self.0.as_bytes()
    }

    /// Returns the identifier as a byte array reference.
    pub fn as_array(&self) -> &[u8; 32] {
        self.0.as_array()
    }
}

impl Signer for EntityIdSigner {
    type Identity = EntityId;

    fn identity(&self) -> &Self::Identity {
        &self.0
    }
}

impl HashDigest for EntityIdSigner {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        self.0.hash_digest(state);
    }
}

impl From<EntityId> for EntityIdSigner {
    fn from(entity_id: EntityId) -> Self {
        Self::new(entity_id)
    }
}

#[cfg(test)]
mod tests {

    use super::*;
    use crate::H256;
    use sha2::Sha256;

    #[test]
    fn entity_id_signer_identity() {
        let entity_id = EntityId::from_u64(42);
        let signer = EntityIdSigner::from(entity_id);
        assert_eq!(signer.identity(), &entity_id);
    }

    #[test]
    fn entity_id_signer_as_array() {
        let bytes = [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
            24, 25, 26, 27, 28, 29, 30, 31,
        ];
        let hash = H256::from_bytes(bytes);
        let signer = EntityIdSigner::from(EntityId::new(hash));
        assert_eq!(signer.as_array(), &bytes);
    }

    #[test]
    fn entity_id_signer_hash_digest() {
        let entity_id = EntityId::from_u64(123);
        let signer = EntityIdSigner::from(entity_id);
        let mut hasher = Sha256::new();
        signer.hash_digest(&mut hasher);
        let mut hasher2 = Sha256::new();
        entity_id.hash_digest(&mut hasher2);
        assert_eq!(hasher.finalize().as_slice(), hasher2.finalize().as_slice());
    }
}
