//! Validation functions for JSON-RPC API inputs.
use base64::{Engine as _, engine::general_purpose::STANDARD};

use crate::errors::{Base64ValidationError, HexValidationError};

/// Validates that a string is a valid hex ID with "0x" prefix and optional length check.
///
/// # Arguments
/// * `value` - The hex string to validate (must start with "0x")
/// * `expected_str_length` - Optional expected total string length including "0x" prefix.
///   For example, 32 bytes = 64 hex characters + 2 for "0x" = 66 total length.
///
/// # Returns
/// * `Ok(())` if the value is valid
/// * `Err(HexValidationError)` with a type-safe error if validation fails
pub fn validate_hex_id_str(
    value: &str,
    expected_str_length: Option<usize>,
) -> Result<(), HexValidationError> {
    if !value.starts_with("0x") || value.len() <= 2 {
        return Err(HexValidationError::MustStartWith0x);
    }

    if let Some(expected_str_length) = expected_str_length
        && value.len() != expected_str_length
    {
        return Err(HexValidationError::LengthMismatch {
            expected: expected_str_length,
            actual: value.len(),
        });
    }

    let hex = &value[2..];

    // Hex strings must have even length because each byte is represented by exactly 2 hex characters
    if !hex.len().is_multiple_of(2) {
        return Err(HexValidationError::HexLengthMustBeEven);
    }
    if !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(HexValidationError::MustContainOnlyHexDigits);
    }
    Ok(())
}

/// Validates that a string is a valid base64-encoded value.
///
/// # Arguments
/// * `value` - The base64 string to validate
///
/// # Returns
/// * `Ok(())` if the value is valid base64
/// * `Err(Base64ValidationError)` with a type-safe error if validation fails
pub fn validate_base64(value: &str) -> Result<(), Base64ValidationError> {
    if value.is_empty() {
        return Err(Base64ValidationError::Empty);
    }
    // Validate by attempting to decode
    STANDARD
        .decode(value)
        .map_err(|e| Base64ValidationError::InvalidFormat(e.to_string()))?;
    Ok(())
}
