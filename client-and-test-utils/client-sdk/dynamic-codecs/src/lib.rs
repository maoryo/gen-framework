//! Dynamic codec-based encoding and decoding based on ABI v1 metadata.
//!
//! This crate provides runtime encoding/decoding of values according to contract ABI
//! specifications, without requiring compile-time knowledge of the types. It exposes
//! a codec interface so additional encodings can be added over time. The default
//! implementation is Borsh.
//!
//! # Example
//!
//! ```
//! use dynamic_codecs::{decode_result, encode_args};
//! use gen_contract_metadata::abi::abi_v1::AbiContract;
//! use serde_json::json;
//!
//! // Define a simple ABI with a u64 parameter/return
//! let abi_json = r#"{
//!     "contract_name": "example",
//!     "encoding": "Borsh",
//!     "module_name": "default",
//!     "component_type_index": 0,
//!     "contract_version": "1.0.0",
//!     "methods": [
//!         {
//!             "name": "set_value",
//!             "access_modifier": "public",
//!             "params": [{"name": "value", "type": {"primitive": "u64"}}],
//!             "returns": [],
//!             "is_async": false
//!         },
//!         {
//!             "name": "get_value",
//!             "access_modifier": "view",
//!             "params": [],
//!             "returns": [{"name": "value", "type": {"primitive": "u64"}}],
//!             "is_async": false
//!         }
//!     ],
//!     "types": []
//! }"#;
//!
//! let abi: AbiContract = serde_json::from_str(abi_json).unwrap();
//!
//! // Encode arguments for a method call
//! let encoded = encode_args(&abi, "set_value", &[json!("42")]).unwrap();
//! assert_eq!(encoded, 42u64.to_le_bytes()); // Borsh encodes u64 as little-endian
//!
//! // Decode result from a view call (same bytes work for decoding)
//! let result = decode_result(&abi, "get_value", &encoded).unwrap();
//! assert_eq!(result.to_json(), json!("42"));
//! ```

mod codec;
pub mod codecs;
mod config;
mod error;
mod parse;
#[cfg(test)]
mod test_util;
mod type_resolver;
mod value;

use gen_contract_metadata::abi::abi_v1::{AbiContract, AbiEncoding};
use serde_json::Value as JsonValue;
use std::collections::HashSet;

pub use codec::Codec;
pub use codecs::borsh::BorshCodec;
pub use config::{DecodeConfig, EncodeConfig};
pub use error::{DynamicCodecError, Result};
pub use value::{DynamicValue, EnumFields};

/// Returns the JSON type name for a value in lowercase.
pub fn json_value_type_name(value: &JsonValue) -> &'static str {
    match value {
        JsonValue::Null => "null",
        JsonValue::Bool(_) => "bool",
        JsonValue::Number(_) => "number",
        JsonValue::String(_) => "string",
        JsonValue::Array(_) => "array",
        JsonValue::Object(_) => "object",
    }
}

/// Resolve the codec for a given ABI encoding.
pub fn codec_for_encoding(encoding: &AbiEncoding) -> Result<Box<dyn Codec>> {
    match encoding {
        AbiEncoding::Borsh => Ok(Box::new(BorshCodec)),
    }
}

/// Resolve the codec declared by a contract ABI.
pub fn codec_for_abi(abi: &AbiContract) -> Result<Box<dyn Codec>> {
    codec_for_encoding(&abi.encoding)
}

/// Encode method arguments using the codec declared by the ABI (Borsh today).
pub fn encode_args(abi: &AbiContract, method_name: &str, args: &[JsonValue]) -> Result<Vec<u8>> {
    encode_args_with_config(abi, method_name, args, &EncodeConfig::new())
}

/// Encode method arguments with custom limits using the ABI's codec.
pub fn encode_args_with_config(
    abi: &AbiContract,
    method_name: &str,
    args: &[JsonValue],
    config: &EncodeConfig,
) -> Result<Vec<u8>> {
    let codec = codec_for_abi(abi)?;
    codec.encode_args(abi, method_name, args, config)
}

/// Decode method arguments from the codec's binary format using the ABI.
pub fn decode_args(abi: &AbiContract, method_name: &str, bytes: &[u8]) -> Result<DynamicValue> {
    decode_args_with_config(abi, method_name, bytes, &DecodeConfig::default())
}

/// Decode method arguments with custom limits using the ABI's codec.
pub fn decode_args_with_config(
    abi: &AbiContract,
    method_name: &str,
    bytes: &[u8],
    config: &DecodeConfig,
) -> Result<DynamicValue> {
    let codec = codec_for_abi(abi)?;
    codec.decode_args(abi, method_name, bytes, config)
}

/// Decode method result bytes using the codec declared by the ABI (Borsh today).
pub fn decode_result(abi: &AbiContract, method_name: &str, bytes: &[u8]) -> Result<DynamicValue> {
    decode_result_with_config(abi, method_name, bytes, &DecodeConfig::default())
}

/// Decode method result bytes with custom limits using the ABI's codec.
pub fn decode_result_with_config(
    abi: &AbiContract,
    method_name: &str,
    bytes: &[u8],
    config: &DecodeConfig,
) -> Result<DynamicValue> {
    let codec = codec_for_abi(abi)?;
    codec.decode_result(abi, method_name, bytes, config)
}

/// Decode event payload bytes using the codec declared by the ABI (Borsh today).
///
/// This function is used to decode typed event payloads emitted via `Event::emit()`.
/// The event name should match an event type defined in the ABI's `events` field.
///
/// # Arguments
///
/// * `abi` - The contract ABI containing event type definitions
/// * `event_name` - The name of the event type (from the event payload)
/// * `bytes` - The Borsh-serialized event payload bytes
///
/// # Returns
///
/// Returns `Ok(DynamicValue)` with the decoded event data, or an error if:
/// - The event type is not found in the ABI
/// - Decoding fails
///
/// # Example
///
/// ```ignore
/// let decoded = decode_event(&abi, "TokenTransferred", &event_bytes)?;
/// let json = decoded.to_json();
/// println!("From: {}, To: {}, Amount: {}", json["from"], json["to"], json["amount"]);
/// ```
pub fn decode_event(abi: &AbiContract, event_name: &str, bytes: &[u8]) -> Result<DynamicValue> {
    decode_event_with_config(abi, event_name, bytes, &DecodeConfig::default())
}

/// Decode event payload bytes with custom limits using the ABI's codec.
pub fn decode_event_with_config(
    abi: &AbiContract,
    event_name: &str,
    bytes: &[u8],
    config: &DecodeConfig,
) -> Result<DynamicValue> {
    let codec = codec_for_abi(abi)?;
    codec.decode_event(abi, event_name, bytes, config)
}

/// Converts a JSON object with named parameters to an ordered array based on ABI method parameter order.
///
/// This function is useful for CLI tools where users provide parameters as a JSON object with named
/// fields (e.g., `{"name": "Token", "symbol": "TKN"}`) rather than an ordered array.
///
/// # Arguments
///
/// * `abi` - The contract ABI containing method signatures
/// * `method_name` - The name of the method whose parameters are being normalized
/// * `params_obj` - A JSON object mapping parameter names to their values
///
/// # Returns
///
/// Returns `Ok(Vec<JsonValue>)` with parameter values in the order defined by the ABI method,
/// or `Err(DynamicCodecError)` if:
/// - The method is not found in the ABI
/// - Required parameters are missing
/// - Extra parameters not in the ABI are provided
///
/// # Example
///
/// ```ignore
/// use dynamic_codecs::args_from_object;
/// use gen_contract_metadata::abi::abi_v1::AbiContract;
/// use serde_json::json;
///
/// let abi: AbiContract = /* ... load or build ABI ... */;
/// let params_obj = json!({
///     "name": "Token",
///     "symbol": "TKN",
///     "decimals": 18
/// });
///
/// let ordered_args = args_from_object(&abi, "deploy", params_obj.as_object().unwrap())?;
/// // ordered_args is now [json!("Token"), json!("TKN"), json!(18)]
/// ```
pub fn args_from_object(
    abi: &AbiContract,
    method_name: &str,
    params_obj: &serde_json::Map<String, JsonValue>,
) -> Result<Vec<JsonValue>> {
    use crate::type_resolver::TypeResolver;

    let resolver = TypeResolver::new(abi);
    let method = resolver.find_method(method_name)?;

    let mut ordered_values = Vec::with_capacity(method.params.len());
    let mut missing_params = Vec::new();

    // Build ordered array and collect missing parameters
    for param in &method.params {
        let param_name = param.name.as_ref();
        match params_obj.get(param_name) {
            Some(value) => {
                ordered_values.push(value.clone());
            }
            None => {
                missing_params.push(param_name);
            }
        }
    }

    // Check for extra parameters that aren't in the ABI
    let abi_param_names: HashSet<&str> = method.params.iter().map(|p| p.name.as_ref()).collect();
    let extra_params: Vec<String> = params_obj
        .keys()
        .filter(|key| !abi_param_names.contains(key.as_str()))
        .cloned()
        .collect();

    // Report errors
    if !missing_params.is_empty() {
        return Err(DynamicCodecError::JsonError {
            context: format!("method '{method_name}' parameters"),
            message: format!(
                "Missing required parameters: {}. Available parameters: {}",
                missing_params.join(", "),
                method
                    .params
                    .iter()
                    .map(|p| p.name.as_ref())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        });
    }

    if !extra_params.is_empty() {
        return Err(DynamicCodecError::JsonError {
            context: format!("method '{method_name}' parameters"),
            message: format!(
                "Unknown parameters: {}. Valid parameters: {}",
                extra_params.join(", "),
                method
                    .params
                    .iter()
                    .map(|p| p.name.as_ref())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        });
    }

    Ok(ordered_values)
}

// Note: internal parsing/resolution utilities are intentionally not exported.
// External users should use the higher-level encode_args and decode_result.

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::make_primitives_abi;
    use gen_contract_metadata::{
        abi::abi_v1::{AbiMethod, AbiMethodValueType, AbiParam, PrimitiveType},
        access_modifiers::AccessModifier,
    };
    use serde_json::json;

    #[test]
    fn codec_resolves_from_abi() {
        let abi = make_primitives_abi();
        let codec = codec_for_abi(&abi).expect("resolve codec");
        assert_eq!(codec.encoding(), AbiEncoding::Borsh);
    }

    // =============================================================================
    // args_from_object tests
    // =============================================================================

    fn make_multi_param_method() -> AbiMethod {
        AbiMethod::builder()
            .name("test_method".into())
            .access_modifier(AccessModifier::Public)
            .params(vec![
                AbiParam::new("name", AbiMethodValueType::primitive(PrimitiveType::String)),
                AbiParam::new("value", AbiMethodValueType::primitive(PrimitiveType::U64)),
                AbiParam::new(
                    "enabled",
                    AbiMethodValueType::primitive(PrimitiveType::Bool),
                ),
            ])
            .returns(vec![])
            .is_async(false)
            .build()
            .expect("valid method")
    }

    fn make_multi_param_abi() -> AbiContract {
        AbiContract::builder()
            .contract_name("test".into())
            .encoding(AbiEncoding::Borsh)
            .module_name("default".into())
            .component_type_index(gen_contract_metadata::abi::abi_v1::ComponentTypeIndex::new(
                0,
            ))
            .methods(vec![make_multi_param_method()])
            .types(vec![])
            .build()
    }

    #[test]
    fn args_from_object_success() {
        let abi = make_multi_param_abi();
        let params_obj = json!({
            "name": "test",
            "value": 42,
            "enabled": true
        })
        .as_object()
        .unwrap()
        .clone();

        let result = args_from_object(&abi, "test_method", &params_obj).expect("should succeed");
        assert_eq!(result.len(), 3);
        assert_eq!(result[0], json!("test"));
        assert_eq!(result[1], json!(42));
        assert_eq!(result[2], json!(true));
    }

    #[test]
    fn args_from_object_different_order() {
        let abi = make_multi_param_abi();
        // Parameters in different order - should still work
        let params_obj = json!({
            "enabled": false,
            "name": "reordered",
            "value": 100
        })
        .as_object()
        .unwrap()
        .clone();

        let result = args_from_object(&abi, "test_method", &params_obj).expect("should succeed");
        assert_eq!(result.len(), 3);
        // Should be in ABI order: name, value, enabled
        assert_eq!(result[0], json!("reordered"));
        assert_eq!(result[1], json!(100));
        assert_eq!(result[2], json!(false));
    }

    #[test]
    fn args_from_object_missing_parameter() {
        let abi = make_multi_param_abi();
        let params_obj = json!({
            "name": "test",
            "value": 42
            // missing "enabled"
        })
        .as_object()
        .unwrap()
        .clone();

        let result = args_from_object(&abi, "test_method", &params_obj);
        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(err.to_string().contains("Missing required parameters"));
        assert!(err.to_string().contains("enabled"));
    }

    #[test]
    fn args_from_object_extra_parameter() {
        let abi = make_multi_param_abi();
        let params_obj = json!({
            "name": "test",
            "value": 42,
            "enabled": true,
            "extra": "should fail"
        })
        .as_object()
        .unwrap()
        .clone();

        let result = args_from_object(&abi, "test_method", &params_obj);
        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(err.to_string().contains("Unknown parameters"));
        assert!(err.to_string().contains("extra"));
    }

    #[test]
    fn args_from_object_method_not_found() {
        let abi = make_multi_param_abi();
        let params_obj = json!({
            "name": "test"
        })
        .as_object()
        .unwrap()
        .clone();

        let result = args_from_object(&abi, "nonexistent_method", &params_obj);
        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(err.to_string().contains("not found"));
    }

    #[test]
    fn args_from_object_no_parameters() {
        let abi = make_primitives_abi();
        let params_obj = json!({}).as_object().unwrap().clone();

        // Test with a method that has no parameters
        let result = args_from_object(&abi, "void_method", &params_obj).expect("should succeed");
        assert_eq!(result.len(), 0);
    }

    #[test]
    fn args_from_object_empty_object_with_params_required() {
        let abi = make_multi_param_abi();
        let params_obj = json!({}).as_object().unwrap().clone();

        let result = args_from_object(&abi, "test_method", &params_obj);
        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(err.to_string().contains("Missing required parameters"));
    }

    // =============================================================================
    // decode_args / decode_args_with_config tests
    // =============================================================================

    #[test]
    fn decode_args_single_u64() {
        let abi = make_primitives_abi();
        let bytes = 42u64.to_le_bytes();
        let result = decode_args(&abi, "set_u64", &bytes).expect("decode should succeed");
        assert_eq!(result.to_json(), json!("42"));
    }

    #[test]
    fn decode_args_with_config_single_u64() {
        let abi = make_primitives_abi();
        let bytes = 99u64.to_le_bytes();
        let result = decode_args_with_config(&abi, "set_u64", &bytes, &DecodeConfig::default())
            .expect("decode should succeed");
        assert_eq!(result.to_json(), json!("99"));
    }

    #[test]
    fn decode_args_empty_params_empty_bytes() {
        let abi = make_primitives_abi();
        let result = decode_args(&abi, "void_method", &[]).expect("decode should succeed");
        assert_eq!(result.to_json(), json!([]));
    }

    #[test]
    fn decode_args_empty_params_trailing_bytes_errors() {
        let abi = make_primitives_abi();
        let result = decode_args(&abi, "void_method", &[0x01]);
        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(matches!(err, DynamicCodecError::TrailingBytes { .. }));
    }

    #[test]
    fn decode_args_trailing_bytes_errors() {
        let abi = make_primitives_abi();
        let mut bytes = 42u64.to_le_bytes().to_vec();
        bytes.push(0xFF);
        let result = decode_args(&abi, "set_u64", &bytes);
        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(matches!(err, DynamicCodecError::TrailingBytes { .. }));
    }

    #[test]
    fn decode_args_method_not_found() {
        let abi = make_primitives_abi();
        let result = decode_args(&abi, "nonexistent", &[]);
        assert!(result.is_err());
    }

    #[test]
    fn decode_args_multi_param() {
        let abi = make_multi_param_abi();
        let mut bytes = Vec::new();
        // Borsh string: 4-byte LE length + UTF-8
        let name = "hello";
        bytes.extend_from_slice(&(name.len() as u32).to_le_bytes());
        bytes.extend_from_slice(name.as_bytes());
        // u64 LE
        bytes.extend_from_slice(&7u64.to_le_bytes());
        // bool
        bytes.push(1);

        let result = decode_args(&abi, "test_method", &bytes).expect("decode should succeed");
        assert_eq!(result.to_json(), json!(["hello", "7", true]));
    }
}
