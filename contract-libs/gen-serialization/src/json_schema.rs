//! JSON Schema and Serde utilities for hex-encoded types.
//!
//! This module provides functions and macros for generating JSON schemas
//! and implementing Serialize/Deserialize for types that serialize as
//! hex-encoded strings with `0x` prefix.

use schemars::schema::{InstanceType, Metadata, Schema, SchemaObject, StringValidation};

/// Calculates the total length of a hex string including the "0x" prefix
/// (2 for "0x" + `bytes` * 2 for hex characters).
///
/// # Example
///
/// ```
/// use gen_serialization::hex_string_len_with_prefix;
///
/// assert_eq!(hex_string_len_with_prefix(32), 66); // "0x" + 64 hex chars
/// assert_eq!(hex_string_len_with_prefix(20), 42); // "0x" + 40 hex chars
/// ```
pub const fn hex_string_len_with_prefix(bytes: usize) -> usize {
    2usize.saturating_add(bytes.saturating_mul(2))
}

/// Creates a JSON schema for a hex-encoded value with `0x` prefix and fixed length.
///
/// The schema includes:
/// - `type: "string"`
/// - `minLength` and `maxLength` set to the total length including "0x"
/// - `pattern` regex enforcing `^0x[0-9a-fA-F]{N}$` format
/// - `title` set to the provided `name`
pub fn hex_json_schema(name: &str, bytes_len: usize) -> Schema {
    let total_len = hex_string_len_with_prefix(bytes_len);
    let hex_digits = bytes_len.saturating_mul(2);
    let mut obj = SchemaObject {
        instance_type: Some(InstanceType::String.into()),
        string: Some(Box::new(StringValidation {
            min_length: Some(total_len as u32),
            max_length: Some(total_len as u32),
            pattern: Some(format!(r"^0x[0-9a-fA-F]{{{hex_digits}}}$")),
        })),
        ..Default::default()
    };
    obj.metadata = Some(Box::new(Metadata {
        title: Some(name.to_string()),
        ..Default::default()
    }));
    obj.into()
}

/// Macro to implement `JsonSchema` for hex-encoded types with proper pattern constraints.
///
/// This macro generates a `schemars::JsonSchema` implementation for types that
/// serialize as `0x`-prefixed hex strings of a fixed byte length.
///
/// # Grammar
///
/// ```text
/// impl_hex_json_schema!($name:ident, $bytes_len:expr);
/// ```
///
/// # Expansion
///
/// Generates an `impl schemars::JsonSchema for $name` with:
/// - `schema_name()` returning the stringified type name
/// - `json_schema()` returning a string schema with min/max length and
///   pattern `^0x[0-9a-fA-F]{N}$` (via [`hex_json_schema`])
///
/// # Known limitations
///
/// - `$bytes_len` must be a compile-time constant expression.
/// - No trait bounds are required on `$name`; the macro only uses the name for the schema title.
///
/// # Example
///
/// ```ignore
/// use gen_serialization::impl_hex_json_schema;
///
/// pub struct MyHexType {
///     data: [u8; 32],
/// }
///
/// impl_hex_json_schema!(MyHexType, 32);
/// ```
#[macro_export]
macro_rules! impl_hex_json_schema {
    ($name:ident, $bytes_len:expr) => {
        impl ::schemars::JsonSchema for $name {
            fn schema_name() -> ::std::string::String {
                stringify!($name).to_string()
            }

            fn json_schema(
                _gen: &mut ::schemars::r#gen::SchemaGenerator,
            ) -> ::schemars::schema::Schema {
                $crate::hex_json_schema(stringify!($name), $bytes_len)
            }
        }
    };
}

#[cfg(test)]
mod tests {
    const TEST_BYTES_LEN: usize = 4;

    /// Test type for infallible deserialization
    #[derive(Debug, PartialEq, Eq)]
    struct InfallibleHexType {
        data: [u8; TEST_BYTES_LEN],
    }

    impl InfallibleHexType {
        fn new(data: [u8; TEST_BYTES_LEN]) -> Self {
            Self { data }
        }

        fn to_serialized_bytes(&self) -> [u8; TEST_BYTES_LEN] {
            self.data
        }

        fn from_serialized_bytes(bytes: &[u8; TEST_BYTES_LEN]) -> Self {
            Self { data: *bytes }
        }
    }

    crate::impl_hex_serde!(InfallibleHexType, TEST_BYTES_LEN, infallible);

    /// Test type for fallible deserialization
    #[derive(Debug, PartialEq, Eq)]
    struct FallibleHexType {
        data: [u8; TEST_BYTES_LEN],
    }

    /// Error returned when the first byte is zero (invalid)
    #[derive(Debug)]
    struct FirstByteZeroError;

    impl std::fmt::Display for FirstByteZeroError {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(f, "first byte cannot be zero")
        }
    }

    impl FallibleHexType {
        fn new(data: [u8; TEST_BYTES_LEN]) -> Result<Self, FirstByteZeroError> {
            if data[0] == 0 {
                return Err(FirstByteZeroError);
            }
            Ok(Self { data })
        }

        fn to_serialized_bytes(&self) -> [u8; TEST_BYTES_LEN] {
            self.data
        }

        fn try_from_serialized_bytes(
            bytes: &[u8; TEST_BYTES_LEN],
        ) -> Result<Self, FirstByteZeroError> {
            Self::new(*bytes)
        }
    }

    crate::impl_hex_serde!(FallibleHexType, TEST_BYTES_LEN, fallible);

    mod infallible_variant {
        use super::*;

        #[test]
        fn serializes_to_hex_string_with_0x_prefix() {
            let value = InfallibleHexType::new([0xde, 0xad, 0xbe, 0xef]);
            let json = serde_json::to_string(&value).expect("serialization should succeed");
            assert_eq!(json, r#""0xdeadbeef""#);
        }

        #[test]
        fn deserializes_from_hex_string_with_0x_prefix() {
            let json = r#""0xdeadbeef""#;
            let value: InfallibleHexType =
                serde_json::from_str(json).expect("deserialization should succeed");
            assert_eq!(value, InfallibleHexType::new([0xde, 0xad, 0xbe, 0xef]));
        }

        #[test]
        fn deserializes_from_hex_string_without_0x_prefix() {
            let json = r#""deadbeef""#;
            let value: InfallibleHexType =
                serde_json::from_str(json).expect("deserialization should succeed");
            assert_eq!(value, InfallibleHexType::new([0xde, 0xad, 0xbe, 0xef]));
        }

        #[test]
        fn roundtrip_preserves_value() {
            let original = InfallibleHexType::new([0x01, 0x23, 0x45, 0x67]);
            let json = serde_json::to_string(&original).expect("serialization should succeed");
            let deserialized: InfallibleHexType =
                serde_json::from_str(&json).expect("deserialization should succeed");
            assert_eq!(original, deserialized);
        }

        #[test]
        fn rejects_wrong_byte_length() {
            // Too short (3 bytes instead of 4)
            let json = r#""0xaabbcc""#;
            let result: Result<InfallibleHexType, _> = serde_json::from_str(json);
            let err = result.expect_err("should reject wrong length");
            assert!(
                err.to_string().contains("must be 4 bytes"),
                "error message should mention expected length: {err}"
            );
        }

        #[test]
        fn rejects_invalid_hex() {
            let json = r#""0xnotvalidhex""#;
            let result: Result<InfallibleHexType, _> = serde_json::from_str(json);
            assert!(result.is_err(), "should reject invalid hex");
        }

        #[test]
        fn handles_zero_bytes() {
            let value = InfallibleHexType::new([0x00, 0x00, 0x00, 0x00]);
            let json = serde_json::to_string(&value).expect("serialization should succeed");
            assert_eq!(json, r#""0x00000000""#);

            let deserialized: InfallibleHexType =
                serde_json::from_str(&json).expect("deserialization should succeed");
            assert_eq!(value, deserialized);
        }

        #[test]
        fn handles_uppercase_hex() {
            let json = r#""0xDEADBEEF""#;
            let value: InfallibleHexType =
                serde_json::from_str(json).expect("should accept uppercase hex");
            assert_eq!(value, InfallibleHexType::new([0xde, 0xad, 0xbe, 0xef]));
        }

        #[test]
        fn handles_mixed_case_hex() {
            let json = r#""0xDeAdBeEf""#;
            let value: InfallibleHexType =
                serde_json::from_str(json).expect("should accept mixed case hex");
            assert_eq!(value, InfallibleHexType::new([0xde, 0xad, 0xbe, 0xef]));
        }
    }

    mod fallible_variant {
        use super::*;

        #[test]
        fn serializes_to_hex_string_with_0x_prefix() {
            let value = FallibleHexType::new([0xde, 0xad, 0xbe, 0xef]).expect("valid first byte");
            let json = serde_json::to_string(&value).expect("serialization should succeed");
            assert_eq!(json, r#""0xdeadbeef""#);
        }

        #[test]
        fn deserializes_from_hex_string_with_0x_prefix() {
            let json = r#""0xdeadbeef""#;
            let value: FallibleHexType =
                serde_json::from_str(json).expect("deserialization should succeed");
            assert_eq!(
                value,
                FallibleHexType::new([0xde, 0xad, 0xbe, 0xef]).expect("valid")
            );
        }

        #[test]
        fn deserializes_from_hex_string_without_0x_prefix() {
            let json = r#""deadbeef""#;
            let value: FallibleHexType =
                serde_json::from_str(json).expect("deserialization should succeed");
            assert_eq!(
                value,
                FallibleHexType::new([0xde, 0xad, 0xbe, 0xef]).expect("valid")
            );
        }

        #[test]
        fn roundtrip_preserves_value() {
            let original = FallibleHexType::new([0x01, 0x23, 0x45, 0x67]).expect("valid");
            let json = serde_json::to_string(&original).expect("serialization should succeed");
            let deserialized: FallibleHexType =
                serde_json::from_str(&json).expect("deserialization should succeed");
            assert_eq!(original, deserialized);
        }

        #[test]
        fn rejects_wrong_byte_length() {
            // Too short (3 bytes instead of 4)
            let json = r#""0xaabbcc""#;
            let result: Result<FallibleHexType, _> = serde_json::from_str(json);
            let err = result.expect_err("should reject wrong length");
            assert!(
                err.to_string().contains("must be 4 bytes"),
                "error message should mention expected length: {err}"
            );
        }

        #[test]
        fn rejects_invalid_hex() {
            let json = r#""0xnotvalidhex""#;
            let result: Result<FallibleHexType, _> = serde_json::from_str(json);
            assert!(result.is_err(), "should reject invalid hex");
        }

        #[test]
        fn propagates_try_from_error() {
            // First byte is zero, which FallibleHexType rejects
            let json = r#""0x00aabbcc""#;
            let result: Result<FallibleHexType, _> = serde_json::from_str(json);
            let err = result.expect_err("should reject zero first byte");
            assert!(
                err.to_string().contains("first byte cannot be zero"),
                "should propagate the custom error: {err}"
            );
        }

        #[test]
        fn handles_uppercase_hex() {
            let json = r#""0xDEADBEEF""#;
            let value: FallibleHexType =
                serde_json::from_str(json).expect("should accept uppercase hex");
            assert_eq!(
                value,
                FallibleHexType::new([0xde, 0xad, 0xbe, 0xef]).expect("valid")
            );
        }
    }
}
