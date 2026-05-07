//! Configuration for decoding limits to prevent DoS attacks.

use std::num::NonZeroU32;

/// Default maximum vector length (10MB worth of u8 elements).
///
/// This is a conservative limit to prevent unbounded memory allocation.
/// For vectors of larger types, the effective limit will be proportionally smaller.
pub(crate) const DEFAULT_MAX_VECTOR_LENGTH: NonZeroU32 =
    const { NonZeroU32::new(10 * 1024 * 1024).unwrap() };

/// Default maximum recursion depth for nested structures.
///
/// This prevents stack overflow from deeply nested structs, enums, or containers.
pub(crate) const DEFAULT_MAX_RECURSION_DEPTH: NonZeroU32 = const { NonZeroU32::new(64).unwrap() };

/// Default maximum string length (10MB).
///
/// This prevents unbounded string allocation.
pub(crate) const DEFAULT_MAX_STRING_LENGTH: NonZeroU32 =
    const { NonZeroU32::new(10 * 1024 * 1024).unwrap() };

/// Configuration for encoding limits.
#[derive(Debug, Clone)]
pub struct EncodeConfig {
    /// Maximum allowed recursion depth during type resolution and JSON parsing.
    max_recursion_depth: NonZeroU32,
}

impl Default for EncodeConfig {
    fn default() -> Self {
        Self {
            max_recursion_depth: DEFAULT_MAX_RECURSION_DEPTH,
        }
    }
}

impl EncodeConfig {
    /// Creates a new configuration with default limits.
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a configuration with a custom recursion depth limit.
    pub fn with_limits(max_recursion_depth: NonZeroU32) -> Self {
        Self {
            max_recursion_depth,
        }
    }

    /// Returns the maximum allowed recursion depth.
    pub fn max_recursion_depth(&self) -> u32 {
        self.max_recursion_depth.get()
    }
}

/// Configuration for decoding limits.
#[derive(Debug, Clone)]
pub struct DecodeConfig {
    /// Maximum allowed vector length
    max_vector_length: NonZeroU32,
    /// Maximum allowed recursion depth
    max_recursion_depth: NonZeroU32,
    /// Maximum allowed string length
    max_string_length: NonZeroU32,
}

impl Default for DecodeConfig {
    fn default() -> Self {
        Self {
            max_vector_length: DEFAULT_MAX_VECTOR_LENGTH,
            max_recursion_depth: DEFAULT_MAX_RECURSION_DEPTH,
            max_string_length: DEFAULT_MAX_STRING_LENGTH,
        }
    }
}

impl DecodeConfig {
    /// Creates a new configuration with default limits.
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a configuration with custom limits.
    pub fn with_limits(
        max_vector_length: NonZeroU32,
        max_recursion_depth: NonZeroU32,
        max_string_length: NonZeroU32,
    ) -> Self {
        Self {
            max_vector_length,
            max_recursion_depth,
            max_string_length,
        }
    }

    /// Returns the maximum allowed vector length.
    pub fn max_vector_length(&self) -> u32 {
        self.max_vector_length.get()
    }

    /// Returns the maximum allowed recursion depth.
    pub fn max_recursion_depth(&self) -> u32 {
        self.max_recursion_depth.get()
    }

    /// Returns the maximum allowed string length.
    pub fn max_string_length(&self) -> u32 {
        self.max_string_length.get()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_config_default_has_non_zero_values() {
        let config = EncodeConfig::default();
        assert!(config.max_recursion_depth() > 0);
    }

    #[test]
    fn decode_config_default_has_non_zero_values() {
        let config = DecodeConfig::default();
        assert!(config.max_vector_length() > 0);
        assert!(config.max_recursion_depth() > 0);
        assert!(config.max_string_length() > 0);
    }

    #[test]
    fn encode_config_with_limits_accepts_non_zero() {
        let depth = NonZeroU32::new(10).unwrap();
        let config = EncodeConfig::with_limits(depth);
        assert_eq!(config.max_recursion_depth(), 10);
    }

    #[test]
    fn decode_config_with_limits_accepts_non_zero() {
        let vec_len = NonZeroU32::new(100).unwrap();
        let depth = NonZeroU32::new(5).unwrap();
        let str_len = NonZeroU32::new(200).unwrap();

        let config = DecodeConfig::with_limits(vec_len, depth, str_len);

        assert_eq!(config.max_vector_length(), 100);
        assert_eq!(config.max_recursion_depth(), 5);
        assert_eq!(config.max_string_length(), 200);
    }
}
