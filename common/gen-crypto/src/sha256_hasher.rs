use sha2::{Digest, Sha256};
use std::hash::Hasher;
use vm_primitives::H256;

// ---------------------------------------------------------------------------------------------
// SHA-256 adapter that fulfils `std::hash::Hasher`
// ---------------------------------------------------------------------------------------------
//
/// A thin wrapper around `sha2::Sha256` that implements `std::hash::Hasher` so it can be used
/// with values that provide a `Hash` implementation.
///
/// The `finish()` contract of `Hasher` only requires returning a 64-bit value; we derive it from
/// the first 8 bytes of the current digest.  For our real purpose—building a 256-bit
/// `ActivationID`—we expose an additional `finalize256()` that returns the full digest bytes.
#[derive(Default)]
pub struct Sha256Hasher {
    digest: Sha256,
}

impl Hasher for Sha256Hasher {
    fn finish(&self) -> u64 {
        const U64_BYTES: usize = size_of::<u64>();
        // Clone to avoid consuming; take first 8 bytes of final digest for the 64-bit result.
        let cloned = self.digest.clone();
        let full = cloned.finalize();
        let mut arr = [0u8; U64_BYTES];
        arr.copy_from_slice(&full[..U64_BYTES]);
        u64::from_le_bytes(arr)
    }

    fn write(&mut self, bytes: &[u8]) {
        self.digest.update(bytes);
    }
}

impl Sha256Hasher {
    /// Consume the hasher and return the full 32-byte SHA-256 digest.
    pub fn finalize(self) -> H256 {
        let full = self.digest.finalize();
        H256::from_slice(&full)
    }
}

/// Computes the SHA-256 hash of the given data and returns it as an `H256`.
///
/// This is a convenience function for one-shot hashing. It accepts any type that
/// implements `AsRef<[u8]>`, including `&[u8]`, `&str`, `String`, `Vec<u8>`, and
/// fixed-size byte arrays.
///
/// For incremental hashing (feeding data in multiple chunks), use [`Sha256Hasher`]
/// instead.
///
/// # Arguments
/// * `data` – The input data to hash.
///
/// # Returns
/// An `H256` containing the full 32-byte SHA-256 digest of the input.
pub fn hash_to_h256<T: AsRef<[u8]>>(data: T) -> H256 {
    let mut hasher = Sha256::new();
    hasher.update(data);
    H256::from_slice(&hasher.finalize())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Known SHA-256 digest of b"hello world" (hex).
    const HELLO_WORLD_SHA256_HEX: &str =
        "b94d27b9934d3e08a52e52d7da7dabfac484efe37a5380ee9088f7ace2efcde9";

    #[test]
    fn finish_returns_first_8_bytes_as_le_u64() {
        let mut hasher = Sha256Hasher::default();
        hasher.write(b"hello world");

        let result = hasher.finish();

        // The first 8 bytes of the SHA-256 of "hello world" are b9 4d 27 b9 93 4d 3e 08
        let expected = u64::from_le_bytes([0xb9, 0x4d, 0x27, 0xb9, 0x93, 0x4d, 0x3e, 0x08]);
        assert_eq!(result, expected);
    }

    #[test]
    fn finish_is_idempotent() {
        let mut hasher = Sha256Hasher::default();
        hasher.write(b"hello world");

        let first = hasher.finish();
        let second = hasher.finish();

        assert_eq!(first, second);
    }

    #[test]
    fn write_incremental_matches_single_write() {
        let mut single = Sha256Hasher::default();
        single.write(b"hello world");

        let mut incremental = Sha256Hasher::default();
        incremental.write(b"hello ");
        incremental.write(b"world");

        assert_eq!(single.finish(), incremental.finish());
    }

    #[test]
    fn finalize_returns_full_sha256_digest() {
        let mut hasher = Sha256Hasher::default();
        hasher.write(b"hello world");

        let result = hasher.finalize();

        let expected = H256::from_slice(&hex::decode(HELLO_WORLD_SHA256_HEX).unwrap());
        assert_eq!(result, expected);
    }

    #[test]
    fn finalize_empty_input() {
        let hasher = Sha256Hasher::default();

        let result = hasher.finalize();

        // SHA-256 of empty input
        let expected = H256::from_slice(
            &hex::decode("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855")
                .unwrap(),
        );
        assert_eq!(result, expected);
    }

    #[test]
    fn hash_to_h256_matches_known_digest() {
        let result = hash_to_h256(b"hello world");

        let expected = H256::from_slice(&hex::decode(HELLO_WORLD_SHA256_HEX).unwrap());
        assert_eq!(result, expected);
    }

    #[test]
    fn hash_to_h256_accepts_string_slice() {
        let from_str = hash_to_h256("hello world");
        let from_bytes = hash_to_h256(b"hello world");

        assert_eq!(from_str, from_bytes);
    }

    #[test]
    fn hash_to_h256_different_inputs_produce_different_hashes() {
        let hash_a = hash_to_h256("input a");
        let hash_b = hash_to_h256("input b");

        assert_ne!(hash_a, hash_b);
    }

    #[test]
    fn hash_to_h256_matches_sha256_hasher_finalize() {
        let mut hasher = Sha256Hasher::default();
        hasher.write(b"test data");
        let from_hasher = hasher.finalize();

        let from_function = hash_to_h256(b"test data");

        assert_eq!(from_hasher, from_function);
    }
}
