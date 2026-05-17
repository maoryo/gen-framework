//! JSON to DynamicValue parsing based on ABI type information.
//!
//! This module converts JSON values into `DynamicValue` by walking the ABI type tree.
//! The parsing is type-directed: we use the ABI type to know how to interpret the JSON.
//!
//! # JSON Format Conventions
//!
//! ## JSON Format Reference
//!
//! This table summarizes how each ABI type is represented in JSON when parsing arguments:
//!
//! | ABI Type         | JSON Format                     | Example                                         |
//! |------------------|---------------------------------|-------------------------------------------------|
//! | Primitives       | Native JSON types               | `42`, `"hello"`, `true`                         |
//! | Array / Vector   | JSON array                      | `[1, 2, 3]`                                     |
//! | Tuple            | JSON array                      | `[42, "hello"]`                                 |
//! | Option           | `null` for None, value for Some | `null` or `42`                                  |
//! | Struct           | JSON object with field names    | `{"name": "Alice", "score": 100}`               |
//! | Enum (unit)      | String with variant name        | `"Active"`                                      |
//! | Enum (tuple)     | Object with variant → array     | `{"Move": [10, 20]}`                            |
//! | Enum (named)     | Object with variant → object    | `{"Transfer": {"from": "a", "to": "b"}}`        |
//! | System type      | Human-readable string           | `"grd@..."` (bech32m `GvmComponentId`)           |

use gen_contract_metadata::abi::abi_v1::PrimitiveType;
use gen_system_types::SystemType;
use serde_json::Value as JsonValue;

use crate::error::{DynamicCodecError, Result};
use crate::type_resolver::{
    ResolvedEnumFields, ResolvedEnumVariant, ResolvedStructField, ResolvedTypeTree,
};
use crate::value::{DynamicValue, EnumFields};

// =============================================================================
// Public API
// =============================================================================

/// Parses a JSON value with a custom recursion depth limit.
pub(crate) fn parse_json_with_depth(
    value: &JsonValue,
    resolved: &ResolvedTypeTree,
    context: &str,
    max_recursion_depth: u32,
) -> Result<DynamicValue> {
    parse_json_internal(value, resolved, context, max_recursion_depth, 0)
}

fn parse_json_internal(
    value: &JsonValue,
    resolved: &ResolvedTypeTree,
    context: &str,
    max_recursion_depth: u32,
    depth: u32,
) -> Result<DynamicValue> {
    // Check recursion depth
    if depth >= max_recursion_depth {
        return Err(DynamicCodecError::RecursionDepthExceeded {
            context: context.to_string(),
            depth,
            max: max_recursion_depth,
        });
    }

    let next_depth = depth.saturating_add(1);

    match resolved {
        ResolvedTypeTree::Primitive(prim) => parse_primitive(value, *prim, context),
        ResolvedTypeTree::Array { inner, length } => parse_array(
            value,
            inner,
            *length,
            context,
            max_recursion_depth,
            next_depth,
        ),
        ResolvedTypeTree::Vector(inner) => {
            parse_vector(value, inner, context, max_recursion_depth, next_depth)
        }
        ResolvedTypeTree::Tuple(elements) => {
            parse_tuple(value, elements, context, max_recursion_depth, next_depth)
        }
        ResolvedTypeTree::Option(inner) => {
            parse_option(value, inner, context, max_recursion_depth, next_depth)
        }
        ResolvedTypeTree::Map {
            key,
            value: val_type,
        } => parse_map(
            value,
            key,
            val_type,
            context,
            max_recursion_depth,
            next_depth,
        ),
        ResolvedTypeTree::Set(inner) => {
            parse_set(value, inner, context, max_recursion_depth, next_depth)
        }
        ResolvedTypeTree::Struct { type_name, fields } => parse_struct(
            value,
            type_name,
            fields,
            context,
            max_recursion_depth,
            next_depth,
        ),
        ResolvedTypeTree::Enum {
            type_name,
            variants,
        } => parse_enum(
            value,
            type_name,
            variants,
            context,
            max_recursion_depth,
            next_depth,
        ),
        ResolvedTypeTree::StringParsable {
            system_type,
            type_name,
        } => parse_string_parsable(value, system_type, type_name, context),
    }
}

// =============================================================================
// Primitive Parsing
// =============================================================================

fn parse_primitive(value: &JsonValue, prim: PrimitiveType, ctx: &str) -> Result<DynamicValue> {
    match prim {
        PrimitiveType::Bool => Ok(DynamicValue::Bool(expect_bool(value, ctx)?)),
        PrimitiveType::U8 => Ok(DynamicValue::U8(expect_unsigned(value, ctx)?)),
        PrimitiveType::U16 => Ok(DynamicValue::U16(expect_unsigned(value, ctx)?)),
        PrimitiveType::U32 => Ok(DynamicValue::U32(expect_unsigned(value, ctx)?)),
        PrimitiveType::U64 => Ok(DynamicValue::U64(expect_unsigned(value, ctx)?)),
        PrimitiveType::U128 => Ok(DynamicValue::U128(expect_u128(value, ctx)?)),
        PrimitiveType::I8 => Ok(DynamicValue::I8(expect_signed(value, ctx)?)),
        PrimitiveType::I16 => Ok(DynamicValue::I16(expect_signed(value, ctx)?)),
        PrimitiveType::I32 => Ok(DynamicValue::I32(expect_signed(value, ctx)?)),
        PrimitiveType::I64 => Ok(DynamicValue::I64(expect_signed(value, ctx)?)),
        PrimitiveType::I128 => Ok(DynamicValue::I128(expect_i128(value, ctx)?)),
        PrimitiveType::String => Ok(DynamicValue::String(expect_string(value, ctx)?)),
    }
}

// =============================================================================
// Container Parsing (Array, Vector, Tuple, Option)
// =============================================================================

fn parse_array(
    value: &JsonValue,
    inner: &ResolvedTypeTree,
    length: u32,
    ctx: &str,
    max_recursion_depth: u32,
    depth: u32,
) -> Result<DynamicValue> {
    let arr = expect_array(value, ctx)?;
    if arr.len() != length as usize {
        return Err(DynamicCodecError::ArrayLengthMismatch {
            context: ctx.into(),
            expected: length,
            actual: arr.len(),
        });
    }
    let elements = parse_elements(arr, inner, ctx, max_recursion_depth, depth)?;
    Ok(DynamicValue::Array(elements))
}

fn parse_vector(
    value: &JsonValue,
    inner: &ResolvedTypeTree,
    ctx: &str,
    max_recursion_depth: u32,
    depth: u32,
) -> Result<DynamicValue> {
    let arr = expect_array(value, ctx)?;
    let elements = parse_elements(arr, inner, ctx, max_recursion_depth, depth)?;
    Ok(DynamicValue::Vector(elements))
}

fn parse_tuple(
    value: &JsonValue,
    element_types: &[ResolvedTypeTree],
    ctx: &str,
    max_recursion_depth: u32,
    depth: u32,
) -> Result<DynamicValue> {
    let arr = expect_array(value, ctx)?;
    if arr.len() != element_types.len() {
        return Err(type_err(
            ctx,
            &format!("tuple of {} elements", element_types.len()),
            &format!("array of {} elements", arr.len()),
        ));
    }
    let values = arr
        .iter()
        .zip(element_types.iter())
        .enumerate()
        .map(|(i, (v, ty))| {
            parse_json_internal(v, ty, &format!("{ctx}.{i}"), max_recursion_depth, depth)
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(DynamicValue::Tuple(values))
}

fn parse_option(
    value: &JsonValue,
    inner: &ResolvedTypeTree,
    ctx: &str,
    max_recursion_depth: u32,
    depth: u32,
) -> Result<DynamicValue> {
    if value.is_null() {
        Ok(DynamicValue::Option(None))
    } else {
        let parsed = parse_json_internal(value, inner, ctx, max_recursion_depth, depth)?;
        Ok(DynamicValue::Option(Some(Box::new(parsed))))
    }
}

fn parse_map(
    value: &JsonValue,
    key_type: &ResolvedTypeTree,
    val_type: &ResolvedTypeTree,
    ctx: &str,
    max_recursion_depth: u32,
    depth: u32,
) -> Result<DynamicValue> {
    // Maps are represented as arrays of [key, value] pairs in JSON
    let arr = expect_array(value, ctx)?;
    let mut entries = Vec::with_capacity(arr.len());
    for (i, pair) in arr.iter().enumerate() {
        let pair_ctx = format!("{ctx}[{i}]");
        let pair_arr = expect_array(pair, &pair_ctx)?;
        if pair_arr.len() != 2 {
            return Err(DynamicCodecError::TypeMismatch {
                context: pair_ctx,
                expected: "array of 2 elements [key, value]".to_string(),
                actual: format!("array of {} elements", pair_arr.len()),
            });
        }
        let key_ctx = format!("{pair_ctx}[0]");
        let val_ctx = format!("{pair_ctx}[1]");
        let key =
            parse_json_internal(&pair_arr[0], key_type, &key_ctx, max_recursion_depth, depth)?;
        // Reject duplicate keys
        if entries.iter().any(|(existing, _)| existing == &key) {
            return Err(DynamicCodecError::JsonError {
                context: key_ctx,
                message: "duplicate map key".into(),
            });
        }
        let val =
            parse_json_internal(&pair_arr[1], val_type, &val_ctx, max_recursion_depth, depth)?;
        entries.push((key, val));
    }
    Ok(DynamicValue::Map(entries))
}

fn parse_set(
    value: &JsonValue,
    inner: &ResolvedTypeTree,
    ctx: &str,
    max_recursion_depth: u32,
    depth: u32,
) -> Result<DynamicValue> {
    let arr = expect_array(value, ctx)?;
    let mut elements = Vec::with_capacity(arr.len());
    for (i, v) in arr.iter().enumerate() {
        let element_ctx = format!("{ctx}[{i}]");
        let parsed = parse_json_internal(v, inner, &element_ctx, max_recursion_depth, depth)?;
        // Reject duplicate elements
        if elements.iter().any(|existing| existing == &parsed) {
            return Err(DynamicCodecError::JsonError {
                context: element_ctx,
                message: "duplicate set element".into(),
            });
        }
        elements.push(parsed);
    }
    Ok(DynamicValue::Set(elements))
}

/// Helper: parse array elements with the same inner type
fn parse_elements(
    arr: &[JsonValue],
    inner: &ResolvedTypeTree,
    ctx: &str,
    max_recursion_depth: u32,
    depth: u32,
) -> Result<Vec<DynamicValue>> {
    arr.iter()
        .enumerate()
        .map(|(i, v)| {
            parse_json_internal(v, inner, &format!("{ctx}[{i}]"), max_recursion_depth, depth)
        })
        .collect()
}

// =============================================================================
// Struct Parsing
// =============================================================================

fn parse_struct(
    value: &JsonValue,
    type_name: &str,
    fields_def: &[ResolvedStructField],
    ctx: &str,
    max_recursion_depth: u32,
    depth: u32,
) -> Result<DynamicValue> {
    let obj = expect_object(value, ctx)?;
    let mut fields = Vec::with_capacity(fields_def.len());

    for field in fields_def {
        let name = field.name.as_str();
        let field_ctx = format!("{ctx}.{name}");
        let field_value = obj.get(name).ok_or_else(|| DynamicCodecError::JsonError {
            context: field_ctx.clone(),
            message: format!("missing field '{name}'"),
        })?;
        let parsed = parse_json_internal(
            field_value,
            &field.r#type,
            &field_ctx,
            max_recursion_depth,
            depth,
        )?;
        fields.push((name.to_string(), parsed));
    }

    Ok(DynamicValue::Struct {
        type_name: type_name.to_string(),
        fields,
    })
}

// =============================================================================
// Enum Parsing
//
// Enums have three JSON formats depending on the variant type:
//
// 1. Unit variant (no fields):
//    JSON: "VariantName"
//    Example: "Active", "Pending", "None"
//
// 2. Tuple variant (positional fields):
//    JSON: {"VariantName": [field1, field2, ...]}
//    Example: {"Move": [10, 20]}, {"Some": [42]}
//
// 3. Named variant (named fields):
//    JSON: {"VariantName": {"field1": value1, "field2": value2}}
//    Example: {"Transfer": {"from": "alice", "to": "bob", "amount": 100}}
//
// =============================================================================

fn parse_enum(
    value: &JsonValue,
    type_name: &str,
    variants: &[ResolvedEnumVariant],
    ctx: &str,
    max_recursion_depth: u32,
    depth: u32,
) -> Result<DynamicValue> {
    // Step 1: Extract variant name and optional payload from JSON
    let (variant_name, payload) = extract_enum_variant(value, ctx)?;

    let max_variants = usize::from(u8::MAX).saturating_add(1);
    if variants.len() > max_variants {
        return Err(DynamicCodecError::EnumVariantIndexOutOfRange {
            type_name: type_name.into(),
            index: variants.len(),
            max: max_variants,
        });
    }

    // Step 2: Find the variant definition in the ABI
    let (idx, variant) = variants
        .iter()
        .enumerate()
        .find(|(_, v)| v.name == variant_name)
        .ok_or_else(|| DynamicCodecError::InvalidEnumVariant {
            type_name: type_name.into(),
            variant: variant_name.into(),
            valid: variants.iter().map(|v| v.name.to_string()).collect(),
        })?;

    let variant_index =
        u8::try_from(idx).map_err(|_| DynamicCodecError::EnumVariantIndexOutOfRange {
            type_name: type_name.into(),
            index: idx,
            max: variants.len(),
        })?;

    // Step 3: Parse variant fields based on variant type
    let fields = parse_enum_fields(
        &variant.fields,
        payload,
        variant_name,
        ctx,
        max_recursion_depth,
        depth,
    )?;

    Ok(DynamicValue::Enum {
        type_name: type_name.to_string(),
        variant: variant_name.to_string(),
        variant_index,
        fields,
    })
}

/// Extracts the variant name and optional payload from enum JSON.
///
/// Returns: (variant_name, optional_payload)
fn extract_enum_variant<'a>(
    value: &'a JsonValue,
    ctx: &str,
) -> Result<(&'a str, Option<&'a JsonValue>)> {
    match value {
        // Unit variant: "VariantName"
        JsonValue::String(s) => Ok((s.as_str(), None)),

        // Tuple or Named variant: {"VariantName": ...}
        JsonValue::Object(obj) if obj.len() == 1 => {
            // NOTE: We just verified len==1, so iter().next() is guaranteed to succeed.
            // Using ok_or_else instead of expect for consistency with error handling.
            let (name, payload) =
                obj.iter()
                    .next()
                    .ok_or_else(|| DynamicCodecError::JsonError {
                        context: ctx.into(),
                        message: "internal error: empty object after length check".into(),
                    })?;
            Ok((name.as_str(), Some(payload)))
        }

        JsonValue::Object(_) => Err(DynamicCodecError::JsonError {
            context: ctx.into(),
            message: "enum object must have exactly one key (the variant name)".into(),
        }),

        _ => Err(type_err(
            ctx,
            "string or object (enum)",
            crate::json_value_type_name(value),
        )),
    }
}

/// Parses enum variant fields based on the ABI variant definition.
fn parse_enum_fields(
    field_def: &ResolvedEnumFields,
    payload: Option<&JsonValue>,
    variant_name: &str,
    ctx: &str,
    max_recursion_depth: u32,
    depth: u32,
) -> Result<EnumFields> {
    let variant_ctx = format!("{ctx}::{variant_name}");

    match (field_def, payload) {
        // Unit variant: no fields expected
        (ResolvedEnumFields::Unit, None) => Ok(EnumFields::Unit),

        (ResolvedEnumFields::Unit, Some(_)) => Err(DynamicCodecError::JsonError {
            context: variant_ctx,
            message: "unit variant should not have a value".into(),
        }),

        (ResolvedEnumFields::Tuple(_) | ResolvedEnumFields::Named(_), None) => {
            Err(DynamicCodecError::JsonError {
                context: variant_ctx,
                message: "variant with fields requires a value".into(),
            })
        }

        // Tuple variant: [field1, field2, ...]
        (ResolvedEnumFields::Tuple(types), Some(inner_payload)) => parse_enum_tuple_fields(
            types,
            inner_payload,
            &variant_ctx,
            max_recursion_depth,
            depth,
        ),

        // Named variant: {"field1": value1, "field2": value2}
        (ResolvedEnumFields::Named(named_fields), Some(inner_payload)) => parse_enum_named_fields(
            named_fields,
            inner_payload,
            &variant_ctx,
            max_recursion_depth,
            depth,
        ),
    }
}

/// Parses tuple variant fields: [field1, field2, ...]
fn parse_enum_tuple_fields(
    types: &[ResolvedTypeTree],
    payload: &JsonValue,
    variant_ctx: &str,
    max_recursion_depth: u32,
    depth: u32,
) -> Result<EnumFields> {
    let arr = expect_array(payload, variant_ctx)?;
    if arr.len() != types.len() {
        return Err(type_err(
            variant_ctx,
            &format!("{} tuple fields", types.len()),
            &format!("{} values", arr.len()),
        ));
    }
    let values = arr
        .iter()
        .zip(types.iter())
        .enumerate()
        .map(|(i, (v, ty))| {
            let field_ctx = format!("{variant_ctx}.{i}");
            parse_json_internal(v, ty, &field_ctx, max_recursion_depth, depth)
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(EnumFields::Tuple(values))
}

/// Parses named variant fields: {"field1": value1, "field2": value2}
fn parse_enum_named_fields(
    named_fields: &[ResolvedStructField],
    payload: &JsonValue,
    variant_ctx: &str,
    max_recursion_depth: u32,
    depth: u32,
) -> Result<EnumFields> {
    let obj = expect_object(payload, variant_ctx)?;
    let fields = named_fields
        .iter()
        .map(|f| {
            let name = f.name.as_str();
            let field_ctx = format!("{variant_ctx}.{name}");
            let v = obj.get(name).ok_or_else(|| DynamicCodecError::JsonError {
                context: field_ctx.clone(),
                message: format!("missing field '{name}'"),
            })?;
            let parsed = parse_json_internal(v, &f.r#type, &field_ctx, max_recursion_depth, depth)?;
            Ok((name.to_string(), parsed))
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(EnumFields::Named(fields))
}

// =============================================================================
// String-Parsable System Types
// =============================================================================

/// Parses a JSON value for a system type that supports string input.
///
/// If the JSON value is a string, parses it using the system type's string parser
/// (e.g., bech32m for `GvmComponentId`) and wraps the result in `DynamicValue::OpaqueBytes`.
///
/// String-parsable system types are now string-only on input.
fn parse_string_parsable(
    value: &JsonValue,
    system_type: &SystemType,
    type_name: &str,
    context: &str,
) -> Result<DynamicValue> {
    if let Some(s) = value.as_str() {
        let bytes =
            system_type
                .parse_string_to_borsh(s)
                .map_err(|e| DynamicCodecError::JsonError {
                    context: context.to_string(),
                    message: e,
                })?;
        return Ok(DynamicValue::OpaqueBytes {
            type_name: type_name.to_string(),
            display: s.to_string(),
            bytes,
        });
    }
    Err(type_err(
        context,
        "string",
        crate::json_value_type_name(value),
    ))
}

// =============================================================================
// JSON Value Extractors
// =============================================================================

fn expect_bool(v: &JsonValue, ctx: &str) -> Result<bool> {
    v.as_bool()
        .ok_or_else(|| type_err(ctx, "bool", crate::json_value_type_name(v)))
}

fn expect_string(v: &JsonValue, ctx: &str) -> Result<String> {
    v.as_str()
        .map(String::from)
        .ok_or_else(|| type_err(ctx, "string", crate::json_value_type_name(v)))
}

fn expect_array<'a>(v: &'a JsonValue, ctx: &str) -> Result<&'a Vec<JsonValue>> {
    v.as_array()
        .ok_or_else(|| type_err(ctx, "array", crate::json_value_type_name(v)))
}

fn expect_object<'a>(
    v: &'a JsonValue,
    ctx: &str,
) -> Result<&'a serde_json::Map<String, JsonValue>> {
    v.as_object()
        .ok_or_else(|| type_err(ctx, "object", crate::json_value_type_name(v)))
}

// =============================================================================
// Numeric Extractors (handle both JSON numbers and string representations)
// =============================================================================

fn expect_unsigned<T: TryFrom<u64> + std::str::FromStr>(v: &JsonValue, ctx: &str) -> Result<T> {
    let n = match v {
        JsonValue::Number(n) => n
            .as_u64()
            .ok_or_else(|| type_err(ctx, "unsigned integer", "signed/float"))?,
        JsonValue::String(s) => {
            return s.parse().map_err(|_| DynamicCodecError::JsonError {
                context: ctx.into(),
                message: format!("cannot parse '{s}' as unsigned integer"),
            });
        }
        _ => return Err(type_err(ctx, "number", crate::json_value_type_name(v))),
    };
    T::try_from(n).map_err(|_| DynamicCodecError::IntegerOverflow {
        value: n.to_string(),
        target_type: std::any::type_name::<T>().into(),
    })
}

fn expect_u128(v: &JsonValue, ctx: &str) -> Result<u128> {
    match v {
        JsonValue::Number(n) => n
            .as_u64()
            .map(u128::from)
            .ok_or_else(|| type_err(ctx, "unsigned integer", "signed/float")),
        JsonValue::String(s) => s.parse().map_err(|_| DynamicCodecError::JsonError {
            context: ctx.into(),
            message: format!("cannot parse '{s}' as u128"),
        }),
        _ => Err(type_err(ctx, "number", crate::json_value_type_name(v))),
    }
}

fn expect_signed<T: TryFrom<i64> + std::str::FromStr>(v: &JsonValue, ctx: &str) -> Result<T> {
    let n = match v {
        JsonValue::Number(n) => n
            .as_i64()
            .ok_or_else(|| type_err(ctx, "signed integer", "float/out-of-range"))?,
        JsonValue::String(s) => {
            return s.parse().map_err(|_| DynamicCodecError::JsonError {
                context: ctx.into(),
                message: format!("cannot parse '{s}' as signed integer"),
            });
        }
        _ => return Err(type_err(ctx, "number", crate::json_value_type_name(v))),
    };
    T::try_from(n).map_err(|_| DynamicCodecError::IntegerOverflow {
        value: n.to_string(),
        target_type: std::any::type_name::<T>().into(),
    })
}

fn expect_i128(v: &JsonValue, ctx: &str) -> Result<i128> {
    match v {
        JsonValue::Number(n) => n
            .as_i64()
            .map(i128::from)
            .ok_or_else(|| type_err(ctx, "signed integer", "float/out-of-range")),
        JsonValue::String(s) => s.parse().map_err(|_| DynamicCodecError::JsonError {
            context: ctx.into(),
            message: format!("cannot parse '{s}' as i128"),
        }),
        _ => Err(type_err(ctx, "number", crate::json_value_type_name(v))),
    }
}

// =============================================================================
// Error Helpers
// =============================================================================

fn type_err(ctx: &str, expected: &str, actual: &str) -> DynamicCodecError {
    DynamicCodecError::TypeMismatch {
        context: ctx.into(),
        expected: expected.into(),
        actual: actual.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::DEFAULT_MAX_RECURSION_DEPTH;
    use serde_json::json;

    fn prim(ty: PrimitiveType) -> ResolvedTypeTree {
        ResolvedTypeTree::Primitive(ty)
    }

    fn array(inner: ResolvedTypeTree, length: u32) -> ResolvedTypeTree {
        ResolvedTypeTree::Array {
            inner: Box::new(inner),
            length,
        }
    }

    fn vector(inner: ResolvedTypeTree) -> ResolvedTypeTree {
        ResolvedTypeTree::Vector(Box::new(inner))
    }

    fn tuple_types(types: Vec<ResolvedTypeTree>) -> ResolvedTypeTree {
        ResolvedTypeTree::Tuple(types)
    }

    fn option(inner: ResolvedTypeTree) -> ResolvedTypeTree {
        ResolvedTypeTree::Option(Box::new(inner))
    }

    fn field(name: &str, ty: ResolvedTypeTree) -> ResolvedStructField {
        ResolvedStructField {
            name: name.to_string(),
            r#type: ty,
        }
    }

    fn struct_type(name: &str, fields: Vec<ResolvedStructField>) -> ResolvedTypeTree {
        ResolvedTypeTree::Struct {
            type_name: name.to_string(),
            fields,
        }
    }

    fn enum_type(name: &str, variants: Vec<ResolvedEnumVariant>) -> ResolvedTypeTree {
        ResolvedTypeTree::Enum {
            type_name: name.to_string(),
            variants,
        }
    }

    fn string_parsable_type() -> ResolvedTypeTree {
        ResolvedTypeTree::StringParsable {
            system_type: SystemType::GvmComponentId,
            type_name: "GvmComponentId".to_string(),
        }
    }

    /// Parses a JSON value into a DynamicValue based on the resolved type using the
    /// default recursion limit.
    fn parse_json(
        value: &JsonValue,
        resolved: &ResolvedTypeTree,
        context: &str,
    ) -> Result<DynamicValue> {
        parse_json_with_depth(value, resolved, context, DEFAULT_MAX_RECURSION_DEPTH.get())
    }

    // =========================================================================
    // Primitive Parsing Tests
    // =========================================================================

    #[test]
    fn parse_bool() {
        let resolved = prim(PrimitiveType::Bool);
        assert_eq!(
            parse_json(&json!(true), &resolved, "test").unwrap(),
            DynamicValue::Bool(true)
        );
        assert_eq!(
            parse_json(&json!(false), &resolved, "test").unwrap(),
            DynamicValue::Bool(false)
        );
    }

    #[test]
    fn parse_unsigned_integers() {
        assert_eq!(
            parse_json(&json!(255), &prim(PrimitiveType::U8), "test").unwrap(),
            DynamicValue::U8(255)
        );
        assert_eq!(
            parse_json(&json!(65535), &prim(PrimitiveType::U16), "test").unwrap(),
            DynamicValue::U16(65535)
        );
        assert_eq!(
            parse_json(&json!(4294967295u64), &prim(PrimitiveType::U32), "test").unwrap(),
            DynamicValue::U32(4294967295)
        );
        assert_eq!(
            parse_json(&json!(12345678901234u64), &prim(PrimitiveType::U64), "test").unwrap(),
            DynamicValue::U64(12345678901234)
        );
    }

    #[test]
    fn parse_u128_from_string() {
        let max_u128 = "340282366920938463463374607431768211455";
        assert_eq!(
            parse_json(&json!(max_u128), &prim(PrimitiveType::U128), "test").unwrap(),
            DynamicValue::U128(u128::MAX)
        );
    }

    #[test]
    fn parse_u64_from_string() {
        assert_eq!(
            parse_json(&json!("12345678901234"), &prim(PrimitiveType::U64), "test").unwrap(),
            DynamicValue::U64(12345678901234)
        );
    }

    #[test]
    fn parse_signed_integers() {
        assert_eq!(
            parse_json(&json!(-128), &prim(PrimitiveType::I8), "test").unwrap(),
            DynamicValue::I8(-128)
        );
        assert_eq!(
            parse_json(&json!(-32768), &prim(PrimitiveType::I16), "test").unwrap(),
            DynamicValue::I16(-32768)
        );
        assert_eq!(
            parse_json(&json!(-2147483648i64), &prim(PrimitiveType::I32), "test").unwrap(),
            DynamicValue::I32(-2147483648)
        );
    }

    #[test]
    fn parse_i128_from_string() {
        let min_i128 = "-170141183460469231731687303715884105728";
        assert_eq!(
            parse_json(&json!(min_i128), &prim(PrimitiveType::I128), "test").unwrap(),
            DynamicValue::I128(i128::MIN)
        );
    }

    #[test]
    fn parse_i64_from_string() {
        assert_eq!(
            parse_json(
                &json!("-9223372036854775808"),
                &prim(PrimitiveType::I64),
                "test"
            )
            .unwrap(),
            DynamicValue::I64(i64::MIN)
        );
    }

    #[test]
    fn parse_string() {
        assert_eq!(
            parse_json(&json!("hello"), &prim(PrimitiveType::String), "test").unwrap(),
            DynamicValue::String("hello".to_string())
        );
        assert_eq!(
            parse_json(&json!(""), &prim(PrimitiveType::String), "test").unwrap(),
            DynamicValue::String(String::new())
        );
    }

    // =========================================================================
    // Container Parsing Tests
    // =========================================================================

    #[test]
    fn parse_array() {
        let resolved = array(prim(PrimitiveType::U8), 3);
        let result = parse_json(&json!([1, 2, 3]), &resolved, "test").unwrap();
        assert_eq!(
            result,
            DynamicValue::Array(vec![
                DynamicValue::U8(1),
                DynamicValue::U8(2),
                DynamicValue::U8(3),
            ])
        );
    }

    #[test]
    fn parse_vector() {
        let resolved = vector(prim(PrimitiveType::U32));
        let result = parse_json(&json!([10, 20, 30]), &resolved, "test").unwrap();
        assert_eq!(
            result,
            DynamicValue::Vector(vec![
                DynamicValue::U32(10),
                DynamicValue::U32(20),
                DynamicValue::U32(30),
            ])
        );
    }

    #[test]
    fn parse_empty_vector() {
        let resolved = vector(prim(PrimitiveType::U32));
        let result = parse_json(&json!([]), &resolved, "test").unwrap();
        assert_eq!(result, DynamicValue::Vector(vec![]));
    }

    #[test]
    fn parse_tuple() {
        let resolved = tuple_types(vec![prim(PrimitiveType::U32), prim(PrimitiveType::String)]);
        let result = parse_json(&json!([42, "hello"]), &resolved, "test").unwrap();
        assert_eq!(
            result,
            DynamicValue::Tuple(vec![
                DynamicValue::U32(42),
                DynamicValue::String("hello".to_string()),
            ])
        );
    }

    #[test]
    fn parse_option_some() {
        let resolved = option(prim(PrimitiveType::U64));
        let result = parse_json(&json!(42), &resolved, "test").unwrap();
        assert_eq!(
            result,
            DynamicValue::Option(Some(Box::new(DynamicValue::U64(42))))
        );
    }

    #[test]
    fn parse_option_none() {
        let resolved = option(prim(PrimitiveType::U64));
        let result = parse_json(&json!(null), &resolved, "test").unwrap();
        assert_eq!(result, DynamicValue::Option(None));
    }

    // =========================================================================
    // Struct Parsing Tests
    // =========================================================================

    #[test]
    fn parse_struct_success() {
        let resolved = struct_type(
            "Player",
            vec![
                field("name", prim(PrimitiveType::String)),
                field("score", prim(PrimitiveType::U64)),
            ],
        );
        let result =
            parse_json(&json!({"name": "Alice", "score": 100}), &resolved, "Player").unwrap();

        match result {
            DynamicValue::Struct { type_name, fields } => {
                // For inline struct via StructDef, type_name is the context since there's no declared name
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

    #[test]
    fn parse_struct_missing_field_error() {
        let resolved = struct_type(
            "Player",
            vec![
                field("name", prim(PrimitiveType::String)),
                field("score", prim(PrimitiveType::U64)),
            ],
        );
        // Missing "score" field
        let result = parse_json(&json!({"name": "Alice"}), &resolved, "Player");

        assert!(matches!(
            result,
            Err(DynamicCodecError::JsonError { context, message })
            if context.contains("score") && message.contains("missing")
        ));
    }

    // =========================================================================
    // Enum Parsing Tests
    // =========================================================================

    fn make_status_enum() -> ResolvedTypeTree {
        enum_type(
            "Status",
            vec![
                ResolvedEnumVariant {
                    name: "Active".to_string(),
                    fields: ResolvedEnumFields::Unit,
                },
                ResolvedEnumVariant {
                    name: "Inactive".to_string(),
                    fields: ResolvedEnumFields::Unit,
                },
                ResolvedEnumVariant {
                    name: "WithData".to_string(),
                    fields: ResolvedEnumFields::Tuple(vec![prim(PrimitiveType::U64)]),
                },
                ResolvedEnumVariant {
                    name: "Config".to_string(),
                    fields: ResolvedEnumFields::Named(vec![
                        field("enabled", prim(PrimitiveType::Bool)),
                        field("timeout", prim(PrimitiveType::U32)),
                    ]),
                },
            ],
        )
    }

    #[test]
    fn parse_enum_unit_variant() {
        let enum_def = make_status_enum();
        let resolved = enum_def;

        let result = parse_json(&json!("Active"), &resolved, "Status").unwrap();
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
    fn parse_enum_tuple_variant() {
        let enum_def = make_status_enum();
        let resolved = enum_def;

        let result = parse_json(&json!({"WithData": [123]}), &resolved, "Status").unwrap();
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

    #[test]
    fn parse_enum_named_variant() {
        let enum_def = make_status_enum();
        let resolved = enum_def;

        let result = parse_json(
            &json!({"Config": {"enabled": true, "timeout": 30}}),
            &resolved,
            "Status",
        )
        .unwrap();
        match result {
            DynamicValue::Enum {
                variant,
                variant_index,
                fields,
                ..
            } => {
                assert_eq!(variant, "Config");
                assert_eq!(variant_index, 3);
                assert_eq!(
                    fields,
                    EnumFields::Named(vec![
                        ("enabled".to_string(), DynamicValue::Bool(true)),
                        ("timeout".to_string(), DynamicValue::U32(30)),
                    ])
                );
            }
            _ => panic!("expected Enum"),
        }
    }

    #[test]
    fn parse_enum_invalid_variant_error() {
        let enum_def = make_status_enum();
        let resolved = enum_def;

        let result = parse_json(&json!("InvalidVariant"), &resolved, "Status");
        assert!(matches!(
            result,
            Err(DynamicCodecError::InvalidEnumVariant { variant, .. })
            if variant == "InvalidVariant"
        ));
    }

    #[test]
    fn parse_enum_too_many_variants_error() {
        let variant_count = usize::from(u8::MAX).saturating_add(2);
        let resolved = enum_type(
            "BigEnum",
            (0..variant_count)
                .map(|i| ResolvedEnumVariant {
                    name: format!("V{i}"),
                    fields: ResolvedEnumFields::Unit,
                })
                .collect(),
        );

        let result = parse_json(&json!("V42"), &resolved, "BigEnum");
        assert!(matches!(
            result,
            Err(DynamicCodecError::EnumVariantIndexOutOfRange { index, .. })
            if index == variant_count
        ));
    }

    // =========================================================================
    // Error Case Tests
    // =========================================================================

    #[test]
    fn parse_type_mismatch_bool() {
        let resolved = prim(PrimitiveType::Bool);
        let result = parse_json(&json!("not a bool"), &resolved, "test");
        assert!(matches!(
            result,
            Err(DynamicCodecError::TypeMismatch { .. })
        ));
    }

    #[test]
    fn parse_type_mismatch_reports_context_expected_and_actual() {
        let resolved = prim(PrimitiveType::Bool);
        let result = parse_json(&json!("not a bool"), &resolved, "arg_2_u8");
        assert!(matches!(
            result,
            Err(DynamicCodecError::TypeMismatch {
                context,
                expected,
                actual
            }) if context == "arg_2_u8" && expected == "bool" && actual == "string"
        ));
    }

    #[test]
    fn parse_type_mismatch_number() {
        let resolved = prim(PrimitiveType::U64);
        let result = parse_json(&json!({"key": "value"}), &resolved, "test");
        assert!(matches!(
            result,
            Err(DynamicCodecError::TypeMismatch { .. })
        ));
    }

    #[test]
    fn parse_string_parsable_rejects_object_input() {
        let resolved = string_parsable_type();
        let result = parse_json(&json!({"legacy": "object"}), &resolved, "test");
        assert!(matches!(
            result,
            Err(DynamicCodecError::TypeMismatch {
                expected,
                actual,
                ..
            }) if expected == "string" && actual == "object"
        ));
    }

    #[test]
    fn parse_integer_overflow() {
        let resolved = prim(PrimitiveType::U8);
        let result = parse_json(&json!(256), &resolved, "test");
        assert!(matches!(
            result,
            Err(DynamicCodecError::IntegerOverflow { .. })
        ));
    }

    #[test]
    fn parse_array_length_mismatch() {
        let resolved = array(prim(PrimitiveType::U8), 4);
        let result = parse_json(&json!([1, 2]), &resolved, "test");
        assert!(matches!(
            result,
            Err(DynamicCodecError::ArrayLengthMismatch {
                expected: 4,
                actual: 2,
                ..
            })
        ));
    }

    #[test]
    fn parse_tuple_length_mismatch() {
        let resolved = tuple_types(vec![prim(PrimitiveType::U32), prim(PrimitiveType::String)]);
        let result = parse_json(&json!([42]), &resolved, "test");
        assert!(matches!(
            result,
            Err(DynamicCodecError::TypeMismatch { .. })
        ));
    }

    #[test]
    fn parse_nested_tuple_type_mismatch_reports_nested_context() {
        let resolved = tuple_types(vec![prim(PrimitiveType::U32), prim(PrimitiveType::String)]);
        let result = parse_json(&json!([42, 7]), &resolved, "params");
        assert!(matches!(
            result,
            Err(DynamicCodecError::TypeMismatch {
                context,
                expected,
                actual
            }) if context == "params.1" && expected == "string" && actual == "number"
        ));
    }

    #[test]
    fn parse_invalid_u128_string() {
        let resolved = prim(PrimitiveType::U128);
        let result = parse_json(&json!("not_a_number"), &resolved, "test");
        assert!(matches!(result, Err(DynamicCodecError::JsonError { .. })));
    }

    #[test]
    fn parse_enum_object_multiple_keys_error() {
        let enum_def = make_status_enum();
        let resolved = enum_def;

        let result = parse_json(&json!({"Active": [], "Inactive": []}), &resolved, "Status");
        assert!(matches!(
            result,
            Err(DynamicCodecError::JsonError { message, .. })
            if message.contains("exactly one key")
        ));
    }

    #[test]
    fn parse_enum_unit_variant_with_payload_error() {
        let enum_def = make_status_enum();
        let resolved = enum_def;

        // "Active" is a unit variant, should not have a payload
        let result = parse_json(&json!({"Active": [123]}), &resolved, "Status");
        assert!(matches!(
            result,
            Err(DynamicCodecError::JsonError { message, .. })
            if message.contains("unit variant should not have a value")
        ));
    }

    #[test]
    fn parse_enum_tuple_variant_wrong_field_count_error() {
        let enum_def = make_status_enum();
        let resolved = enum_def;

        // "WithData" expects 1 field, providing 2
        let result = parse_json(&json!({"WithData": [123, 456]}), &resolved, "Status");
        assert!(matches!(
            result,
            Err(DynamicCodecError::TypeMismatch { .. })
        ));
    }
}
