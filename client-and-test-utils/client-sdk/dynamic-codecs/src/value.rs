use borsh::BorshSerialize;
use serde_json::Value as JsonValue;
use std::io::{Error, Write};

/// Runtime representation of any ABI-compatible value.
///
/// This enum mirrors the ABI type system but holds actual values rather than type descriptors.
/// It can be constructed from JSON input and serialized to Borsh, or deserialized from Borsh
/// and converted to JSON for display.
#[derive(Debug, Clone, PartialEq)]
pub enum DynamicValue {
    /// Boolean value
    Bool(bool),
    /// Signed 8-bit integer
    I8(i8),
    /// Signed 16-bit integer
    I16(i16),
    /// Signed 32-bit integer
    I32(i32),
    /// Signed 64-bit integer
    I64(i64),
    /// Signed 128-bit integer
    I128(i128),
    /// Unsigned 8-bit integer
    U8(u8),
    /// Unsigned 16-bit integer
    U16(u16),
    /// Unsigned 32-bit integer
    U32(u32),
    /// Unsigned 64-bit integer
    U64(u64),
    /// Unsigned 128-bit integer
    U128(u128),
    /// UTF-8 string
    String(String),
    /// Fixed-size array
    Array(Vec<DynamicValue>),
    /// Variable-length vector
    Vector(Vec<DynamicValue>),
    /// Tuple of values
    Tuple(Vec<DynamicValue>),
    /// Optional value (None or Some)
    Option(Option<Box<DynamicValue>>),
    /// Map collection (key-value pairs)
    Map(Vec<(DynamicValue, DynamicValue)>),
    /// Set collection (unique values)
    Set(Vec<DynamicValue>),
    /// Named struct with field name → value mapping
    Struct {
        /// Type name for display purposes
        type_name: String,
        /// Fields in declaration order
        fields: Vec<(String, DynamicValue)>,
    },
    /// Enum variant
    Enum {
        /// Type name for display purposes
        type_name: String,
        /// Variant name
        variant: String,
        /// Variant index (for Borsh encoding)
        variant_index: u8,
        /// Variant fields (empty for unit variants)
        fields: EnumFields,
    },
    /// Pre-serialized Borsh bytes for a system type with a human-readable string
    /// representation (e.g., `GvmComponentId` in bech32m format).
    OpaqueBytes {
        /// Type name for display purposes
        type_name: String,
        /// Human-readable string form (e.g., "grd@...")
        display: String,
        /// Pre-serialized Borsh bytes
        bytes: Vec<u8>,
    },
}

/// Enum variant field representation
#[derive(Debug, Clone, PartialEq)]
pub enum EnumFields {
    /// Unit variant (no fields)
    Unit,
    /// Tuple variant with positional fields
    Tuple(Vec<DynamicValue>),
    /// Struct variant with named fields
    Named(Vec<(String, DynamicValue)>),
}

impl DynamicValue {
    /// Convert this value to a JSON representation for display/serialization.
    pub fn to_json(&self) -> JsonValue {
        match self {
            DynamicValue::Bool(v) => JsonValue::Bool(*v),
            DynamicValue::I8(v) => JsonValue::Number(i64::from(*v).into()),
            DynamicValue::I16(v) => JsonValue::Number(i64::from(*v).into()),
            DynamicValue::I32(v) => JsonValue::Number(i64::from(*v).into()),
            DynamicValue::I64(v) => JsonValue::String(v.to_string()),
            DynamicValue::I128(v) => JsonValue::String(v.to_string()),
            DynamicValue::U8(v) => JsonValue::Number(u64::from(*v).into()),
            DynamicValue::U16(v) => JsonValue::Number(u64::from(*v).into()),
            DynamicValue::U32(v) => JsonValue::Number(u64::from(*v).into()),
            DynamicValue::U64(v) => JsonValue::String(v.to_string()),
            DynamicValue::U128(v) => JsonValue::String(v.to_string()),
            DynamicValue::String(v) => JsonValue::String(v.clone()),
            DynamicValue::Array(elements)
            | DynamicValue::Vector(elements)
            | DynamicValue::Tuple(elements) => {
                JsonValue::Array(elements.iter().map(|e| e.to_json()).collect())
            }
            DynamicValue::Option(None) => JsonValue::Null,
            DynamicValue::Option(Some(inner)) => inner.to_json(),
            DynamicValue::Map(entries) => {
                // For JSON, we represent maps as arrays of [key, value] pairs
                // since JSON object keys must be strings
                JsonValue::Array(
                    entries
                        .iter()
                        .map(|(k, v)| JsonValue::Array(vec![k.to_json(), v.to_json()]))
                        .collect(),
                )
            }
            DynamicValue::Set(elements) => {
                JsonValue::Array(elements.iter().map(|e| e.to_json()).collect())
            }
            DynamicValue::Struct { fields, .. } => {
                let map: serde_json::Map<String, JsonValue> = fields
                    .iter()
                    .map(|(name, value)| (name.clone(), value.to_json()))
                    .collect();
                JsonValue::Object(map)
            }
            DynamicValue::Enum {
                variant, fields, ..
            } => match fields {
                EnumFields::Unit => JsonValue::String(variant.clone()),
                EnumFields::Tuple(values) => {
                    let mut map = serde_json::Map::new();
                    map.insert(
                        variant.clone(),
                        JsonValue::Array(values.iter().map(|v| v.to_json()).collect()),
                    );
                    JsonValue::Object(map)
                }
                EnumFields::Named(named_fields) => {
                    let mut map = serde_json::Map::new();
                    let inner: serde_json::Map<String, JsonValue> = named_fields
                        .iter()
                        .map(|(name, value)| (name.clone(), value.to_json()))
                        .collect();
                    map.insert(variant.clone(), JsonValue::Object(inner));
                    JsonValue::Object(map)
                }
            },
            DynamicValue::OpaqueBytes { display, .. } => JsonValue::String(display.clone()),
        }
    }
}

/// Helper to serialize a DynamicValue to bytes for sorting.
fn serialize_to_bytes(value: &DynamicValue) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    value.serialize(&mut bytes)?;
    Ok(bytes)
}

impl BorshSerialize for DynamicValue {
    fn serialize<W: Write>(&self, writer: &mut W) -> std::io::Result<()> {
        match self {
            // Primitives - delegate directly to borsh
            DynamicValue::Bool(v) => v.serialize(writer),
            DynamicValue::I8(v) => v.serialize(writer),
            DynamicValue::I16(v) => v.serialize(writer),
            DynamicValue::I32(v) => v.serialize(writer),
            DynamicValue::I64(v) => v.serialize(writer),
            DynamicValue::I128(v) => v.serialize(writer),
            DynamicValue::U8(v) => v.serialize(writer),
            DynamicValue::U16(v) => v.serialize(writer),
            DynamicValue::U32(v) => v.serialize(writer),
            DynamicValue::U64(v) => v.serialize(writer),
            DynamicValue::U128(v) => v.serialize(writer),
            DynamicValue::String(v) => v.serialize(writer),

            // Vector - borsh Vec<T> serializes as u32 length + elements
            DynamicValue::Vector(elements) => elements.serialize(writer),

            // Option - borsh Option<T> serializes as 0/1 tag + value
            DynamicValue::Option(opt) => opt.serialize(writer),

            // Map - borsh serializes as u32 length + sorted key-value pairs
            // Per Borsh spec, unordered containers must be sorted lexicographically by key
            DynamicValue::Map(entries) => {
                let len = u32::try_from(entries.len())
                    .map_err(|_| Error::other("Map length exceeds u32"))?;
                len.serialize(writer)?;
                // Sort by serialized key bytes for canonical encoding
                let mut sorted: Vec<_> = entries
                    .iter()
                    .map(|(k, v)| Ok((serialize_to_bytes(k)?, k, v)))
                    .collect::<std::io::Result<Vec<_>>>()?;
                sorted.sort_by(|a, b| a.0.cmp(&b.0));
                for (_, key, value) in sorted {
                    key.serialize(writer)?;
                    value.serialize(writer)?;
                }
                Ok(())
            }

            // Set - borsh serializes as u32 length + sorted elements
            // Per Borsh spec, unordered containers must be sorted lexicographically
            DynamicValue::Set(elements) => {
                let len = u32::try_from(elements.len())
                    .map_err(|_| Error::other("Set length exceeds u32"))?;
                len.serialize(writer)?;
                // Sort by serialized bytes for canonical encoding
                let mut sorted: Vec<_> = elements
                    .iter()
                    .map(|elem| Ok((serialize_to_bytes(elem)?, elem)))
                    .collect::<std::io::Result<Vec<_>>>()?;
                sorted.sort_by(|a, b| a.0.cmp(&b.0));
                for (_, elem) in sorted {
                    elem.serialize(writer)?;
                }
                Ok(())
            }

            // Array - fixed size, NO length prefix (can't use Vec::serialize)
            DynamicValue::Array(elements) => {
                for elem in elements {
                    elem.serialize(writer)?;
                }
                Ok(())
            }

            // Tuple - concatenated elements, no prefix (no borsh type for heterogeneous tuples)
            DynamicValue::Tuple(elements) => {
                for elem in elements {
                    elem.serialize(writer)?;
                }
                Ok(())
            }

            // Struct - fields in declaration order, no prefix
            DynamicValue::Struct { fields, .. } => {
                for (_, value) in fields {
                    value.serialize(writer)?;
                }
                Ok(())
            }

            // Enum - u8 variant index + variant fields
            DynamicValue::Enum {
                variant_index,
                fields,
                ..
            } => {
                variant_index.serialize(writer)?;
                match fields {
                    EnumFields::Unit => Ok(()),
                    EnumFields::Tuple(values) => {
                        for v in values {
                            v.serialize(writer)?;
                        }
                        Ok(())
                    }
                    EnumFields::Named(named) => {
                        for (_, v) in named {
                            v.serialize(writer)?;
                        }
                        Ok(())
                    }
                }
            }

            // OpaqueBytes - pre-serialized, write as-is
            DynamicValue::OpaqueBytes { bytes, .. } => writer.write_all(bytes),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use borsh::to_vec;
    use serde_json::json;

    #[test]
    fn to_json_bool() {
        assert_eq!(DynamicValue::Bool(true).to_json(), json!(true));
        assert_eq!(DynamicValue::Bool(false).to_json(), json!(false));
    }

    #[test]
    fn to_json_signed_integers() {
        assert_eq!(DynamicValue::I8(-128).to_json(), json!(-128));
        assert_eq!(DynamicValue::I16(-32768).to_json(), json!(-32768));
        assert_eq!(
            DynamicValue::I32(-2147483648).to_json(),
            json!(-2147483648_i64)
        );
        assert_eq!(
            DynamicValue::I64(-9223372036854775808).to_json(),
            json!("-9223372036854775808")
        );
        // i64/i128 are serialized as strings to preserve integer precision in JavaScript.
        assert_eq!(
            DynamicValue::I128(-170141183460469231731687303715884105728).to_json(),
            json!("-170141183460469231731687303715884105728")
        );
    }

    #[test]
    fn to_json_unsigned_integers() {
        assert_eq!(DynamicValue::U8(255).to_json(), json!(255));
        assert_eq!(DynamicValue::U16(65535).to_json(), json!(65535));
        assert_eq!(
            DynamicValue::U32(4294967295_u32).to_json(),
            json!(4294967295_u64)
        );
        assert_eq!(
            DynamicValue::U64(18446744073709551615_u64).to_json(),
            json!("18446744073709551615")
        );
        // u64/u128 are serialized as strings to preserve integer precision in JavaScript.
        assert_eq!(
            DynamicValue::U128(340282366920938463463374607431768211455).to_json(),
            json!("340282366920938463463374607431768211455")
        );
    }

    #[test]
    fn to_json_string() {
        assert_eq!(
            DynamicValue::String("hello".to_string()).to_json(),
            json!("hello")
        );
        assert_eq!(DynamicValue::String(String::new()).to_json(), json!(""));
    }

    #[test]
    fn to_json_array() {
        let arr = DynamicValue::Array(vec![
            DynamicValue::U32(1),
            DynamicValue::U32(2),
            DynamicValue::U32(3),
        ]);
        assert_eq!(arr.to_json(), json!([1, 2, 3]));
    }

    #[test]
    fn to_json_vector() {
        let vec = DynamicValue::Vector(vec![
            DynamicValue::String("a".to_string()),
            DynamicValue::String("b".to_string()),
        ]);
        assert_eq!(vec.to_json(), json!(["a", "b"]));
    }

    #[test]
    fn to_json_tuple() {
        let tuple = DynamicValue::Tuple(vec![
            DynamicValue::Bool(true),
            DynamicValue::U64(42),
            DynamicValue::String("test".to_string()),
        ]);
        assert_eq!(tuple.to_json(), json!([true, "42", "test"]));
    }

    #[test]
    fn to_json_option() {
        assert_eq!(DynamicValue::Option(None).to_json(), json!(null));
        assert_eq!(
            DynamicValue::Option(Some(Box::new(DynamicValue::U64(42)))).to_json(),
            json!("42")
        );
    }

    #[test]
    fn to_json_struct() {
        let s = DynamicValue::Struct {
            type_name: "Player".to_string(),
            fields: vec![
                (
                    "name".to_string(),
                    DynamicValue::String("Alice".to_string()),
                ),
                ("score".to_string(), DynamicValue::U64(100)),
            ],
        };
        assert_eq!(s.to_json(), json!({"name": "Alice", "score": "100"}));
    }

    #[test]
    fn to_json_enum_unit() {
        let e = DynamicValue::Enum {
            type_name: "Status".to_string(),
            variant: "Active".to_string(),
            variant_index: 0,
            fields: EnumFields::Unit,
        };
        assert_eq!(e.to_json(), json!("Active"));
    }

    #[test]
    fn to_json_enum_tuple() {
        let e = DynamicValue::Enum {
            type_name: "Message".to_string(),
            variant: "Move".to_string(),
            variant_index: 1,
            fields: EnumFields::Tuple(vec![DynamicValue::I32(10), DynamicValue::I32(20)]),
        };
        assert_eq!(e.to_json(), json!({"Move": [10, 20]}));
    }

    #[test]
    fn to_json_enum_named() {
        let e = DynamicValue::Enum {
            type_name: "Event".to_string(),
            variant: "Transfer".to_string(),
            variant_index: 2,
            fields: EnumFields::Named(vec![
                (
                    "from".to_string(),
                    DynamicValue::String("alice".to_string()),
                ),
                ("to".to_string(), DynamicValue::String("bob".to_string())),
                ("amount".to_string(), DynamicValue::U64(100)),
            ]),
        };
        assert_eq!(
            e.to_json(),
            json!({"Transfer": {"from": "alice", "to": "bob", "amount": "100"}})
        );
    }

    #[test]
    fn to_json_nested_struct() {
        let inner = DynamicValue::Struct {
            type_name: "Item".to_string(),
            fields: vec![
                ("id".to_string(), DynamicValue::U64(1)),
                (
                    "name".to_string(),
                    DynamicValue::String("sword".to_string()),
                ),
            ],
        };
        let outer = DynamicValue::Struct {
            type_name: "Player".to_string(),
            fields: vec![
                ("name".to_string(), DynamicValue::String("Hero".to_string())),
                ("inventory".to_string(), DynamicValue::Vector(vec![inner])),
            ],
        };
        assert_eq!(
            outer.to_json(),
            json!({
                "name": "Hero",
                "inventory": [{"id": "1", "name": "sword"}]
            })
        );
    }

    #[test]
    fn to_json_option_of_struct() {
        let s = DynamicValue::Struct {
            type_name: "Player".to_string(),
            fields: vec![("score".to_string(), DynamicValue::U64(50))],
        };
        let some = DynamicValue::Option(Some(Box::new(s)));
        assert_eq!(some.to_json(), json!({"score": "50"}));
    }

    #[test]
    fn to_json_empty_array() {
        assert_eq!(DynamicValue::Array(vec![]).to_json(), json!([]));
    }

    #[test]
    fn to_json_empty_vector() {
        assert_eq!(DynamicValue::Vector(vec![]).to_json(), json!([]));
    }

    #[test]
    fn to_json_empty_tuple() {
        assert_eq!(DynamicValue::Tuple(vec![]).to_json(), json!([]));
    }

    #[test]
    fn to_json_empty_struct() {
        let s = DynamicValue::Struct {
            type_name: "Empty".to_string(),
            fields: vec![],
        };
        assert_eq!(s.to_json(), json!({}));
    }

    #[test]
    fn to_json_opaque_bytes_uses_display() {
        let value = DynamicValue::OpaqueBytes {
            type_name: "GvmComponentId".to_string(),
            display: "grd@example".to_string(),
            bytes: vec![1, 2, 3],
        };
        assert_eq!(value.to_json(), json!("grd@example"));
    }

    #[test]
    fn borsh_serialize_opaque_bytes_writes_raw_bytes() {
        let bytes = vec![0xAA, 0xBB, 0xCC];
        let value = DynamicValue::OpaqueBytes {
            type_name: "GvmComponentId".to_string(),
            display: "grd@example".to_string(),
            bytes: bytes.clone(),
        };
        let encoded = to_vec(&value).expect("OpaqueBytes should serialize");
        assert_eq!(encoded, bytes);
    }
}
