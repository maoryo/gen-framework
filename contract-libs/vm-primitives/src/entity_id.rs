use crate::{H256, ShardId, errors::EntityIdParseError};
use borsh::{BorshDeserialize, BorshSerialize};
use core::{
    fmt,
    num::NonZeroU64,
    ops::{Deref, DerefMut},
    str::FromStr,
};
use digest::Digest;
use gen_contract_metadata_macros::DescribeAbi;
use gen_digest::HashDigest;
use serde::{Deserialize, Serialize};
use zerocopy_derive::{FromBytes, Immutable, IntoBytes, KnownLayout};

/// Unique 256-bit identifier for an entity in the Gen VM.
///
/// Encoded as a 0x-prefixed, 64-character hex string on the JSON-RPC wire.
#[derive(
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Default,
    Debug,
    Serialize,
    Deserialize,
    BorshSerialize,
    BorshDeserialize,
    FromBytes,
    IntoBytes,
    Immutable,
    KnownLayout,
    DescribeAbi,
)]
#[cfg_attr(feature = "std", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[repr(transparent)]
pub struct EntityId(H256);

impl EntityId {
    /// The system entity identifier (all zeros).
    ///
    /// Used as the originating entity for activations that do not come from
    /// a real entity, such as external, read-only, and migration activations.
    pub const SYSTEM: Self = Self(H256::zero());

    /// Creates a new entity identifier from the provided hash.
    pub const fn new(value: H256) -> Self {
        Self(value)
    }

    /// Creates an identifier from a byte array.
    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(H256::from_bytes(bytes))
    }

    /// Creates an identifier from a byte slice.
    ///
    /// # Panics
    ///
    /// Panics if the slice is not exactly 32 bytes.
    pub fn from_slice(slice: &[u8]) -> Self {
        Self(H256::from_slice(slice))
    }

    /// Creates an identifier from a 64-bit integer (little-endian).
    pub fn from_u64(value: u64) -> Self {
        Self(H256::from_u64(value))
    }

    /// Generates an identifier by copying the ASCII bytes of the provided string.
    ///
    /// The string is truncated or zero-padded to fit in 32 bytes.
    pub fn from_str_id(s: &str) -> Self {
        let mut bytes = [0u8; 32];
        let src = s.as_bytes();
        let len = core::cmp::min(bytes.len(), src.len());
        bytes[..len].copy_from_slice(&src[..len]);
        Self::from_bytes(bytes)
    }

    /// Returns the identifier as a byte slice.
    pub fn as_bytes(&self) -> &[u8] {
        self.0.as_bytes()
    }

    /// Returns the identifier as a byte array reference.
    pub fn as_array(&self) -> &[u8; 32] {
        self.0.as_array()
    }

    /// Converts the identifier into a byte array.
    pub fn to_array(self) -> [u8; 32] {
        self.0.to_array()
    }

    /// Returns the low 64 bits of the identifier.
    pub fn low_u64(&self) -> u64 {
        self.0.low_u64()
    }

    /// Returns the shard ID for this entity.
    pub fn shard(&self) -> ShardId {
        self.shard_with_count(
            NonZeroU64::new(ShardId::shard_count()).expect("global shard count must be non-zero"),
        )
    }

    /// Returns the shard ID for this entity using an explicit shard count.
    ///
    /// This is useful in code paths that must avoid relying on the process-global
    /// shard count used by [`EntityId::shard`].
    pub fn shard_with_count(&self, shard_count: NonZeroU64) -> ShardId {
        let shard_value = self.low_u64() % shard_count.get();
        // INVARIANT: shard_count is non-zero and shard_value is a remainder, so it is always
        // strictly less than shard_count and can never be u64::MAX.
        match ShardId::try_new(shard_value) {
            Some(id) => id,
            None => unreachable!("shard calculation cannot produce u64::MAX"),
        }
    }
}

impl fmt::Display for EntityId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.0, f)
    }
}

impl Deref for EntityId {
    type Target = H256;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for EntityId {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<H256> for EntityId {
    fn from(value: H256) -> Self {
        Self::new(value)
    }
}

impl From<EntityId> for H256 {
    fn from(value: EntityId) -> Self {
        value.0
    }
}

impl From<[u8; 32]> for EntityId {
    fn from(value: [u8; 32]) -> Self {
        Self::from_bytes(value)
    }
}

impl From<EntityId> for [u8; 32] {
    fn from(value: EntityId) -> Self {
        value.to_array()
    }
}

impl AsRef<[u8]> for EntityId {
    fn as_ref(&self) -> &[u8] {
        self.as_bytes()
    }
}

impl HashDigest for EntityId {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        state.update(self.as_bytes());
    }
}

impl FromStr for EntityId {
    type Err = EntityIdParseError;

    /// Parses an entity ID from a hex string.
    ///
    /// The string must start with `0x`.
    /// The string must be exactly 64 hex characters (32 bytes) after the prefix.
    ///
    /// # Examples
    ///
    /// ```
    /// use vm_primitives::EntityId;
    /// use core::str::FromStr;
    ///
    /// let id = EntityId::from_str("0x1234567890abcdef1234567890abcdef1234567890abcdef1234567890abcdef").unwrap();
    /// ```
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        const HEX_PREFIX: &str = "0x";

        if !s.starts_with(HEX_PREFIX) {
            return Err(EntityIdParseError::InvalidHex);
        }

        let h256 = H256::from_str(s).map_err(|_| EntityIdParseError::InvalidHex)?;
        Ok(Self::from(h256))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_str_id_pads() {
        let id = EntityId::from_str_id("abc");
        assert_eq!(&id.as_array()[..3], b"abc");
        assert!(id.as_array()[3..].iter().all(|b| *b == 0));
    }

    #[test]
    fn deref_to_h256() {
        let id = EntityId::from_u64(7);
        assert_eq!(id.low_u64(), 7);
        assert_eq!(id.deref().low_u64(), 7);
    }

    #[test]
    fn entity_id_as_array() {
        let bytes = [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
            24, 25, 26, 27, 28, 29, 30, 31,
        ];
        let hash = H256::from_bytes(bytes);
        assert_eq!(EntityId::new(hash).as_array(), &bytes);
    }

    #[test]
    fn entity_id_hash_digest_eq() {
        use digest::Digest;
        use sha2::Sha256;

        let bytes = [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
            24, 25, 26, 27, 28, 29, 30, 31,
        ];
        let bytes2 = bytes; // Same values
        let entity_id1 = EntityId::new(H256::from_bytes(bytes));
        let entity_id2 = EntityId::new(H256::from_bytes(bytes2));
        let mut hasher1 = Sha256::new();
        let mut hasher2 = Sha256::new();
        entity_id1.hash_digest(&mut hasher1);
        entity_id2.hash_digest(&mut hasher2);
        assert_eq!(hasher1.finalize().as_slice(), hasher2.finalize().as_slice());
    }

    #[test]
    fn entity_id_hash_digest_neq() {
        use digest::Digest;
        use sha2::Sha256;

        let bytes = [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
            24, 25, 26, 27, 28, 29, 30, 31,
        ];
        // 16 was replaced by 15
        let bytes2 = [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 15, 17, 18, 19, 20, 21, 22, 23,
            24, 25, 26, 27, 28, 29, 30, 31,
        ];
        let entity_id1 = EntityId::new(H256::from_bytes(bytes));
        let entity_id2 = EntityId::new(H256::from_bytes(bytes2));
        let mut hasher1 = Sha256::new();
        let mut hasher2 = Sha256::new();
        entity_id1.hash_digest(&mut hasher1);
        entity_id2.hash_digest(&mut hasher2);
        assert_ne!(hasher1.finalize().as_slice(), hasher2.finalize().as_slice());
    }

    #[test]
    fn shard_with_count_uses_explicit_count() {
        let entity_id = EntityId::from_u64(17);

        assert_eq!(
            entity_id
                .shard_with_count(NonZeroU64::new(5).expect("non-zero"))
                .as_u64(),
            2
        );
        assert_eq!(
            entity_id
                .shard_with_count(NonZeroU64::new(7).expect("non-zero"))
                .as_u64(),
            3
        );
    }
}
