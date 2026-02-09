//! Deterministic seed for reproducible test entity generation.

use gen_digest::HashDigest;
use sha2::Digest;
use std::env;
use std::fmt::{Display, Formatter};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// Environment variable name for providing a deterministic seed.
pub const TEST_SEED_ENV_VAR: &str = "TEST_SEED";

/// A seed value used for deterministic entity ID generation in tests.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TestSeed(u64);

impl TestSeed {
    /// Creates a new test seed from the given value.
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    /// Returns the underlying seed value.
    pub const fn to_u64(&self) -> u64 {
        self.0
    }

    /// Loads a test seed from the environment or generates a new one.
    pub fn from_env_or_generate() -> Self {
        match env::var(TEST_SEED_ENV_VAR) {
            Ok(value) => {
                let parsed = value.parse::<u64>().unwrap_or_else(|err| {
                    panic!("{TEST_SEED_ENV_VAR}={value:?} is not a valid u64: {err}")
                });
                eprintln!("Using provided test seed: {TEST_SEED_ENV_VAR}={parsed}");
                Self(parsed)
            }
            Err(_) => {
                let generated = Self::generate_seed();
                eprintln!(
                    "Generated test seed: {TEST_SEED_ENV_VAR}={generated} (set this env var to reproduce)"
                );
                generated
            }
        }
    }

    /// Generates a unique seed from timestamp and counter.
    fn generate_seed() -> Self {
        static SEED_COUNTER: AtomicU64 = AtomicU64::new(0);

        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0);

        let counter = SEED_COUNTER.fetch_add(1, Ordering::Relaxed);
        let seed_value = timestamp.checked_add(counter).unwrap_or(timestamp);

        Self(seed_value)
    }
}

impl Display for TestSeed {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl HashDigest for TestSeed {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        state.update(self.0.to_le_bytes());
    }
}

#[cfg(test)]
mod tests {
    use std::{thread::sleep, time::Duration};

    use super::*;

    #[test]
    fn seed_value_roundtrip() {
        let seed = TestSeed::new(12345);
        assert_eq!(seed.to_u64(), 12345);
    }

    #[test]
    fn generate_seed_produces_unique_values() {
        let seed1 = TestSeed::generate_seed();

        // seed generation is not atomic, so we need to sleep to ensure we get a different seed
        #[expect(clippy::disallowed_methods, reason = "to generate a different seed")]
        sleep(Duration::from_millis(1));

        let seed2 = TestSeed::generate_seed();
        assert_ne!(seed1, seed2, "Generated seeds should be unique");
    }
}
