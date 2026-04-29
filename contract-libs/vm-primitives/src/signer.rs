use borsh::{BorshDeserialize, BorshSerialize};
use digest::Digest;
use gen_contract_metadata_macros::DescribeAbi;
use gen_digest::HashDigest;
#[cfg(feature = "std")]
use schemars::{JsonSchema, SchemaGenerator, schema::Schema};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use sha2::Sha256;

use crate::{H256, entity_id::EntityId};

const GRID_ENTITY_ID_DOMAIN_SEPARATOR: &[u8; 14] = b"Grid entity ID";

#[repr(u8)]
enum PublicKeyType {
    Eddsa = 0,
}

/// Trait representing a signer, in possession of a private key.
///
/// This trait provides an abstraction over different signer implementations,
/// allowing the system to work with various identity types while maintaining
/// a consistent interface for identity retrieval and serialization.
///
/// # Implementors
///
/// Implementors must also implement `HashDigest`, `BorshSerialize`,
/// `BorshDeserialize`, and `Into<EntityId>`.
pub trait Signer: HashDigest + BorshSerialize + BorshDeserialize + Into<EntityId>
where
    Self::Identity: BorshSerialize + BorshDeserialize,
{
    type Identity;

    /// Return a reference to the identity
    fn identity(&self) -> &Self::Identity;
}

/// Raw EdDSA public key bytes used in canonical external activation payloads.
#[derive(
    Clone, Copy, Debug, Hash, PartialEq, Eq, BorshSerialize, BorshDeserialize, DescribeAbi,
)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[repr(transparent)]
pub struct EddsaPublicKey([u8; 32]);

impl EddsaPublicKey {
    pub fn new(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    /// Returns the public key bytes as a byte slice.
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    /// Returns the public key bytes as a byte array reference.
    pub fn as_array(&self) -> &[u8; 32] {
        &self.0
    }

    /// Derives the signer entity ID from the canonical key-typed hash.
    pub fn to_entity_id(&self) -> EntityId {
        let mut hasher = Sha256::new();
        hasher.update(GRID_ENTITY_ID_DOMAIN_SEPARATOR);
        hasher.update([PublicKeyType::Eddsa as u8]);
        hasher.update(self.0);
        EntityId::from_bytes(hasher.finalize().into())
    }
}

impl Serialize for EddsaPublicKey {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        Serialize::serialize(&H256::from_bytes(self.0), serializer)
    }
}

impl<'de> Deserialize<'de> for EddsaPublicKey {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        <H256 as Deserialize>::deserialize(deserializer).map(|hash| Self::new(hash.to_array()))
    }
}

#[cfg(feature = "std")]
impl JsonSchema for EddsaPublicKey {
    fn schema_name() -> String {
        "EddsaPublicKey".to_owned()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        H256::json_schema(generator)
    }
}

impl HashDigest for EddsaPublicKey {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        state.update(self.0);
    }
}

impl From<[u8; 32]> for EddsaPublicKey {
    fn from(bytes: [u8; 32]) -> Self {
        Self::new(bytes)
    }
}

impl From<EddsaPublicKey> for EntityId {
    fn from(public_key: EddsaPublicKey) -> Self {
        public_key.to_entity_id()
    }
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

/// A signer identified by its entity ID.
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

impl From<EntityIdSigner> for EntityId {
    fn from(signer: EntityIdSigner) -> Self {
        signer.0
    }
}

impl From<EddsaPublicKey> for EntityIdSigner {
    fn from(public_key: EddsaPublicKey) -> Self {
        Self::new(public_key.to_entity_id())
    }
}

#[cfg(test)]
mod tests {
    #[cfg(not(feature = "std"))]
    extern crate alloc;

    use super::*;
    #[cfg(not(feature = "std"))]
    use alloc::format;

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

    #[test]
    fn eddsa_public_key_derives_namespaced_entity_id() {
        let public_key_bytes = [77u8; 32];
        let public_key = EddsaPublicKey::from(public_key_bytes);
        let expected_entity_id_hex =
            "0beaa1f1c03e716760c1a05b2357c5443d8af278e2f54570ab9d7622809e9e44";

        assert_eq!(
            hex::encode(public_key.to_entity_id().as_array()),
            expected_entity_id_hex
        );
        assert_eq!(
            EntityIdSigner::from(public_key),
            EntityIdSigner::from(public_key.to_entity_id())
        );
    }

    #[test]
    fn eddsa_public_key_serde_uses_hex_string() {
        let public_key = EddsaPublicKey::from([77u8; 32]);
        let expected_json = format!("\"0x{}\"", hex::encode(public_key.as_array()));

        let public_key_json =
            serde_json::to_string(&public_key).expect("public key should serialize");
        let decoded_public_key: EddsaPublicKey =
            serde_json::from_str(&public_key_json).expect("public key should deserialize");

        assert_eq!(public_key_json, expected_json);
        assert_eq!(decoded_public_key, public_key);
    }
}
