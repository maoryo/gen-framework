//! Borsh decoder for DynamicValue based on ABI type information.
//!
//! This module provides the `decode_result` function that converts Borsh-encoded bytes
//! back to `DynamicValue` by walking the ABI type tree.
//!
//! Uses `BorshDeserialize` for primitive types to ensure compatibility with the Borsh
//! wire format.

use borsh::BorshDeserialize;
use gen_contract_metadata::abi::abi_v1::{AbiContract, PrimitiveType};
use vm_primitives::gvm::GvmComponentId;

use crate::codecs::borsh::BorshError;
use crate::config::DecodeConfig;
use crate::error::{DynamicCodecError, Result};
use crate::type_resolver::{
    ResolvedEnumFields, ResolvedEnumVariant, ResolvedStructField, ResolvedTypeTree, TypeResolver,
};
use crate::value::{DynamicValue, EnumFields};

use gen_system_types::SystemType;

// =============================================================================
// Public API
// =============================================================================

/// Decodes Borsh bytes to a DynamicValue based on method parameter types.
///
/// # Arguments
///
/// * `abi` - The contract ABI containing method signatures and type definitions
/// * `method_name` - The name of the method whose arguments are being decoded
/// * `bytes` - Borsh-encoded method arguments
///
/// # Returns
///
/// A `DynamicValue` representing the decoded arguments. For methods with
/// multiple parameters, returns a `DynamicValue::Tuple`. For a single
/// parameter, returns the value directly. For zero parameters, returns
/// an empty tuple.
///
/// # Errors
///
/// Returns an error if the method is not found, bytes are malformed,
/// or decoding fails.
pub fn decode_args(abi: &AbiContract, method_name: &str, bytes: &[u8]) -> Result<DynamicValue> {
    decode_args_with_config(abi, method_name, bytes, &DecodeConfig::default())
}

/// Decodes Borsh-encoded method arguments with custom decoding limits.
///
/// # Arguments
///
/// * `abi` - The contract ABI containing method signatures and type definitions.
/// * `method_name` - The method whose arguments are being decoded.
/// * `bytes` - Borsh-encoded method-argument payload.
/// * `config` - Decoding configuration (recursion and size limits).
///
/// # Returns
///
/// Decoded arguments as `DynamicValue` (single value for one param, tuple for multiple/zero params).
///
/// # Errors
///
/// Returns an error if method lookup fails, decoding fails, or trailing bytes remain.
pub fn decode_args_with_config(
    abi: &AbiContract,
    method_name: &str,
    bytes: &[u8],
    config: &DecodeConfig,
) -> Result<DynamicValue> {
    let resolver = TypeResolver::new(abi);
    let method = resolver.find_method(method_name)?;

    if method.params.is_empty() {
        if !bytes.is_empty() {
            return Err(DynamicCodecError::TrailingBytes {
                total: bytes.len(),
                remaining: bytes.len(),
            });
        }
        return Ok(DynamicValue::Tuple(vec![]));
    }

    let mut cursor = bytes;

    let result = if method.params.len() == 1 {
        let resolved = resolver
            .resolve_method_type_tree(&method.params[0].r#type, config.max_recursion_depth())?;
        decode_value(&resolved, &method.params[0].name, &mut cursor, config, 0)?
    } else {
        let mut values = Vec::with_capacity(method.params.len());
        for param in &method.params {
            let resolved =
                resolver.resolve_method_type_tree(&param.r#type, config.max_recursion_depth())?;
            values.push(decode_value(
                &resolved,
                &param.name,
                &mut cursor,
                config,
                0,
            )?);
        }
        DynamicValue::Tuple(values)
    };

    if !cursor.is_empty() {
        return Err(DynamicCodecError::TrailingBytes {
            total: bytes.len(),
            remaining: cursor.len(),
        });
    }

    Ok(result)
}

pub fn decode_result(abi: &AbiContract, method_name: &str, bytes: &[u8]) -> Result<DynamicValue> {
    decode_result_with_config(abi, method_name, bytes, &DecodeConfig::default())
}

/// Decodes Borsh bytes to a DynamicValue with custom configuration.
///
/// # Arguments
///
/// * `abi` - The contract ABI containing method signatures and type definitions
/// * `method_name` - The name of the method whose return value we're decoding
/// * `bytes` - Borsh-encoded bytes from the contract response
/// * `config` - Configuration for decoding limits
///
/// # Returns
///
/// A `DynamicValue` representing the decoded result.
///
/// # Errors
///
/// Returns an error if the method is not found, bytes are malformed,
/// or decoding fails.
pub fn decode_result_with_config(
    abi: &AbiContract,
    method_name: &str,
    bytes: &[u8],
    config: &DecodeConfig,
) -> Result<DynamicValue> {
    let resolver = TypeResolver::new(abi);
    let method = resolver.find_method(method_name)?;

    if method.returns.is_empty() {
        return Ok(DynamicValue::Tuple(vec![]));
    }

    let mut cursor = bytes;

    let result = if method.returns.len() == 1 {
        let resolved = resolver
            .resolve_method_type_tree(&method.returns[0].r#type, config.max_recursion_depth())?;
        decode_value(&resolved, &method.returns[0].name, &mut cursor, config, 0)?
    } else {
        let mut values = Vec::with_capacity(method.returns.len());
        for ret in &method.returns {
            let resolved =
                resolver.resolve_method_type_tree(&ret.r#type, config.max_recursion_depth())?;
            values.push(decode_value(&resolved, &ret.name, &mut cursor, config, 0)?);
        }
        DynamicValue::Tuple(values)
    };

    // Verify all bytes were consumed
    if !cursor.is_empty() {
        return Err(DynamicCodecError::TrailingBytes {
            total: bytes.len(),
            remaining: cursor.len(),
        });
    }

    Ok(result)
}

/// Decodes Borsh bytes to a DynamicValue based on event type definition.
///
/// # Arguments
///
/// * `abi` - The contract ABI containing event type definitions
/// * `event_name` - The name of the event type we're decoding
/// * `bytes` - Borsh-encoded bytes from the event payload
/// * `config` - Configuration for decoding limits
///
/// # Returns
///
/// A `DynamicValue` representing the decoded event data.
///
/// # Errors
///
/// Returns an error if the event type is not found, bytes are malformed,
/// or decoding fails.
pub fn decode_event_with_config(
    abi: &AbiContract,
    event_name: &str,
    bytes: &[u8],
    config: &DecodeConfig,
) -> Result<DynamicValue> {
    let resolver = TypeResolver::new(abi);

    // Find the event type in the ABI's events array
    let event_def = resolver.find_event(event_name)?;

    // Resolve the event type definition to a type tree
    let resolved =
        resolver.resolve_type_definition_tree(&event_def.def, config.max_recursion_depth())?;

    let mut cursor = bytes;
    let result = decode_value(&resolved, event_name, &mut cursor, config, 0)?;

    // Verify all bytes were consumed
    if !cursor.is_empty() {
        return Err(DynamicCodecError::TrailingBytes {
            total: bytes.len(),
            remaining: cursor.len(),
        });
    }

    Ok(result)
}

// =============================================================================
// Core Decoding Logic
// =============================================================================

/// Decodes a single value from the byte stream based on its resolved type.
fn decode_value(
    resolved: &ResolvedTypeTree,
    context: &str,
    cursor: &mut &[u8],
    config: &DecodeConfig,
    depth: u32,
) -> Result<DynamicValue> {
    // Check recursion depth
    if depth >= config.max_recursion_depth() {
        return Err(DynamicCodecError::RecursionDepthExceeded {
            context: context.to_string(),
            depth,
            max: config.max_recursion_depth(),
        });
    }

    let next_depth = depth.saturating_add(1);

    match resolved {
        ResolvedTypeTree::Primitive(prim) => decode_primitive(*prim, context, cursor, config),
        ResolvedTypeTree::Array { inner, length } => {
            decode_array(inner, *length, context, cursor, config, next_depth)
        }
        ResolvedTypeTree::Vector(inner) => {
            decode_vector(inner, context, cursor, config, next_depth)
        }
        ResolvedTypeTree::Tuple(elements) => {
            decode_tuple(elements, context, cursor, config, next_depth)
        }
        ResolvedTypeTree::Option(inner) => {
            decode_option(inner, context, cursor, config, next_depth)
        }
        ResolvedTypeTree::Map { key, value } => {
            decode_map(key, value, context, cursor, config, next_depth)
        }
        ResolvedTypeTree::Set(inner) => decode_set(inner, context, cursor, config, next_depth),
        ResolvedTypeTree::Struct { type_name, fields } => {
            decode_struct(type_name, fields, context, cursor, config, next_depth)
        }
        ResolvedTypeTree::Enum {
            type_name,
            variants,
        } => decode_enum(type_name, variants, context, cursor, config, next_depth),
        ResolvedTypeTree::StringParsable {
            system_type,
            type_name,
        } => decode_string_parsable(system_type, type_name, context, cursor),
    }
}

// =============================================================================
// Primitive Decoding - Uses BorshDeserialize for compatibility
// =============================================================================

fn decode_primitive(
    prim: PrimitiveType,
    ctx: &str,
    cursor: &mut &[u8],
    config: &DecodeConfig,
) -> Result<DynamicValue> {
    match prim {
        PrimitiveType::Bool => Ok(DynamicValue::Bool(deserialize::<bool>(ctx, cursor)?)),
        PrimitiveType::U8 => Ok(DynamicValue::U8(deserialize::<u8>(ctx, cursor)?)),
        PrimitiveType::U16 => Ok(DynamicValue::U16(deserialize::<u16>(ctx, cursor)?)),
        PrimitiveType::U32 => Ok(DynamicValue::U32(deserialize::<u32>(ctx, cursor)?)),
        PrimitiveType::U64 => Ok(DynamicValue::U64(deserialize::<u64>(ctx, cursor)?)),
        PrimitiveType::U128 => Ok(DynamicValue::U128(deserialize::<u128>(ctx, cursor)?)),
        PrimitiveType::I8 => Ok(DynamicValue::I8(deserialize::<i8>(ctx, cursor)?)),
        PrimitiveType::I16 => Ok(DynamicValue::I16(deserialize::<i16>(ctx, cursor)?)),
        PrimitiveType::I32 => Ok(DynamicValue::I32(deserialize::<i32>(ctx, cursor)?)),
        PrimitiveType::I64 => Ok(DynamicValue::I64(deserialize::<i64>(ctx, cursor)?)),
        PrimitiveType::I128 => Ok(DynamicValue::I128(deserialize::<i128>(ctx, cursor)?)),
        PrimitiveType::String => Ok(DynamicValue::String(deserialize_string(
            ctx, cursor, config,
        )?)),
    }
}

// =============================================================================
// Container Decoding (Array, Vector, Tuple, Option)
// =============================================================================

fn decode_array(
    inner: &ResolvedTypeTree,
    length: u32,
    ctx: &str,
    cursor: &mut &[u8],
    config: &DecodeConfig,
    depth: u32,
) -> Result<DynamicValue> {
    let mut elements = Vec::with_capacity(length as usize);
    for i in 0..length {
        let elem_ctx = format!("{ctx}[{i}]");
        elements.push(decode_value(inner, &elem_ctx, cursor, config, depth)?);
    }
    Ok(DynamicValue::Array(elements))
}

fn decode_vector(
    inner: &ResolvedTypeTree,
    ctx: &str,
    cursor: &mut &[u8],
    config: &DecodeConfig,
    depth: u32,
) -> Result<DynamicValue> {
    // Use BorshDeserialize for the length prefix (u32)
    let len = deserialize::<u32>(ctx, cursor)?;

    // Check vector length limit
    if len > config.max_vector_length() {
        return Err(DynamicCodecError::VectorTooLarge {
            context: ctx.to_string(),
            requested: len,
            max: config.max_vector_length(),
        });
    }

    let len_usize = len as usize;
    let mut elements = Vec::with_capacity(len_usize);
    for i in 0..len_usize {
        let elem_ctx = format!("{ctx}[{i}]");
        elements.push(decode_value(inner, &elem_ctx, cursor, config, depth)?);
    }
    Ok(DynamicValue::Vector(elements))
}

fn decode_tuple(
    elements: &[ResolvedTypeTree],
    ctx: &str,
    cursor: &mut &[u8],
    config: &DecodeConfig,
    depth: u32,
) -> Result<DynamicValue> {
    let mut values = Vec::with_capacity(elements.len());
    for (i, elem_type) in elements.iter().enumerate() {
        let elem_ctx = format!("{ctx}.{i}");
        values.push(decode_value(elem_type, &elem_ctx, cursor, config, depth)?);
    }
    Ok(DynamicValue::Tuple(values))
}

fn decode_option(
    inner: &ResolvedTypeTree,
    ctx: &str,
    cursor: &mut &[u8],
    config: &DecodeConfig,
    depth: u32,
) -> Result<DynamicValue> {
    // Use BorshDeserialize for the tag byte (u8)
    let tag = deserialize::<u8>(ctx, cursor)?;
    match tag {
        0 => Ok(DynamicValue::Option(None)),
        1 => {
            let value = decode_value(inner, ctx, cursor, config, depth)?;
            Ok(DynamicValue::Option(Some(Box::new(value))))
        }
        _ => Err(BorshError::Decode(format!("invalid option tag {tag} at {ctx}")).into()),
    }
}

/// Decode a Map from Borsh bytes.
///
/// Maps are decoded in the order they appear in the bytes. The contract side
/// serializes HashMap/HashSet sorted by key, while IndexMap preserves insertion order.
/// For encoding, see `DynamicValue::serialize` in `value.rs` which sorts for canonical encoding.
fn decode_map(
    key_type: &ResolvedTypeTree,
    value_type: &ResolvedTypeTree,
    ctx: &str,
    cursor: &mut &[u8],
    config: &DecodeConfig,
    depth: u32,
) -> Result<DynamicValue> {
    // Use BorshDeserialize for the length prefix (u32)
    let len = deserialize::<u32>(ctx, cursor)?;

    // Check map length limit (use same limit as vectors)
    if len > config.max_vector_length() {
        return Err(DynamicCodecError::VectorTooLarge {
            context: ctx.to_string(),
            requested: len,
            max: config.max_vector_length(),
        });
    }

    let len_usize = len as usize;
    let mut entries = Vec::with_capacity(len_usize);
    for i in 0..len_usize {
        let key_ctx = format!("{ctx}[{i}].key");
        let value_ctx = format!("{ctx}[{i}].value");
        let key = decode_value(key_type, &key_ctx, cursor, config, depth)?;
        let value = decode_value(value_type, &value_ctx, cursor, config, depth)?;
        entries.push((key, value));
    }
    Ok(DynamicValue::Map(entries))
}

/// Decode a Set from Borsh bytes.
///
/// Note: The decoding logic is similar to vector but intentionally separate because:
/// 1. Returns `DynamicValue::Set` (different semantic meaning - unique elements)
/// 2. Encoding uses sorted order per Borsh canonical spec (see `value.rs`)
/// 3. Parsing validates uniqueness (see `parse.rs`)
fn decode_set(
    inner: &ResolvedTypeTree,
    ctx: &str,
    cursor: &mut &[u8],
    config: &DecodeConfig,
    depth: u32,
) -> Result<DynamicValue> {
    // Use BorshDeserialize for the length prefix (u32)
    let len = deserialize::<u32>(ctx, cursor)?;

    // Check set length limit (use same limit as vectors)
    if len > config.max_vector_length() {
        return Err(DynamicCodecError::VectorTooLarge {
            context: ctx.to_string(),
            requested: len,
            max: config.max_vector_length(),
        });
    }

    let len_usize = len as usize;
    let mut elements = Vec::with_capacity(len_usize);
    for i in 0..len_usize {
        let elem_ctx = format!("{ctx}[{i}]");
        elements.push(decode_value(inner, &elem_ctx, cursor, config, depth)?);
    }
    Ok(DynamicValue::Set(elements))
}

// =============================================================================
// Struct Decoding
// =============================================================================

fn decode_struct(
    type_name: &str,
    fields: &[ResolvedStructField],
    ctx: &str,
    cursor: &mut &[u8],
    config: &DecodeConfig,
    depth: u32,
) -> Result<DynamicValue> {
    let mut decoded_fields = Vec::with_capacity(fields.len());
    for field in fields {
        let field_name = field.name.to_string();
        let field_ctx = format!("{ctx}.{field_name}");
        let value = decode_value(&field.r#type, &field_ctx, cursor, config, depth)?;
        decoded_fields.push((field_name, value));
    }
    Ok(DynamicValue::Struct {
        type_name: type_name.to_string(),
        fields: decoded_fields,
    })
}

// =============================================================================
// Enum Decoding
// =============================================================================

fn decode_enum(
    type_name: &str,
    variants: &[ResolvedEnumVariant],
    ctx: &str,
    cursor: &mut &[u8],
    config: &DecodeConfig,
    depth: u32,
) -> Result<DynamicValue> {
    // Use BorshDeserialize for the variant index (u8)
    let variant_index = deserialize::<u8>(ctx, cursor)?;

    if variant_index as usize >= variants.len() {
        return Err(DynamicCodecError::EnumVariantIndexOutOfRange {
            type_name: type_name.to_string(),
            index: variant_index as usize,
            max: variants.len(),
        });
    }

    let variant = &variants[variant_index as usize];
    let variant_name = variant.name.to_string();

    let fields = match &variant.fields {
        ResolvedEnumFields::Unit => EnumFields::Unit,
        ResolvedEnumFields::Tuple(types) => {
            decode_enum_tuple_fields(types, &variant_name, ctx, cursor, config, depth)?
        }
        ResolvedEnumFields::Named(named_fields) => {
            decode_enum_named_fields(named_fields, &variant_name, ctx, cursor, config, depth)?
        }
    };

    Ok(DynamicValue::Enum {
        type_name: type_name.to_string(),
        variant: variant_name,
        variant_index,
        fields,
    })
}

fn decode_enum_tuple_fields(
    types: &[ResolvedTypeTree],
    variant_name: &str,
    ctx: &str,
    cursor: &mut &[u8],
    config: &DecodeConfig,
    depth: u32,
) -> Result<EnumFields> {
    let mut values = Vec::with_capacity(types.len());
    for (i, field_type) in types.iter().enumerate() {
        let field_ctx = format!("{ctx}::{variant_name}.{i}");
        values.push(decode_value(field_type, &field_ctx, cursor, config, depth)?);
    }
    Ok(EnumFields::Tuple(values))
}

fn decode_enum_named_fields(
    named_fields: &[ResolvedStructField],
    variant_name: &str,
    ctx: &str,
    cursor: &mut &[u8],
    config: &DecodeConfig,
    depth: u32,
) -> Result<EnumFields> {
    let mut decoded = Vec::with_capacity(named_fields.len());
    for field in named_fields {
        let field_name = field.name.to_string();
        let field_ctx = format!("{ctx}::{variant_name}.{field_name}");
        let value = decode_value(&field.r#type, &field_ctx, cursor, config, depth)?;
        decoded.push((field_name, value));
    }
    Ok(EnumFields::Named(decoded))
}

// =============================================================================
// String-Parsable System Types
// =============================================================================

/// Decodes a string-parsable system type from Borsh bytes.
///
/// Decodes bytes using dedicated system-type logic and formats into a human-readable string.
fn decode_string_parsable(
    system_type: &SystemType,
    type_name: &str,
    context: &str,
    cursor: &mut &[u8],
) -> Result<DynamicValue> {
    // Decode once for display, but keep the exact original consumed bytes as payload.
    // This avoids redundant encode/decode while preserving wire-accurate raw bytes.
    let before = *cursor;
    let display = match system_type {
        SystemType::GvmComponentId => {
            let value = deserialize::<GvmComponentId>(context, cursor)?;
            value.to_string()
        }
        _ => {
            return Err(DynamicCodecError::from(BorshError::Decode(format!(
                "string parsing not supported for {} at {context}",
                system_type.name()
            ))));
        }
    };
    let consumed = before.len().saturating_sub(cursor.len());
    let raw_bytes = before[..consumed].to_vec();

    Ok(DynamicValue::OpaqueBytes {
        type_name: type_name.to_string(),
        display,
        bytes: raw_bytes,
    })
}

// =============================================================================
// BorshDeserialize Helper
// =============================================================================

/// Deserializes a value using BorshDeserialize, with context for error messages.
///
/// For fixed-size primitive types, checks remaining bytes before deserializing.
/// For variable-size types, the caller should validate length prefixes separately.
fn deserialize<T: BorshDeserialize>(ctx: &str, cursor: &mut &[u8]) -> Result<T> {
    // For fixed-size primitive types (bool, integers), check if we have enough bytes.
    // All primitives are <= 16 bytes (u128/i128 are the largest at 16 bytes).
    // For Borsh, size_of::<T>() equals the wire format size for primitive types.
    let min_size = size_of::<T>();
    if min_size <= 16 && cursor.len() < min_size {
        return Err(DynamicCodecError::UnexpectedEndOfInput {
            context: ctx.to_string(),
        });
    }

    T::deserialize_reader(cursor)
        .map_err(|e| DynamicCodecError::from(BorshError::Decode(format!("{e} at {ctx}"))))
}

/// Deserializes a String with length validation.
///
/// We handle strings manually instead of `BorshDeserialize` because the
/// standard impl trusts the length prefix and will allocate that much memory
/// without applying any upper bound. By parsing the prefix ourselves we can
/// enforce `DecodeConfig` limits before allocation and produce clearer
/// context-aware errors.
fn deserialize_string(ctx: &str, cursor: &mut &[u8], config: &DecodeConfig) -> Result<String> {
    // Read the length prefix (u32)
    if cursor.len() < 4 {
        return Err(DynamicCodecError::UnexpectedEndOfInput {
            context: ctx.to_string(),
        });
    }

    // Read length prefix
    let len = u32::from_le_bytes([cursor[0], cursor[1], cursor[2], cursor[3]]);

    // Check string length limit
    if len > config.max_string_length() {
        return Err(DynamicCodecError::StringTooLong {
            context: ctx.to_string(),
            length: len,
            max: config.max_string_length(),
        });
    }

    let len_usize = len as usize;

    // Advance past the length prefix
    *cursor = &cursor[4..];

    // Check if we have enough bytes for the string
    if cursor.len() < len_usize {
        return Err(DynamicCodecError::UnexpectedEndOfInput {
            context: ctx.to_string(),
        });
    }

    // Extract the string bytes and advance the cursor
    let string_bytes = &cursor[..len_usize];
    *cursor = &cursor[len_usize..];

    // Convert to String, validating UTF-8
    String::from_utf8(string_bytes.to_vec())
        .map_err(|e| BorshError::Decode(format!("invalid UTF-8 string at {ctx}: {e}")).into())
}

// =============================================================================
// Tests
// =============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        BorshCodec, Codec, EncodeConfig,
        test_util::{
            Player, Status, make_containers_abi, make_player_abi, make_primitives_abi,
            make_status_abi,
        },
    };
    use gen_contract_metadata::abi::abi_v1::AbiEncoding;

    // =========================================================================
    // Primitive Decoding Tests
    // =========================================================================

    #[test]
    fn decode_bool() {
        let abi = make_primitives_abi();
        let bytes_true = borsh::to_vec(&true).unwrap();
        let bytes_false = borsh::to_vec(&false).unwrap();

        assert_eq!(
            decode_result(&abi, "get_bool", &bytes_true).unwrap(),
            DynamicValue::Bool(true)
        );
        assert_eq!(
            decode_result(&abi, "get_bool", &bytes_false).unwrap(),
            DynamicValue::Bool(false)
        );
    }

    #[test]
    fn decode_unsigned_integers() {
        let abi = make_primitives_abi();

        assert_eq!(
            decode_result(&abi, "get_u8", &borsh::to_vec(&255u8).unwrap()).unwrap(),
            DynamicValue::U8(255)
        );
        assert_eq!(
            decode_result(&abi, "get_u16", &borsh::to_vec(&65535u16).unwrap()).unwrap(),
            DynamicValue::U16(65535)
        );
        assert_eq!(
            decode_result(&abi, "get_u32", &borsh::to_vec(&4294967295u32).unwrap()).unwrap(),
            DynamicValue::U32(4294967295)
        );
        assert_eq!(
            decode_result(&abi, "get_u64", &borsh::to_vec(&12345678901234u64).unwrap()).unwrap(),
            DynamicValue::U64(12345678901234)
        );
        assert_eq!(
            decode_result(&abi, "get_u128", &borsh::to_vec(&u128::MAX).unwrap()).unwrap(),
            DynamicValue::U128(u128::MAX)
        );
    }

    #[test]
    fn decode_signed_integers() {
        let abi = make_primitives_abi();

        assert_eq!(
            decode_result(&abi, "get_i8", &borsh::to_vec(&(-128i8)).unwrap()).unwrap(),
            DynamicValue::I8(-128)
        );
        assert_eq!(
            decode_result(&abi, "get_i16", &borsh::to_vec(&(-32768i16)).unwrap()).unwrap(),
            DynamicValue::I16(-32768)
        );
        assert_eq!(
            decode_result(&abi, "get_i32", &borsh::to_vec(&(-2147483648i32)).unwrap()).unwrap(),
            DynamicValue::I32(-2147483648)
        );
        assert_eq!(
            decode_result(
                &abi,
                "get_i64",
                &borsh::to_vec(&(-9223372036854775808i64)).unwrap()
            )
            .unwrap(),
            DynamicValue::I64(-9223372036854775808)
        );
        assert_eq!(
            decode_result(&abi, "get_i128", &borsh::to_vec(&i128::MIN).unwrap()).unwrap(),
            DynamicValue::I128(i128::MIN)
        );
    }

    #[test]
    fn decode_string() {
        let abi = make_primitives_abi();

        assert_eq!(
            decode_result(
                &abi,
                "get_string",
                &borsh::to_vec(&"hello world".to_string()).unwrap()
            )
            .unwrap(),
            DynamicValue::String("hello world".to_string())
        );
        assert_eq!(
            decode_result(&abi, "get_string", &borsh::to_vec(&String::new()).unwrap()).unwrap(),
            DynamicValue::String(String::new())
        );
        assert_eq!(
            decode_result(
                &abi,
                "get_string",
                &borsh::to_vec(&"こんにちは🌍".to_string()).unwrap()
            )
            .unwrap(),
            DynamicValue::String("こんにちは🌍".to_string())
        );
    }

    #[test]
    fn decode_void_method() {
        let abi = make_primitives_abi();
        assert_eq!(
            decode_result(&abi, "void_method", &[]).unwrap(),
            DynamicValue::Tuple(vec![])
        );
    }

    // =========================================================================
    // Container Decoding Tests
    // =========================================================================

    #[test]
    fn decode_vector() {
        let abi = make_containers_abi();
        let bytes = borsh::to_vec(&vec![1u32, 2u32, 3u32, 4u32, 5u32]).unwrap();
        let result = decode_result(&abi, "get_vector", &bytes).unwrap();

        assert_eq!(
            result,
            DynamicValue::Vector(vec![
                DynamicValue::U32(1),
                DynamicValue::U32(2),
                DynamicValue::U32(3),
                DynamicValue::U32(4),
                DynamicValue::U32(5),
            ])
        );
    }

    #[test]
    fn decode_empty_vector() {
        let abi = make_containers_abi();
        let bytes = borsh::to_vec(&Vec::<u32>::new()).unwrap();
        let result = decode_result(&abi, "get_vector", &bytes).unwrap();

        assert_eq!(result, DynamicValue::Vector(vec![]));
    }

    #[test]
    fn decode_array() {
        let abi = make_containers_abi();
        let bytes = borsh::to_vec(&[1u8, 2u8, 3u8, 4u8]).unwrap();
        let result = decode_result(&abi, "get_array", &bytes).unwrap();

        assert_eq!(
            result,
            DynamicValue::Array(vec![
                DynamicValue::U8(1),
                DynamicValue::U8(2),
                DynamicValue::U8(3),
                DynamicValue::U8(4),
            ])
        );
    }

    #[test]
    fn decode_option_some() {
        let abi = make_containers_abi();
        let bytes = borsh::to_vec(&Some(42u64)).unwrap();
        let result = decode_result(&abi, "get_option", &bytes).unwrap();

        assert_eq!(
            result,
            DynamicValue::Option(Some(Box::new(DynamicValue::U64(42))))
        );
    }

    #[test]
    fn decode_option_none() {
        let abi = make_containers_abi();
        let bytes = borsh::to_vec(&None::<u64>).unwrap();
        let result = decode_result(&abi, "get_option", &bytes).unwrap();

        assert_eq!(result, DynamicValue::Option(None));
    }

    #[test]
    fn decode_tuple() {
        let abi = make_containers_abi();
        let bytes = borsh::to_vec(&(42u32, "hello".to_string())).unwrap();
        let result = decode_result(&abi, "get_tuple", &bytes).unwrap();

        assert_eq!(
            result,
            DynamicValue::Tuple(vec![
                DynamicValue::U32(42),
                DynamicValue::String("hello".to_string()),
            ])
        );
    }

    // =========================================================================
    // Struct Decoding Tests
    // =========================================================================

    #[test]
    fn decode_struct() {
        let abi = make_player_abi();
        let player = Player {
            name: "Alice".to_string(),
            score: 100,
        };
        let bytes = borsh::to_vec(&player).unwrap();
        let result = decode_result(&abi, "get_player", &bytes).unwrap();

        match result {
            DynamicValue::Struct { type_name, fields } => {
                // type_name should be the actual ABI type name, not the error context path
                assert_eq!(type_name, "Player");
                assert_eq!(fields.len(), 2);
                assert_eq!(
                    fields[0],
                    (
                        "name".to_string(),
                        DynamicValue::String("Alice".to_string())
                    )
                );
                assert_eq!(fields[1], ("score".to_string(), DynamicValue::U64(100)));
            }
            _ => panic!("expected Struct"),
        }
    }

    // =========================================================================
    // Enum Decoding Tests
    // =========================================================================

    #[test]
    fn decode_enum_unit_variant() {
        let abi = make_status_abi();
        let bytes = borsh::to_vec(&Status::Active).unwrap();
        let result = decode_result(&abi, "get_status", &bytes).unwrap();

        match result {
            DynamicValue::Enum {
                variant,
                variant_index,
                fields,
                ..
            } => {
                assert_eq!(variant, "Active");
                assert_eq!(variant_index, 0);
                assert_eq!(fields, EnumFields::Unit);
            }
            _ => panic!("expected Enum"),
        }
    }

    #[test]
    fn decode_enum_tuple_variant() {
        let abi = make_status_abi();
        let bytes = borsh::to_vec(&Status::WithData(123)).unwrap();
        let result = decode_result(&abi, "get_status", &bytes).unwrap();

        match result {
            DynamicValue::Enum {
                variant,
                variant_index,
                fields,
                ..
            } => {
                assert_eq!(variant, "WithData");
                assert_eq!(variant_index, 2);
                assert_eq!(fields, EnumFields::Tuple(vec![DynamicValue::U64(123)]));
            }
            _ => panic!("expected Enum"),
        }
    }

    // =========================================================================
    // Round-Trip Tests
    // =========================================================================

    #[test]
    fn roundtrip_struct() {
        use serde_json::json;

        let abi = make_player_abi();

        let input = json!({"name": "Bob", "score": "42"});
        let encoded = BorshCodec
            .encode_args(
                &abi,
                "set_player",
                std::slice::from_ref(&input),
                &EncodeConfig::new(),
            )
            .unwrap();
        let decoded = decode_result(&abi, "get_player", &encoded).unwrap();
        let output = decoded.to_json();

        assert_eq!(input, output);
    }

    #[test]
    fn roundtrip_enum() {
        use serde_json::json;

        let abi = make_status_abi();

        // Test unit variant
        let unit_input = json!("Active");
        let unit_encoded = BorshCodec
            .encode_args(
                &abi,
                "set_status",
                std::slice::from_ref(&unit_input),
                &EncodeConfig::new(),
            )
            .unwrap();
        let unit_decoded = decode_result(&abi, "get_status", &unit_encoded).unwrap();
        assert_eq!(unit_input, unit_decoded.to_json());

        // Test tuple variant
        let tuple_input = json!({"WithData": ["999"]});
        let tuple_encoded = BorshCodec
            .encode_args(
                &abi,
                "set_status",
                std::slice::from_ref(&tuple_input),
                &EncodeConfig::new(),
            )
            .unwrap();
        let tuple_decoded = decode_result(&abi, "get_status", &tuple_encoded).unwrap();
        assert_eq!(tuple_input, tuple_decoded.to_json());
    }

    // =========================================================================
    // Error Tests
    // =========================================================================

    #[test]
    fn decode_method_not_found() {
        let abi = make_primitives_abi();
        assert!(matches!(
            decode_result(&abi, "nonexistent", &[]),
            Err(DynamicCodecError::MethodNotFound(_))
        ));
    }

    #[test]
    fn decode_unexpected_end_of_input() {
        let abi = make_primitives_abi();

        // Empty bytes when expecting u64
        assert!(matches!(
            decode_result(&abi, "get_u64", &[]),
            Err(DynamicCodecError::UnexpectedEndOfInput { .. })
        ));

        // Truncated data: serialize a u32 (4 bytes) but try to decode as u64 (8 bytes)
        let truncated = borsh::to_vec(&42u32).unwrap();
        assert!(matches!(
            decode_result(&abi, "get_u64", &truncated),
            Err(DynamicCodecError::UnexpectedEndOfInput { .. })
        ));
    }

    #[test]
    fn decode_invalid_bool() {
        let abi = make_primitives_abi();
        // Bool should be 0 or 1 - use borsh to serialize an invalid tag value (2)
        let invalid_bool = borsh::to_vec(&2u8).unwrap();
        assert!(matches!(
            decode_result(&abi, "get_bool", &invalid_bool),
            Err(DynamicCodecError::Codec {
                encoding: AbiEncoding::Borsh,
                ..
            })
        ));
    }

    #[test]
    fn decode_invalid_option_tag() {
        let abi = make_containers_abi();
        // Option tag should be 0 or 1 - use borsh to serialize an invalid tag value (2)
        let invalid_tag = borsh::to_vec(&2u8).unwrap();
        assert!(matches!(
            decode_result(&abi, "get_option", &invalid_tag),
            Err(DynamicCodecError::Codec {
                encoding: AbiEncoding::Borsh,
                ..
            })
        ));
    }

    #[test]
    fn decode_enum_variant_out_of_range() {
        let abi = make_status_abi();
        // Variant index 99 is out of range (only 3 variants: 0, 1, 2)
        // Use borsh to serialize the invalid variant index
        let invalid_variant = borsh::to_vec(&99u8).unwrap();
        assert!(matches!(
            decode_result(&abi, "get_status", &invalid_variant),
            Err(DynamicCodecError::EnumVariantIndexOutOfRange { .. })
        ));
    }

    #[test]
    fn decode_trailing_bytes_error() {
        let abi = make_primitives_abi();
        // Encode a u64 but add extra bytes at the end
        let mut bytes = borsh::to_vec(&42u64).unwrap();
        bytes.extend_from_slice(&[0xDE, 0xAD, 0xBE, 0xEF]); // 4 extra bytes

        let result = decode_result(&abi, "get_u64", &bytes);
        assert!(matches!(
            result,
            Err(DynamicCodecError::TrailingBytes {
                total: 12,
                remaining: 4
            })
        ));
    }

    // =========================================================================
    // Security Tests (DoS Protection)
    // =========================================================================

    #[test]
    fn decode_vector_too_large() {
        use crate::config::DecodeConfig;
        use std::num::NonZeroU32;
        let abi = make_containers_abi();
        let config = DecodeConfig::with_limits(
            NonZeroU32::new(100).unwrap(),
            NonZeroU32::new(64).unwrap(),
            NonZeroU32::new(10 * 1024 * 1024).unwrap(),
        );

        // Create a vector with length prefix > limit
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&(101u32).to_le_bytes()); // length = 101, limit = 100
        bytes.extend_from_slice(
            &vec![0u32; 101]
                .iter()
                .flat_map(|x| x.to_le_bytes())
                .collect::<Vec<_>>(),
        );

        let result = decode_result_with_config(&abi, "get_vector", &bytes, &config);
        assert!(matches!(
            result,
            Err(DynamicCodecError::VectorTooLarge {
                requested: 101,
                max: 100,
                ..
            })
        ));
    }

    #[test]
    fn decode_string_too_long() {
        use crate::config::DecodeConfig;
        use std::num::NonZeroU32;
        let abi = make_primitives_abi();
        let config = DecodeConfig::with_limits(
            NonZeroU32::new(10 * 1024 * 1024).unwrap(),
            NonZeroU32::new(64).unwrap(),
            NonZeroU32::new(100).unwrap(),
        );

        // Create a string with length > limit
        let long_string = "x".repeat(101);
        let bytes = borsh::to_vec(&long_string).unwrap();

        let result = decode_result_with_config(&abi, "get_string", &bytes, &config);
        assert!(matches!(
            result,
            Err(DynamicCodecError::StringTooLong {
                length: 101,
                max: 100,
                ..
            })
        ));
    }

    #[test]
    fn decode_recursion_depth_exceeded() {
        use crate::config::DecodeConfig;
        use gen_contract_metadata::abi::abi_v1::{
            AbiContract, AbiEncoding, AbiMethod, AbiMethodValueType, AbiParam, AbiStructDef,
            AbiStructField, AbiTypeDefinition, AbiValueType, ComponentTypeIndex,
        };
        use gen_contract_metadata::access_modifiers::AccessModifier;

        // Create a deeply nested struct type
        let nested_type = AbiValueType::Struct(AbiStructDef {
            fields: vec![AbiStructField::new(
                "inner",
                AbiValueType::named("Nested"),
                vec![],
            )],
        });

        // Build ABI with nested struct
        let abi = AbiContract::builder()
            .contract_name("test".into())
            .encoding(AbiEncoding::Borsh)
            .module_name("default".into())
            .component_type_index(ComponentTypeIndex::new(0))
            .methods(vec![
                AbiMethod::builder()
                    .name("get_nested".into())
                    .access_modifier(AccessModifier::View)
                    .params(vec![])
                    .returns(vec![AbiParam::new(
                        "nested",
                        AbiMethodValueType::named("Nested"),
                    )])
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

        let config = DecodeConfig::with_limits(
            std::num::NonZeroU32::new(10 * 1024 * 1024).unwrap(),
            std::num::NonZeroU32::new(2).unwrap(),
            std::num::NonZeroU32::new(10 * 1024 * 1024).unwrap(),
        ); // depth limit = 2

        // Create bytes for a struct that exceeds depth limit
        // This will fail when trying to decode the nested field
        let bytes = vec![0u8; 100]; // Some bytes, will fail during decoding

        let result = decode_result_with_config(&abi, "get_nested", &bytes, &config);
        // Should fail with recursion depth exceeded or unexpected end of input
        assert!(
            matches!(
                result,
                Err(DynamicCodecError::RecursionDepthExceeded { .. })
                    | Err(DynamicCodecError::UnexpectedEndOfInput { .. })
            ),
            "Expected RecursionDepthExceeded or UnexpectedEndOfInput, got: {result:?}"
        );
    }
}
