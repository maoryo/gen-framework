//! ABI verification utilities for comparing ABI JSON files with embedded ABIs.
//!
//! This module provides functionality to verify that the ABI JSON embedded in compiled
//! contract object files matches the corresponding `.abi.json` files in the artifacts directory.

use gen_contract_metadata::abi::{Abi, abi_v1::AbiContract};
use gen_riscv_artifact::read_abi_json_from_riscv;
use serde_json::from_str;
use thiserror::Error;

/// Errors that can occur during ABI verification.
#[derive(Debug, Error)]
pub enum AbiVerificationError {
    /// The embedded ABI does not match the ABI JSON file.
    #[error("embedded ABI does not match ABI file")]
    AbiMismatch,

    /// Failed to extract ABI from the object file.
    #[error("failed to extract ABI from object file: {0}")]
    ExtractionError(String),

    /// Failed to read or parse the ABI JSON file.
    #[error("failed to parse ABI JSON: {0}")]
    ParseError(String),
}

/// Verify that the embedded ABI in object file bytes matches the ABI JSON content.
///
/// This function performs a semantic comparison between the ABI embedded in the compiled
/// object file bytes and the ABI JSON content by parsing both into `AbiContract` structs
/// and comparing them using `PartialEq`.
///
/// # Arguments
///
/// * `object_bytes` - Bytes of the compiled object file (`.o`)
/// * `abi_json_content` - Content of the ABI JSON file
///
/// # Returns
///
/// `Ok(())` if the ABIs match semantically, or an error describing the mismatch.
pub fn verify_embedded_abi_from_bytes(
    object_bytes: &[u8],
    abi_json_content: &str,
) -> Result<(), AbiVerificationError> {
    let embedded_abi = read_abi_json_from_riscv(object_bytes)
        .map_err(|e| AbiVerificationError::ExtractionError(e.to_string()))?;

    verify_abi_match(&embedded_abi, abi_json_content)
}

/// Verify that an extracted ABI matches the ABI JSON content.
///
/// This is an internal helper that performs the semantic comparison after extraction.
/// It's exposed for testing purposes.
fn verify_abi_match(
    embedded_abi: &Abi,
    abi_json_content: &str,
) -> Result<(), AbiVerificationError> {
    // Extract AbiContract from the versioned Abi enum using irrefutable let binding
    let Abi::V1(embedded_contract) = embedded_abi;

    let file_contract: AbiContract =
        from_str(abi_json_content).map_err(|e| AbiVerificationError::ParseError(e.to_string()))?;

    if embedded_contract != &file_contract {
        return Err(AbiVerificationError::AbiMismatch);
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use gen_contract_metadata::abi::abi_v1::{
        AbiEncoding, AbiMethod, AbiMethodValueType, AbiParam, PrimitiveType,
    };
    use gen_contract_metadata::access_modifiers::AccessModifier;
    use serde_json::to_string;

    fn create_test_abi_contract(method_name: &str) -> AbiContract {
        let method = AbiMethod::builder()
            .name(method_name.into())
            .access_modifier(AccessModifier::View)
            .params(vec![AbiParam::new(
                "arg",
                AbiMethodValueType::Primitive(PrimitiveType::U32),
            )])
            .returns(vec![])
            .is_async(false)
            .build()
            .expect("valid method");

        AbiContract::builder()
            .contract_name("test_contract".into())
            .encoding(AbiEncoding::Borsh)
            .module_name("test_module".into())
            .component_type_index(0.into())
            .contract_version("1.0.0".into())
            .methods(vec![method])
            .build()
    }

    #[test]
    fn invalid_object_bytes_returns_extraction_error() {
        let object_bytes = b"not a valid ELF file";
        let abi_content = "{}";

        let result = verify_embedded_abi_from_bytes(object_bytes, abi_content);

        assert!(matches!(
            result,
            Err(AbiVerificationError::ExtractionError(_))
        ));
    }

    #[test]
    fn verify_abi_match_returns_ok_when_abis_match() {
        let contract = create_test_abi_contract("test_method");
        let embedded_abi = Abi::V1(contract.clone());
        let abi_json = to_string(&contract).expect("serialization should succeed");

        let result = verify_abi_match(&embedded_abi, &abi_json);

        assert!(result.is_ok());
    }

    #[test]
    fn verify_abi_match_returns_mismatch_when_abis_differ() {
        let embedded_contract = create_test_abi_contract("embedded_method");
        let file_contract = create_test_abi_contract("different_method");
        let embedded_abi = Abi::V1(embedded_contract);
        let abi_json = to_string(&file_contract).expect("serialization should succeed");

        let result = verify_abi_match(&embedded_abi, &abi_json);

        assert!(matches!(result, Err(AbiVerificationError::AbiMismatch)));
    }

    #[test]
    fn verify_abi_match_returns_parse_error_for_invalid_json() {
        let contract = create_test_abi_contract("test_method");
        let embedded_abi = Abi::V1(contract);
        let invalid_json = "{ not valid json }";

        let result = verify_abi_match(&embedded_abi, invalid_json);

        assert!(matches!(result, Err(AbiVerificationError::ParseError(_))));
    }

    #[test]
    fn verify_abi_match_returns_parse_error_for_wrong_structure() {
        let contract = create_test_abi_contract("test_method");
        let embedded_abi = Abi::V1(contract);
        let wrong_structure_json = r#"{"wrong": "structure"}"#;

        let result = verify_abi_match(&embedded_abi, wrong_structure_json);

        assert!(matches!(result, Err(AbiVerificationError::ParseError(_))));
    }

    #[test]
    fn parse_error_formats_correctly() {
        let err = AbiVerificationError::ParseError("unexpected token".to_string());
        assert_eq!(
            err.to_string(),
            "failed to parse ABI JSON: unexpected token"
        );
    }

    #[test]
    fn extraction_error_formats_correctly() {
        let err = AbiVerificationError::ExtractionError("invalid ELF".to_string());
        assert_eq!(
            err.to_string(),
            "failed to extract ABI from object file: invalid ELF"
        );
    }

    #[test]
    fn abi_mismatch_error_formats_correctly() {
        let err = AbiVerificationError::AbiMismatch;
        assert_eq!(err.to_string(), "embedded ABI does not match ABI file");
    }
}
