//! Hex string parsing utilities.
//!
//! This module provides utilities for parsing hex-encoded byte arrays,
//! commonly used for entity IDs and other 32-byte identifiers in ABI definitions.

/// Strip the `0x` or `0X` prefix from a hex string if present.
///
/// # Examples
///
/// ```
/// use gen_contract_metadata::hex::strip_hex_prefix;
///
/// assert_eq!(strip_hex_prefix("0xabc123"), "abc123");
/// assert_eq!(strip_hex_prefix("0Xabc123"), "abc123");
/// assert_eq!(strip_hex_prefix("abc123"), "abc123");
/// ```
pub fn strip_hex_prefix(s: &str) -> &str {
    s.strip_prefix("0x")
        .or_else(|| s.strip_prefix("0X"))
        .unwrap_or(s)
}

/// Parse a hex string into a 32-byte array.
///
/// The hex string is right-aligned in the result array (left-padded with zeros).
/// Supports optional `0x` prefix.
///
/// # Examples
///
/// ```
/// use gen_contract_metadata::hex::parse_hex_to_bytes_32;
///
/// // Full 64-char hex string
/// let bytes = parse_hex_to_bytes_32("0x656e746974795f30000000000000000000000000000000000000000000000000");
/// assert_eq!(bytes[0], 0x65); // 'e'
/// assert_eq!(bytes[1], 0x6e); // 'n'
///
/// // Short hex string is right-aligned (left-padded with zeros)
/// let bytes = parse_hex_to_bytes_32("0x01");
/// assert_eq!(bytes[30], 0x00);
/// assert_eq!(bytes[31], 0x01);
/// ```
pub fn parse_hex_to_bytes_32(hex_str: &str) -> [u8; 32] {
    let stripped = strip_hex_prefix(hex_str);
    let mut result = [0u8; 32];

    // Decode hex string to bytes
    let decoded = match hex::decode(stripped) {
        Ok(bytes) => bytes,
        Err(_) => return result, // Return zeros on decode error
    };

    // Right-align the bytes in the 32-byte array (left-pad with zeros)
    let offset = 32usize.saturating_sub(decoded.len());
    let copy_len = decoded.len().min(32);
    result[offset..offset.saturating_add(copy_len)].copy_from_slice(&decoded[..copy_len]);

    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_hex_prefix_handles_common_cases() {
        assert_eq!(strip_hex_prefix("0xabc123"), "abc123");
        assert_eq!(strip_hex_prefix("0Xabc123"), "abc123");
        assert_eq!(strip_hex_prefix("abc123"), "abc123");
        assert_eq!(strip_hex_prefix(""), "");
    }

    #[test]
    fn parse_hex_to_bytes_32_full_string() {
        let hex = "656e746974795f30000000000000000000000000000000000000000000000000";
        let bytes = parse_hex_to_bytes_32(hex);
        assert_eq!(bytes[0], 0x65); // 'e'
        assert_eq!(bytes[1], 0x6e); // 'n'
        assert_eq!(bytes[7], 0x30); // '0'
    }

    #[test]
    fn parse_hex_to_bytes_32_with_0x_prefix() {
        let hex = "0x656e746974795f30000000000000000000000000000000000000000000000000";
        let bytes = parse_hex_to_bytes_32(hex);
        assert_eq!(bytes[0], 0x65);
    }

    #[test]
    fn parse_hex_to_bytes_32_short_right_aligns() {
        let bytes = parse_hex_to_bytes_32("0x01");
        assert_eq!(bytes[31], 0x01);
        assert_eq!(bytes[30], 0x00);
    }

    #[test]
    fn parse_hex_to_bytes_32_empty_returns_zeros() {
        let bytes = parse_hex_to_bytes_32("");
        assert_eq!(bytes, [0u8; 32]);
    }

    #[test]
    fn parse_hex_to_bytes_32_invalid_hex_returns_zeros() {
        let bytes = parse_hex_to_bytes_32("0xGGGG");
        assert_eq!(bytes, [0u8; 32]);
    }
}
