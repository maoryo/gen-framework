//! Test module for validation functions.
//! This file is intentionally excluded from spell checking.
#[cfg(test)]
mod tests {
    use crate::errors::{Base64ValidationError, HexValidationError};
    use crate::validations::{validate_base64, validate_hex_id_str};
    use rstest::rstest;

    #[rstest]
    #[case(
        "0x1234567890abcdef1234567890abcdef1234567890abcdef1234567890abcdef",
        Some(66)
    )]
    #[case(
        "0x1234567890abcdef1234567890abcdef1234567890abcdef1234567890abcdef1234567890abcdef1234567890abcdef1234567890abcdef1234567890abcdef",
        Some(130)
    )]
    #[case("0xab", Some(4))]
    fn validate_hex_id_str_valid_with_length(
        #[case] value: &str,
        #[case] expected_length: Option<usize>,
    ) {
        assert!(validate_hex_id_str(value, expected_length).is_ok());
    }

    #[rstest]
    #[case("0x1234567890abcdef")]
    #[case("0xab")]
    #[case("0x1234567890abcdef1234567890abcdef")]
    fn validate_hex_id_str_valid_no_length_check(#[case] value: &str) {
        assert!(validate_hex_id_str(value, None).is_ok());
    }

    #[rstest]
    #[case("1234567890abcdef", Some(18))]
    #[case("abcdef", Some(8))]
    fn validate_hex_id_str_invalid_missing_prefix(
        #[case] value: &str,
        #[case] expected_length: Option<usize>,
    ) {
        assert_eq!(
            validate_hex_id_str(value, expected_length),
            Err(HexValidationError::MustStartWith0x)
        );
    }

    #[rstest]
    #[case("0x", Some(2))]
    #[case("0x", None)]
    fn validate_hex_id_str_invalid_only_prefix(
        #[case] value: &str,
        #[case] expected_length: Option<usize>,
    ) {
        assert_eq!(
            validate_hex_id_str(value, expected_length),
            Err(HexValidationError::MustStartWith0x)
        );
    }

    #[rstest]
    #[case("0123456789abcdef", Some(18))]
    #[case("x1234567890abcdef", Some(18))]
    #[case("", Some(2))]
    #[case("", None)]
    fn validate_hex_id_str_invalid_prefix_variants(
        #[case] value: &str,
        #[case] expected_length: Option<usize>,
    ) {
        assert_eq!(
            validate_hex_id_str(value, expected_length),
            Err(HexValidationError::MustStartWith0x)
        );
    }

    #[rstest]
    #[case("0x1234567890abcde", Some(18), 17)]
    #[case("0x1234567890abcdef12", Some(18), 20)]
    #[case("0x1234567890abcdef", Some(22), 18)]
    fn validate_hex_id_str_invalid_length_mismatch(
        #[case] value: &str,
        #[case] expected_length: Option<usize>,
        #[case] actual_length: usize,
    ) {
        assert_eq!(
            validate_hex_id_str(value, expected_length),
            Err(HexValidationError::LengthMismatch {
                expected: expected_length.unwrap(),
                actual: actual_length,
            })
        );
    }

    #[rstest]
    #[case("0x123", Some(5))]
    #[case("0xabcde", None)]
    #[case("0xa", Some(3))]
    fn validate_hex_id_str_invalid_odd_length(
        #[case] value: &str,
        #[case] expected_length: Option<usize>,
    ) {
        assert_eq!(
            validate_hex_id_str(value, expected_length),
            Err(HexValidationError::HexLengthMustBeEven)
        );
    }

    #[rstest]
    #[case("0x1234567890abcdefg0")]
    #[case("0x1234567890abcdez00")]
    #[case("0x1234567890abcdeG00")]
    #[case("0x1234567890abcde!00")]
    #[case("0x1234567890abcde 00")]
    #[case("0x1234567890abc!ef00")]
    fn validate_hex_id_str_invalid_non_hex_characters(#[case] value: &str) {
        assert_eq!(
            validate_hex_id_str(value, None),
            Err(HexValidationError::MustContainOnlyHexDigits)
        );
    }

    #[test]
    fn validate_hex_id_str_edge_cases() {
        // Single character (odd length)
        assert_eq!(
            validate_hex_id_str("0xa", None),
            Err(HexValidationError::HexLengthMustBeEven)
        );

        // Empty hex part (only prefix)
        assert_eq!(
            validate_hex_id_str("0x", None),
            Err(HexValidationError::MustStartWith0x)
        );

        // Very long valid hex (200 hex chars + 2 for "0x" = 202 total)
        let long_hex = "0x".to_string() + &"a".repeat(200);
        assert!(validate_hex_id_str(&long_hex, Some(202)).is_ok());

        // Valid with uppercase hex (6 hex chars + 2 for "0x" = 8 total)
        assert!(validate_hex_id_str("0xABCDEF", Some(8)).is_ok());
        // Valid with uppercase hex (16 hex chars + 2 for "0x" = 18 total)
        assert!(validate_hex_id_str("0x0123456789ABCDEF", Some(18)).is_ok());
    }

    #[rstest]
    #[case("0xAbCdEf", Some(8))]
    #[case("0x1234aBcD", Some(10))]
    fn validate_hex_id_str_mixed_case_valid(
        #[case] value: &str,
        #[case] expected_length: Option<usize>,
    ) {
        assert!(validate_hex_id_str(value, expected_length).is_ok());
    }

    #[rstest]
    #[case("0x0000000000000000", Some(18))]
    #[case("0xFFFFFFFFFFFFFFFF", Some(18))]
    fn validate_hex_id_str_zero_and_max_values(
        #[case] value: &str,
        #[case] expected_length: Option<usize>,
    ) {
        assert!(validate_hex_id_str(value, expected_length).is_ok());
    }

    #[rstest]
    #[case("dGVzdA==")]
    #[case("SGVsbG8gV29ybGQ=")]
    #[case("MTIzNDU2Nzg5MA==")]
    #[case("YQ==")]
    #[case("YWI=")]
    #[case("YWJj")]
    fn validate_base64_valid_strings(#[case] value: &str) {
        assert!(validate_base64(value).is_ok());
    }

    #[test]
    fn validate_base64_valid_long_strings() {
        // Longer base64 strings
        let long_base64 = "MTIzNDU2Nzg5MGFiY2RlZmdoaWprbG1ub3BxcnN0dXZ3eHl6QUJDREVGR0hJSktMTU5PUFFSU1RVVldYWVowMTIzNDU2Nzg5MA==".to_string();
        assert!(validate_base64(&long_base64).is_ok());

        // Very long valid base64
        let very_long = "dGVzdCBzdHJpbmcgdGhhdCBpcyBtdWNoIGxvbmdlciB0aGFuIHRoZSBwcmV2aW91cyBvbmVzIGFuZCBtdXN0IGJlIGV2ZW4gbG9uZ2VyIHRvIHRlc3QgdGhlIGVkZ2UgY2FzZSBvZiB2ZXJ5IGxvbmcgYmFzZTY0IHN0cmluZ3M=".to_string();
        assert!(validate_base64(&very_long).is_ok());
    }

    #[test]
    fn validate_base64_empty_string() {
        assert_eq!(validate_base64(""), Err(Base64ValidationError::Empty));
    }

    #[rstest]
    #[case("dGVzdA==!")]
    #[case("dGVzdA== ")]
    #[case("dGVzdA==\n")]
    #[case("dGVzdA==\t")]
    #[case("dGVzdA===")]
    #[case("dGVzdA=")]
    #[case("dGV!dA==")]
    #[case("dGV@dA==")]
    #[case("not base64!!!")]
    #[case("123!@#")]
    fn validate_base64_invalid_characters(#[case] value: &str) {
        assert!(matches!(
            validate_base64(value),
            Err(Base64ValidationError::InvalidFormat(_))
        ));
    }

    #[test]
    fn validate_base64_edge_cases() {
        // Single character
        assert!(validate_base64("YQ==").is_ok());

        // Base64 with only padding
        assert!(matches!(
            validate_base64("=="),
            Err(Base64ValidationError::InvalidFormat(_))
        ));
        assert!(matches!(
            validate_base64("="),
            Err(Base64ValidationError::InvalidFormat(_))
        ));
    }
}
