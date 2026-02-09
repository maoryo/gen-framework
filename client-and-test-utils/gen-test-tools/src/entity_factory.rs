//! Deterministic entity ID generation for integration tests.
//!
//! Entity IDs are derived from a seed and index, ensuring that:
//! - The same seed + index always produces the same EntityId
//! - Different indices produce different EntityIds (for test isolation)
//! - Tests can run in parallel against a shared network without interference

use client_sdk::types::EntityId;
use gen_digest::HashDigest;
use sha2::{Digest, Sha256};
use std::sync::atomic::{AtomicU32, Ordering};

use crate::seed::TestSeed;

/// Factory for generating deterministic entity IDs from a seed.
pub struct EntityFactory {
    seed: TestSeed,
    next_index: AtomicU32,
}

impl EntityFactory {
    /// Creates a new entity factory with the given seed.
    pub fn new(seed: TestSeed) -> Self {
        Self {
            seed,
            next_index: AtomicU32::new(0),
        }
    }

    /// Returns the seed used by this factory.
    pub fn seed(&self) -> TestSeed {
        self.seed
    }

    /// Generates a new unique entity ID.
    pub fn new_entity(&self) -> EntityId {
        let index = self.next_index.fetch_add(1, Ordering::Relaxed);
        entity_id_from_seed_and_index(self.seed, index)
    }

    /// Generates a new entity ID that maps to the specified shard.
    ///
    /// # Arguments
    ///
    /// * `target_shard` - The shard index (0-based) for the generated entity ID
    /// * `shard_count` - The total number of shards
    ///
    /// # Panics
    ///
    /// Panics if:
    /// - `shard_count` is 0
    /// - `target_shard` >= `shard_count`
    /// - The shard calculation overflows
    pub fn new_entity_in_shard(&self, target_shard: u64, shard_count: u64) -> EntityId {
        assert!(shard_count > 0, "shard_count must be > 0");
        assert!(
            target_shard < shard_count,
            "target_shard ({target_shard}) must be < shard_count ({shard_count})"
        );

        let index = self.next_index.fetch_add(1, Ordering::Relaxed);
        entity_id_from_seed_index_and_shard(self.seed, index, target_shard, shard_count)
    }
}

/// Generates a deterministic entity ID from a seed and index using SHA-256.
fn entity_id_from_seed_and_index(seed: TestSeed, index: u32) -> EntityId {
    EntityId::from_bytes(generate_entity_bytes(seed, index))
}

/// Generates a deterministic entity ID in a specific shard.
fn entity_id_from_seed_index_and_shard(
    seed: TestSeed,
    index: u32,
    target_shard: u64,
    shard_count: u64,
) -> EntityId {
    let mut bytes = generate_entity_bytes(seed, index);

    // EntityId::low_u64() reads bytes 0..8 as little-endian
    let current_low = u64::from_le_bytes(bytes[0..8].try_into().expect("slice is 8 bytes"));

    // Adjust low_u64 so that: new_low % shard_count == target_shard
    // Formula: new_low = (current_low / shard_count) * shard_count + target_shard
    let new_low = current_low
        .checked_div(shard_count)
        .and_then(|quotient| quotient.checked_mul(shard_count))
        .and_then(|base| base.checked_add(target_shard))
        .expect("shard calculation should not overflow");

    bytes[0..8].copy_from_slice(&new_low.to_le_bytes());

    EntityId::from_bytes(bytes)
}

/// Generates 32 bytes from a seed and index using SHA-256.
fn generate_entity_bytes(seed: TestSeed, index: u32) -> [u8; 32] {
    let mut hasher = Sha256::new();
    seed.hash_digest(&mut hasher);
    hasher.update(index.to_le_bytes());
    hasher.finalize().into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_seed_and_index_produces_same_entity() {
        let seed = TestSeed::new(12345);
        let entity1 = entity_id_from_seed_and_index(seed, 0);
        let entity2 = entity_id_from_seed_and_index(seed, 0);
        assert_eq!(entity1, entity2);
    }

    #[test]
    fn different_indices_produce_different_entities() {
        let seed = TestSeed::new(12345);
        let entity1 = entity_id_from_seed_and_index(seed, 0);
        let entity2 = entity_id_from_seed_and_index(seed, 1);
        assert_ne!(entity1, entity2);
    }

    #[test]
    fn different_seeds_produce_different_entities() {
        let entity1 = entity_id_from_seed_and_index(TestSeed::new(12345), 0);
        let entity2 = entity_id_from_seed_and_index(TestSeed::new(54321), 0);
        assert_ne!(entity1, entity2);
    }

    #[test]
    fn factory_generates_unique_entities() {
        let factory = EntityFactory::new(TestSeed::new(42));
        let e1 = factory.new_entity();
        let e2 = factory.new_entity();
        let e3 = factory.new_entity();

        assert_ne!(e1, e2);
        assert_ne!(e2, e3);
        assert_ne!(e1, e3);
    }
}
