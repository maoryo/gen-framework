//! Deterministic signer generation for integration tests.
//!
//! Signers are derived from a seed and index, ensuring that:
//! - The same seed + index always produces the same `GenSigner`
//! - Different indices produce different signers for test isolation
//! - Tests can run in parallel against a shared network without interference

use client_sdk::GenSigner;
use std::num::NonZeroU64;
use std::sync::atomic::{AtomicU32, Ordering};
use zeroize::Zeroizing;

use crate::seed::TestSeed;

const MAX_SHARD_COUNT_IN_TEST_UTILS: u64 = 15;

/// Factory for generating deterministic test signers from a seed.
pub struct TestSignerFactory {
    seed: TestSeed,
    next_index: AtomicU32,
}

impl TestSignerFactory {
    /// Creates a new signer factory with the given seed.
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

    /// Generates a new unique signer.
    pub fn new_signer(&self) -> GenSigner {
        let index = self.next_index.fetch_add(1, Ordering::Relaxed);
        signer_from_seed_and_index(self.seed, index)
    }

    /// Generates a new unique signer together with its hex-encoded private key.
    pub fn new_signer_with_private_key_hex(&self) -> (GenSigner, Zeroizing<String>) {
        let index = self.next_index.fetch_add(1, Ordering::Relaxed);
        signer_and_private_key_hex_from_seed_and_index(self.seed, index)
    }

    /// Generates a new signer whose entity ID maps to the specified shard.
    ///
    /// # Arguments
    ///
    /// * `target_shard` - The shard index (0-based) for the generated signer entity
    /// * `shard_count` - The total number of shards
    ///
    /// # Panics
    ///
    /// Panics if:
    /// - `shard_count` is 0
    /// - `shard_count` is greater than 15
    /// - `target_shard` >= `shard_count`
    pub fn new_signer_in_shard(&self, target_shard: u64, shard_count: u64) -> GenSigner {
        assert!(shard_count > 0, "shard_count must be > 0");
        assert!(
            shard_count <= MAX_SHARD_COUNT_IN_TEST_UTILS,
            "shard_count must be at most {MAX_SHARD_COUNT_IN_TEST_UTILS} in test utilities to avoid unbounded signer search loops"
        );
        assert!(
            target_shard < shard_count,
            "target_shard ({target_shard}) must be < shard_count ({shard_count})"
        );

        loop {
            let index = self.next_index.fetch_add(1, Ordering::Relaxed);
            let signer = signer_from_seed_and_index(self.seed, index);
            if signer.entity_id().low_u64() % shard_count == target_shard {
                return signer;
            }
        }
    }

    /// Generates signers whose entities are distributed uniformly across a
    /// contiguous range of shards `[first_shard, last_shard)`.
    ///
    /// Each shard in the range receives either
    /// `ceil(num_entities / (last_shard - first_shard))` or
    /// `floor(num_entities / (last_shard - first_shard))` entities. The extra
    /// slots are not pinned to specific shards — whichever shards fill up
    /// first get the higher count.
    ///
    /// Uses a bucket-fill strategy: keys are generated sequentially and each
    /// signer is placed into its natural shard bucket (if it falls in the
    /// target range) until every bucket reaches its target count. This avoids
    /// the per-shard retry loop that would otherwise require
    /// O(total_shard_count) attempts per entity.
    ///
    /// # Arguments
    ///
    /// * `num_entities` - Total number of signers to generate
    /// * `first_shard` - First shard index in the range (inclusive)
    /// * `last_shard` - Last shard index in the range (exclusive)
    /// * `total_shard_count` - Total number of shards in the network, used
    ///   for entity-to-shard mapping via `shard_with_count`
    ///
    /// # Panics
    ///
    /// Panics if:
    /// - `num_entities` is 0
    /// - `first_shard >= last_shard`
    /// - `last_shard > total_shard_count`
    /// - `total_shard_count` is 0
    pub fn new_signers_distributed_across_shards(
        &self,
        num_entities: u64,
        first_shard: u64,
        last_shard: u64,
        total_shard_count: u64,
    ) -> Vec<GenSigner> {
        assert!(num_entities > 0, "num_entities must be > 0");
        assert!(
            first_shard < last_shard,
            "first_shard ({first_shard}) must be < last_shard ({last_shard})"
        );
        assert!(
            last_shard <= total_shard_count,
            "last_shard ({last_shard}) must be <= total_shard_count ({total_shard_count})"
        );

        let num_shards = last_shard - first_shard;
        let base_per_shard = num_entities / num_shards;
        let mut extra = num_entities % num_shards;
        let mut target = if extra > 0 {
            base_per_shard + 1
        } else {
            base_per_shard
        };

        let non_zero_total =
            NonZeroU64::new(total_shard_count).expect("total_shard_count already > 0");

        let mut bucket_counts = vec![0u64; num_shards as usize];
        let mut signers = Vec::with_capacity(num_entities as usize);

        while signers.len() < num_entities as usize {
            let index = self.next_index.fetch_add(1, Ordering::Relaxed);
            let signer = signer_from_seed_and_index(self.seed, index);
            let shard = signer.entity_id().shard_with_count(non_zero_total).as_u64();
            if shard < first_shard || shard >= last_shard {
                continue;
            }
            let bucket_idx = (shard - first_shard) as usize;
            let count = &mut bucket_counts[bucket_idx];
            if *count < target {
                *count += 1;
                signers.push(signer);
                if *count == target && target > base_per_shard {
                    extra -= 1;
                    if extra == 0 {
                        target = base_per_shard;
                    }
                }
            }
        }

        signers
    }
}

fn signer_from_seed_and_index(seed: TestSeed, index: u32) -> GenSigner {
    GenSigner::from_seed_and_index(&seed.to_u64().to_le_bytes(), index)
        .expect("deterministic test signer should use valid private key bytes")
}

fn signer_and_private_key_hex_from_seed_and_index(
    seed: TestSeed,
    index: u32,
) -> (GenSigner, Zeroizing<String>) {
    let signer = signer_from_seed_and_index(seed, index);
    let private_key_hex = signer.to_private_key_hex();
    (signer, private_key_hex)
}

#[cfg(test)]
mod tests {
    use super::*;
    use vm_primitives::ShardId;

    #[test]
    fn same_seed_and_index_produces_same_signer_entity() {
        let seed = TestSeed::new(12345);
        let signer1 = signer_from_seed_and_index(seed, 0);
        let signer2 = signer_from_seed_and_index(seed, 0);
        assert_eq!(signer1.entity_id(), signer2.entity_id());
    }

    #[test]
    fn different_indices_produce_different_signers() {
        let seed = TestSeed::new(12345);
        let signer1 = signer_from_seed_and_index(seed, 0);
        let signer2 = signer_from_seed_and_index(seed, 1);
        assert_ne!(signer1.entity_id(), signer2.entity_id());
    }

    #[test]
    fn different_seeds_produce_different_signers() {
        let signer1 = signer_from_seed_and_index(TestSeed::new(12345), 0);
        let signer2 = signer_from_seed_and_index(TestSeed::new(54321), 0);
        assert_ne!(signer1.entity_id(), signer2.entity_id());
    }

    #[test]
    fn factory_generates_unique_signers() {
        let factory = TestSignerFactory::new(TestSeed::new(42));
        let s1 = factory.new_signer();
        let s2 = factory.new_signer();
        let s3 = factory.new_signer();

        assert_ne!(s1.entity_id(), s2.entity_id());
        assert_ne!(s2.entity_id(), s3.entity_id());
        assert_ne!(s1.entity_id(), s3.entity_id());
    }

    #[test]
    fn new_signer_in_shard_returns_signer_for_requested_shard() {
        let factory = TestSignerFactory::new(TestSeed::new(42));
        let shard_count = 4;
        let target_shard = 2;

        let signer = factory.new_signer_in_shard(target_shard, shard_count);

        assert_eq!(signer.entity_id().low_u64() % shard_count, target_shard);
    }

    #[test]
    fn signer_with_private_key_hex_roundtrips() {
        let factory = TestSignerFactory::new(TestSeed::new(42));
        let (signer, private_key_hex) = factory.new_signer_with_private_key_hex();
        let round_trip = GenSigner::from_private_key_hex(&private_key_hex)
            .expect("private key hex should deserialize");

        assert_eq!(signer.entity_id(), round_trip.entity_id());
    }

    #[test]
    #[should_panic(expected = "shard_count must be > 0")]
    fn new_signer_in_shard_panics_when_shard_count_is_zero() {
        let factory = TestSignerFactory::new(TestSeed::new(42));

        drop(factory.new_signer_in_shard(0, 0));
    }

    #[test]
    #[should_panic(expected = "must be < shard_count")]
    fn new_signer_in_shard_panics_when_target_shard_is_invalid() {
        let factory = TestSignerFactory::new(TestSeed::new(42));

        drop(factory.new_signer_in_shard(4, 4));
    }

    #[test]
    #[should_panic(expected = "shard_count must be at most 15")]
    fn new_signer_in_shard_panics_when_shard_count_exceeds_maximum() {
        let factory = TestSignerFactory::new(TestSeed::new(42));

        drop(factory.new_signer_in_shard(0, 16));
    }

    #[test]
    fn distributed_signers_cover_all_shards_uniformly() {
        let factory = TestSignerFactory::new(TestSeed::new(99));
        let total_shard_count = 4u64;
        let num_entities = 12u64;

        let signers = factory.new_signers_distributed_across_shards(
            num_entities,
            0,
            total_shard_count,
            total_shard_count,
        );

        assert_eq!(signers.len(), num_entities as usize);

        let mut counts = vec![0u64; total_shard_count as usize];
        for signer in &signers {
            let shard = signer
                .entity_id()
                .shard_with_count(NonZeroU64::new(total_shard_count).unwrap());
            counts[shard.as_u64() as usize] += 1;
        }

        // 12 / 4 = 3 per shard exactly
        for (shard, &count) in counts.iter().enumerate() {
            assert_eq!(count, 3, "shard {shard} has {count} entities, expected 3");
        }
    }

    #[test]
    fn distributed_signers_handles_uneven_distribution() {
        let factory = TestSignerFactory::new(TestSeed::new(99));
        let total_shard_count = 3u64;
        let num_entities = 7u64;

        let signers = factory.new_signers_distributed_across_shards(
            num_entities,
            0,
            total_shard_count,
            total_shard_count,
        );

        assert_eq!(signers.len(), num_entities as usize);

        let mut counts = vec![0u64; total_shard_count as usize];
        for signer in &signers {
            let shard = signer
                .entity_id()
                .shard_with_count(NonZeroU64::new(total_shard_count).unwrap());
            counts[shard.as_u64() as usize] += 1;
        }

        // 7 / 3 = 2 base + 1 extra: one shard gets 3, two shards get 2
        let mut sorted_counts = counts.clone();
        sorted_counts.sort();
        assert_eq!(sorted_counts, vec![2, 2, 3]);
    }

    #[test]
    fn distributed_signers_single_entity() {
        let factory = TestSignerFactory::new(TestSeed::new(99));
        let signers = factory.new_signers_distributed_across_shards(1, 0, 4, 4);
        assert_eq!(signers.len(), 1);
    }

    #[test]
    fn distributed_signers_with_shard_offset() {
        let factory = TestSignerFactory::new(TestSeed::new(99));
        let first_shard = 3u64;
        let last_shard = 7u64;
        let total_shard_count = 10u64;
        let num_shards = last_shard - first_shard; // 4
        let num_entities = 12u64;

        let signers = factory.new_signers_distributed_across_shards(
            num_entities,
            first_shard,
            last_shard,
            total_shard_count,
        );

        assert_eq!(signers.len(), num_entities as usize);

        let non_zero_total = NonZeroU64::new(total_shard_count).unwrap();
        let mut counts = vec![0u64; num_shards as usize];
        for signer in &signers {
            let shard = signer.entity_id().shard_with_count(non_zero_total).as_u64();
            assert!(
                shard >= first_shard && shard < last_shard,
                "entity landed in shard {shard}, outside range [{first_shard}, {last_shard})"
            );
            counts[(shard - first_shard) as usize] += 1;
        }

        // 12 / 4 = 3 per shard exactly
        for (i, &count) in counts.iter().enumerate() {
            let shard = first_shard + i as u64;
            assert_eq!(count, 3, "shard {shard} has {count} entities, expected 3");
        }
    }

    #[test]
    fn distributed_signers_randomized_parameters() {
        use rand::{Rng, SeedableRng, rngs::StdRng};

        let mut rng = StdRng::seed_from_u64(42);

        for iteration in 0..20 {
            let num_entities = rng.random_range(10..=100u64);
            let num_shards = rng.random_range(10..=100u64);
            let first_shard = rng.random_range(0..=50u64);
            let last_shard = first_shard + num_shards;
            let total_shard_count = last_shard + rng.random_range(0..=20u64);

            let factory = TestSignerFactory::new(TestSeed::new(iteration));
            let signers = factory.new_signers_distributed_across_shards(
                num_entities,
                first_shard,
                last_shard,
                total_shard_count,
            );

            assert_eq!(signers.len(), num_entities as usize);

            let non_zero_total = NonZeroU64::new(total_shard_count).unwrap();
            let base = num_entities / num_shards;
            let extra = num_entities % num_shards;

            let mut counts = vec![0u64; num_shards as usize];
            for signer in &signers {
                let shard = signer.entity_id().shard_with_count(non_zero_total).as_u64();
                assert!(
                    shard >= first_shard && shard < last_shard,
                    "iteration {iteration}: entity in shard {shard}, outside range \
                     [{first_shard}, {last_shard})"
                );
                counts[(shard - first_shard) as usize] += 1;
            }

            let min = *counts.iter().min().unwrap();
            let max = *counts.iter().max().unwrap();
            assert!(
                min >= base,
                "iteration {iteration}: min count {min} < base {base} \
                 (entities={num_entities}, range=[{first_shard}, {last_shard}), \
                 total={total_shard_count})"
            );
            assert!(
                max <= base + 1,
                "iteration {iteration}: max count {max} > base+1 {} \
                 (entities={num_entities}, range=[{first_shard}, {last_shard}), \
                 total={total_shard_count})",
                base + 1
            );
            let shards_with_extra = counts.iter().filter(|&&c| c == base + 1).count() as u64;
            assert_eq!(
                shards_with_extra, extra,
                "iteration {iteration}: expected {extra} shards with base+1, \
                 got {shards_with_extra} (entities={num_entities}, \
                 range=[{first_shard}, {last_shard}), total={total_shard_count})"
            );
        }
    }

    #[test]
    fn bench_generate_1000_entities_across_default_shards() {
        use std::time::{Duration, Instant};

        let shard_count = ShardId::DEFAULT_SHARD_COUNT;
        let num_entities = 1000u64;

        let factory = TestSignerFactory::new(TestSeed::new(42));

        let start = Instant::now();
        let signers = factory.new_signers_distributed_across_shards(
            num_entities,
            0,
            shard_count,
            shard_count,
        );
        let elapsed = start.elapsed();

        let keys_tried = factory.next_index.load(Ordering::Relaxed);

        assert_eq!(signers.len(), num_entities as usize);
        assert!(
            // Typically completes in well under 100ms; 1s allows for slow CI.
            elapsed < Duration::from_secs(1),
            "generation took {elapsed:.2?}, expected less than 1s"
        );

        eprintln!(
            "Generated {num_entities} entities across {shard_count} shards in {elapsed:.2?} \
             ({keys_tried} keys tried)"
        );
    }
}
