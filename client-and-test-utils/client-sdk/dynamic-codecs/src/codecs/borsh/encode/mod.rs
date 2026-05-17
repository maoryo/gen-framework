//! Borsh encoder for dynamic values based on ABI type information.
//!
//! This module provides the `encode_args` function that converts JSON arguments
//! to Borsh-encoded bytes by parsing to `DynamicValue` and then serializing.

use crate::parse::parse_json_with_depth;
use borsh::BorshSerialize;
use gen_contract_metadata::abi::abi_v1::AbiContract;
use serde_json::Value as JsonValue;

use crate::codecs::borsh::BorshError;
use crate::config::EncodeConfig;
use crate::error::{DynamicCodecError, Result};
use crate::type_resolver::TypeResolver;

/// Encodes method arguments to Borsh bytes based on ABI metadata.
///
/// # Arguments
///
/// * `abi` - The contract ABI containing method signatures and type definitions
/// * `method_name` - The name of the method to encode arguments for
/// * `args` - JSON values for each parameter, in order
///
/// # Returns
///
/// Borsh-encoded bytes ready to send to the contract.
///
/// # Errors
///
/// Returns an error if the method is not found, argument count doesn't match,
/// JSON values don't match expected types, or encoding fails.
pub fn encode_args(abi: &AbiContract, method_name: &str, args: &[JsonValue]) -> Result<Vec<u8>> {
    encode_args_with_config(abi, method_name, args, &EncodeConfig::new())
}

/// Encodes method arguments with custom limits (e.g., recursion depth).
pub fn encode_args_with_config(
    abi: &AbiContract,
    method_name: &str,
    args: &[JsonValue],
    config: &EncodeConfig,
) -> Result<Vec<u8>> {
    let resolver = TypeResolver::new(abi);
    let method = resolver.find_method(method_name)?;

    if args.len() != method.params.len() {
        return Err(DynamicCodecError::ArgumentCountMismatch {
            method: method_name.to_string(),
            expected: method.params.len(),
            actual: args.len(),
        });
    }

    let mut buffer = Vec::new();
    for (param, arg) in method.params.iter().zip(args.iter()) {
        let resolved =
            resolver.resolve_method_type_tree(&param.r#type, config.max_recursion_depth())?;
        let value =
            parse_json_with_depth(arg, &resolved, &param.name, config.max_recursion_depth())?;
        value
            .serialize(&mut buffer)
            .map_err(|e| BorshError::Encode(e.to_string()))?;
    }
    Ok(buffer)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::{
        Player, Status, make_containers_abi, make_player_abi, make_primitives_abi, make_status_abi,
    };
    use serde_json::json;

    // =========================================================================
    // Primitive Tests - Compare against borsh::to_vec
    // =========================================================================

    #[test]
    fn encode_bool_matches_borsh() {
        let abi = make_primitives_abi();
        assert_eq!(
            encode_args(&abi, "set_bool", &[json!(true)]).unwrap(),
            borsh::to_vec(&true).unwrap()
        );
        assert_eq!(
            encode_args(&abi, "set_bool", &[json!(false)]).unwrap(),
            borsh::to_vec(&false).unwrap()
        );
    }

    #[test]
    fn encode_unsigned_integers_matches_borsh() {
        let abi = make_primitives_abi();
        assert_eq!(
            encode_args(&abi, "set_u8", &[json!(255u8)]).unwrap(),
            borsh::to_vec(&255u8).unwrap()
        );
        assert_eq!(
            encode_args(&abi, "set_u16", &[json!(65535u16)]).unwrap(),
            borsh::to_vec(&65535u16).unwrap()
        );
        assert_eq!(
            encode_args(&abi, "set_u32", &[json!(4294967295u32)]).unwrap(),
            borsh::to_vec(&4294967295u32).unwrap()
        );
        assert_eq!(
            encode_args(&abi, "set_u64", &[json!(12345678901234u64)]).unwrap(),
            borsh::to_vec(&12345678901234u64).unwrap()
        );
        assert_eq!(
            encode_args(&abi, "set_u64", &[json!("12345678901234")]).unwrap(),
            borsh::to_vec(&12345678901234u64).unwrap()
        );
        assert_eq!(
            encode_args(
                &abi,
                "set_u128",
                &[json!("340282366920938463463374607431768211455")]
            )
            .unwrap(),
            borsh::to_vec(&u128::MAX).unwrap()
        );
    }

    #[test]
    fn encode_signed_integers_matches_borsh() {
        let abi = make_primitives_abi();
        assert_eq!(
            encode_args(&abi, "set_i8", &[json!(-128i8)]).unwrap(),
            borsh::to_vec(&(-128i8)).unwrap()
        );
        assert_eq!(
            encode_args(&abi, "set_i16", &[json!(-32768i16)]).unwrap(),
            borsh::to_vec(&(-32768i16)).unwrap()
        );
        assert_eq!(
            encode_args(&abi, "set_i32", &[json!(-2147483648i32)]).unwrap(),
            borsh::to_vec(&(-2147483648i32)).unwrap()
        );
        assert_eq!(
            encode_args(&abi, "set_i64", &[json!(-9223372036854775808i64)]).unwrap(),
            borsh::to_vec(&(-9223372036854775808i64)).unwrap()
        );
        assert_eq!(
            encode_args(&abi, "set_i64", &[json!("-9223372036854775808")]).unwrap(),
            borsh::to_vec(&(-9223372036854775808i64)).unwrap()
        );
        assert_eq!(
            encode_args(
                &abi,
                "set_i128",
                &[json!("-170141183460469231731687303715884105728")]
            )
            .unwrap(),
            borsh::to_vec(&i128::MIN).unwrap()
        );
    }

    #[test]
    fn encode_string_matches_borsh() {
        let abi = make_primitives_abi();
        assert_eq!(
            encode_args(&abi, "set_string", &[json!("hello world")]).unwrap(),
            borsh::to_vec(&"hello world".to_string()).unwrap()
        );
        assert_eq!(
            encode_args(&abi, "set_string", &[json!("")]).unwrap(),
            borsh::to_vec(&String::new()).unwrap()
        );
        assert_eq!(
            encode_args(&abi, "set_string", &[json!("こんにちは🌍")]).unwrap(),
            borsh::to_vec(&"こんにちは🌍".to_string()).unwrap()
        );
    }

    // =========================================================================
    // Container Tests
    // =========================================================================

    #[test]
    fn encode_vector_matches_borsh() {
        let abi = make_containers_abi();
        assert_eq!(
            encode_args(&abi, "set_vector", &[json!([1, 2, 3, 4, 5])]).unwrap(),
            borsh::to_vec(&vec![1u32, 2u32, 3u32, 4u32, 5u32]).unwrap()
        );
        assert_eq!(
            encode_args(&abi, "set_vector", &[json!([])]).unwrap(),
            borsh::to_vec(&Vec::<u32>::new()).unwrap()
        );
    }

    #[test]
    fn encode_array_matches_borsh() {
        let abi = make_containers_abi();
        assert_eq!(
            encode_args(&abi, "set_array", &[json!([1, 2, 3, 4])]).unwrap(),
            borsh::to_vec(&[1u8, 2u8, 3u8, 4u8]).unwrap()
        );
    }

    #[test]
    fn encode_option_matches_borsh() {
        let abi = make_containers_abi();
        assert_eq!(
            encode_args(&abi, "set_option", &[json!(42u64)]).unwrap(),
            borsh::to_vec(&Some(42u64)).unwrap()
        );
        assert_eq!(
            encode_args(&abi, "set_option", &[json!(null)]).unwrap(),
            borsh::to_vec(&None::<u64>).unwrap()
        );
    }

    #[test]
    fn encode_tuple_matches_borsh() {
        let abi = make_containers_abi();
        assert_eq!(
            encode_args(&abi, "set_tuple", &[json!([42, "hello"])]).unwrap(),
            borsh::to_vec(&(42u32, "hello".to_string())).unwrap()
        );
    }

    // =========================================================================
    // Struct Tests
    // =========================================================================

    #[test]
    fn encode_struct_matches_borsh() {
        let abi = make_player_abi();
        let player = Player {
            name: "Alice".to_string(),
            score: 100,
        };
        let our_encoding = encode_args(
            &abi,
            "set_player",
            &[json!({"name": "Alice", "score": 100})],
        )
        .unwrap();
        let borsh_encoding = borsh::to_vec(&player).unwrap();
        assert_eq!(our_encoding, borsh_encoding);

        // Round-trip: deserialize our encoding back to Player
        let decoded: Player = borsh::from_slice(&our_encoding).unwrap();
        assert_eq!(decoded, player);
    }

    // =========================================================================
    // Enum Tests
    // =========================================================================

    #[test]
    fn encode_enum_unit_variant_matches_borsh() {
        let abi = make_status_abi();
        let our_encoding = encode_args(&abi, "set_status", &[json!("Active")]).unwrap();
        let borsh_encoding = borsh::to_vec(&Status::Active).unwrap();
        assert_eq!(our_encoding, borsh_encoding);

        let decoded: Status = borsh::from_slice(&our_encoding).unwrap();
        assert_eq!(decoded, Status::Active);
    }

    #[test]
    fn encode_enum_tuple_variant_matches_borsh() {
        let abi = make_status_abi();
        let our_encoding = encode_args(&abi, "set_status", &[json!({"WithData": [123]})]).unwrap();
        let borsh_encoding = borsh::to_vec(&Status::WithData(123)).unwrap();
        assert_eq!(our_encoding, borsh_encoding);

        let decoded: Status = borsh::from_slice(&our_encoding).unwrap();
        assert_eq!(decoded, Status::WithData(123));
    }

    // =========================================================================
    // Error Tests
    // =========================================================================

    #[test]
    fn encode_method_not_found() {
        let abi = make_primitives_abi();
        assert!(matches!(
            encode_args(&abi, "nonexistent", &[]),
            Err(DynamicCodecError::MethodNotFound(_))
        ));
    }

    #[test]
    fn encode_argument_count_mismatch() {
        let abi = make_primitives_abi();
        assert!(matches!(
            encode_args(&abi, "set_u64", &[]),
            Err(DynamicCodecError::ArgumentCountMismatch {
                expected: 1,
                actual: 0,
                ..
            })
        ));
    }

    #[test]
    fn encode_type_mismatch() {
        let abi = make_primitives_abi();
        assert!(matches!(
            encode_args(&abi, "set_u64", &[json!({"key": "value"})]),
            Err(DynamicCodecError::TypeMismatch {
                context,
                expected,
                actual
            }) if context == "value" && expected == "number" && actual == "object"
        ));
    }

    #[test]
    fn encode_array_length_mismatch() {
        let abi = make_containers_abi();
        assert!(matches!(
            encode_args(&abi, "set_array", &[json!([1, 2])]),
            Err(DynamicCodecError::ArrayLengthMismatch {
                expected: 4,
                actual: 2,
                ..
            })
        ));
    }

    #[test]
    fn encode_integer_overflow() {
        let abi = make_primitives_abi();
        assert!(matches!(
            encode_args(&abi, "set_u8", &[json!(256)]),
            Err(DynamicCodecError::IntegerOverflow { .. })
        ));
    }

    #[test]
    fn encode_invalid_enum_variant() {
        let abi = make_status_abi();
        assert!(matches!(
            encode_args(&abi, "set_status", &[json!("NonexistentVariant")]),
            Err(DynamicCodecError::InvalidEnumVariant { .. })
        ));
    }

    #[test]
    fn encode_recursion_depth_exceeded_with_config() {
        use crate::config::EncodeConfig;
        use gen_contract_metadata::abi::abi_v1::{
            AbiContract, AbiEncoding, AbiMethod, AbiMethodValueType, AbiParam, AbiStructDef,
            AbiStructField, AbiTypeDefinition, AbiValueType, ComponentTypeIndex,
        };
        use gen_contract_metadata::access_modifiers::AccessModifier;

        // Define a self-referential type to trigger the recursion limit quickly.
        let nested_type = AbiValueType::Struct(AbiStructDef {
            fields: vec![AbiStructField::new(
                "inner",
                AbiValueType::named("Nested"),
                vec![],
            )],
        });

        let abi = AbiContract::builder()
            .contract_name("test".into())
            .encoding(AbiEncoding::Borsh)
            .module_name("default".into())
            .component_type_index(ComponentTypeIndex::new(0))
            .methods(vec![
                AbiMethod::builder()
                    .name("set_nested".into())
                    .access_modifier(AccessModifier::Public)
                    .params(vec![AbiParam::new(
                        "nested",
                        AbiMethodValueType::named("Nested"),
                    )])
                    .returns(vec![])
                    .is_async(false)
                    .build()
                    .expect("valid method"),
            ])
            .types(vec![
                AbiTypeDefinition::builder()
                    .name("Nested".into())
                    .docs(vec![])
                    .def(nested_type)
                    .build(),
            ])
            .build();

        let config = EncodeConfig::with_limits(std::num::NonZeroU32::new(2).unwrap());
        let result =
            encode_args_with_config(&abi, "set_nested", &[json!({"inner": null})], &config);

        assert!(matches!(
            result,
            Err(DynamicCodecError::RecursionDepthExceeded { .. })
        ));
    }
}
