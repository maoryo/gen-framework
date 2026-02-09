use sha2::{Digest, Sha256};

/// Storage key type: 32-byte array for component storage keys.
pub type StorageKeyType = [u8; 32];

/// Converts a string key into a 32-byte storage key for component storage.
///
/// **Behavior:**
/// - All keys are deterministically mapped via SHA-256 hash to produce a 32-byte key
///
/// **Rationale:**
/// Hashing ensures deterministic, collision-resistant mapping for arbitrary-length keys
/// and provides consistent behavior regardless of key length.
pub fn string_to_storage_key(key: &str) -> StorageKeyType {
    let key_bytes = key.as_bytes();
    let hash = Sha256::digest(key_bytes);
    let mut key_arr = [0u8; 32];
    key_arr.copy_from_slice(&hash);
    key_arr
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_short_key() {
        let key = "short";
        let result = string_to_storage_key(key);
        let expected_hash = Sha256::digest(key.as_bytes());
        let mut expected = [0u8; 32];
        expected.copy_from_slice(&expected_hash);
        assert_eq!(result, expected);
    }

    #[test]
    fn test_exact_32_bytes() {
        let key = "12345678901234567890123456789012";
        assert_eq!(key.len(), 32);
        let result = string_to_storage_key(key);
        let expected_hash = Sha256::digest(key.as_bytes());
        let mut expected = [0u8; 32];
        expected.copy_from_slice(&expected_hash);
        assert_eq!(result, expected);
    }

    #[test]
    fn test_long_key() {
        let key = "this_is_a_very_long_key_that_exceeds_32_bytes_and_should_be_hashed";
        assert!(key.len() > 32);
        let result = string_to_storage_key(key);

        let expected_hash = Sha256::digest(key.as_bytes());
        let mut expected = [0u8; 32];
        expected.copy_from_slice(&expected_hash);
        assert_eq!(result, expected);
    }

    #[test]
    fn test_different_keys_produce_different_hashes() {
        let key1 = "key1";
        let key2 = "key2";

        let result1 = string_to_storage_key(key1);
        let result2 = string_to_storage_key(key2);

        assert_ne!(result1, result2);
    }

    #[test]
    fn test_different_long_keys_produce_different_hashes() {
        let key1 = "this_is_a_very_long_key_that_exceeds_32_bytes_version_1";
        let key2 = "this_is_a_very_long_key_that_exceeds_32_bytes_version_2";

        let result1 = string_to_storage_key(key1);
        let result2 = string_to_storage_key(key2);

        assert_ne!(result1, result2);
    }

    #[test]
    fn test_deterministic_hashing() {
        let key = "deterministic_test_key_longer_than_32_bytes_for_consistency";
        let result1 = string_to_storage_key(key);
        let result2 = string_to_storage_key(key);
        assert_eq!(result1, result2);
    }
}
