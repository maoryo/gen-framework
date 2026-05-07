use std::fmt::{self, Debug, Formatter};

use rand::{TryRngCore, rngs::OsRng};
use thiserror::Error;
use zeroize::{Zeroize, Zeroizing};

/// Length in bytes of seed material used as SLIP-0010 derivation input.
pub const SEED_LENGTH_IN_BYTES: usize = 32;

/// Raw 32-byte seed material before it is wrapped as a wallet seed value.
#[derive(Clone, PartialEq, Eq, Zeroize)]
struct RawSeedBytes([u8; SEED_LENGTH_IN_BYTES]);

impl RawSeedBytes {
    fn new(bytes: [u8; SEED_LENGTH_IN_BYTES]) -> Self {
        Self(bytes)
    }

    fn as_array(&self) -> &[u8; SEED_LENGTH_IN_BYTES] {
        &self.0
    }

    fn as_mut_slice(&mut self) -> &mut [u8] {
        self.0.as_mut_slice()
    }
}

#[derive(Debug, Error)]
pub enum SeedError {
    #[error("failed to read OS randomness for seed: {0}")]
    OsRandom(#[source] rand::rand_core::OsError),
    #[error("invalid seed hex: {0}")]
    HexDecode(#[source] hex::FromHexError),
    #[error("seed must be 32 bytes encoded as 64 hex characters; got {actual_bytes} bytes")]
    InvalidLength { actual_bytes: usize },
}

/// Seed material, used as raw SLIP-0010 seed input for Ed25519 derivation.
#[derive(Clone, PartialEq, Eq)]
pub struct Seed(Zeroizing<RawSeedBytes>);

impl Seed {
    pub fn new(bytes: [u8; SEED_LENGTH_IN_BYTES]) -> Self {
        Self::from_raw_bytes(RawSeedBytes::new(bytes))
    }

    fn from_raw_bytes(bytes: RawSeedBytes) -> Self {
        Self(Zeroizing::new(bytes))
    }

    pub fn as_bytes(&self) -> &[u8; SEED_LENGTH_IN_BYTES] {
        self.0.as_array()
    }

    pub fn to_hex(&self) -> Zeroizing<String> {
        Zeroizing::new(hex::encode(self.as_bytes()))
    }

    pub fn generate() -> Result<Self, SeedError> {
        let mut seed_bytes = RawSeedBytes::new([0u8; SEED_LENGTH_IN_BYTES]);
        let mut rng = OsRng;
        rng.try_fill_bytes(seed_bytes.as_mut_slice())
            .map_err(SeedError::OsRandom)?;
        Ok(Self::from_raw_bytes(seed_bytes))
    }

    pub fn from_hex(seed_hex: &str) -> Result<Self, SeedError> {
        let normalized = seed_hex
            .trim()
            .strip_prefix("0x")
            .or_else(|| seed_hex.trim().strip_prefix("0X"))
            .unwrap_or(seed_hex.trim());
        let decoded = Zeroizing::new(hex::decode(normalized).map_err(SeedError::HexDecode)?);
        if decoded.len() != SEED_LENGTH_IN_BYTES {
            return Err(SeedError::InvalidLength {
                actual_bytes: decoded.len(),
            });
        }

        let mut seed_bytes = RawSeedBytes::new([0u8; SEED_LENGTH_IN_BYTES]);
        seed_bytes
            .as_mut_slice()
            .copy_from_slice(decoded.as_slice());
        Ok(Self::from_raw_bytes(seed_bytes))
    }
}

impl Debug for Seed {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str("Seed(<redacted>)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use googletest::prelude::*;

    #[test]
    fn seed_generate_returns_32_bytes() {
        let seed = Seed::generate().expect("seed generation");

        assert_eq!(seed.as_bytes().len(), SEED_LENGTH_IN_BYTES);
    }

    #[test]
    fn seed_from_hex_accepts_prefixed_and_unprefixed_hex() {
        let unprefixed =
            Seed::from_hex(&"11".repeat(SEED_LENGTH_IN_BYTES)).expect("unprefixed seed");
        let prefixed = Seed::from_hex(format!("0x{}", "11".repeat(SEED_LENGTH_IN_BYTES)).as_str())
            .expect("prefixed seed");

        assert_eq!(unprefixed, prefixed);
    }

    #[test]
    fn seed_from_hex_rejects_wrong_length() {
        assert_that!(
            Seed::from_hex("abcd"),
            err(displays_as(contains_substring("got 2 bytes")))
        );
    }

    #[test]
    fn seed_to_hex_returns_zeroizing_hex_string() {
        let seed = Seed::new([0x11; SEED_LENGTH_IN_BYTES]);

        let seed_hex = seed.to_hex();

        assert_eq!(
            seed_hex.as_str(),
            "11".repeat(SEED_LENGTH_IN_BYTES).as_str()
        );
    }
}
