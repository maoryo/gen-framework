//! Wire-format types for u128 values serialized as decimal strings.
//!
//! JSON always carries large integers as strings to preserve precision and avoid
//! unsafe JSON number handling in clients (JavaScript `Number` loses precision
//! beyond 2^53). Types in this module all serialize to JSON strings (e.g., `"12345"`)
//! and reject numeric inputs during deserialization.

use schemars::{
    JsonSchema,
    r#gen::SchemaGenerator,
    schema::{InstanceType, Metadata, Schema, SchemaObject, StringValidation},
};
use serde::{Deserialize, Serialize, de};
use std::fmt;

/// A u128 value that serializes as a decimal string.
///
/// Deserialization expects a string and rejects numeric inputs
/// to ensure the caller does not lose precision.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default, defmt::Format)]
pub struct U128String(u128);

impl U128String {
    pub fn new(value: u128) -> Self {
        Self(value)
    }

    /// Returns the inner u128 value.
    pub fn value(&self) -> u128 {
        self.0
    }
}

impl From<u128> for U128String {
    fn from(value: u128) -> Self {
        Self(value)
    }
}

impl From<u64> for U128String {
    fn from(value: u64) -> Self {
        Self(u128::from(value))
    }
}

impl From<U128String> for u128 {
    fn from(value: U128String) -> Self {
        value.0
    }
}

impl Serialize for U128String {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(&self.0.to_string())
    }
}

impl<'de> Deserialize<'de> for U128String {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        struct U128StringVisitor;

        impl<'de> de::Visitor<'de> for U128StringVisitor {
            type Value = U128String;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a string representing a decimal u128")
            }

            fn visit_str<E>(self, v: &str) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                v.parse::<u128>()
                    .map(U128String)
                    .map_err(|_| E::custom("invalid string, expected decimal u128"))
            }

            fn visit_borrowed_str<E>(self, v: &'de str) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                self.visit_str(v)
            }

            fn visit_string<E>(self, v: String) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                self.visit_str(&v)
            }
        }

        deserializer.deserialize_str(U128StringVisitor)
    }
}

impl JsonSchema for U128String {
    fn schema_name() -> String {
        "U128String".to_string()
    }

    fn json_schema(_gen: &mut SchemaGenerator) -> Schema {
        let mut obj = SchemaObject {
            instance_type: Some(InstanceType::String.into()),
            string: Some(Box::new(StringValidation {
                min_length: Some(1),
                max_length: None,
                pattern: Some(r"^[0-9]+$".to_string()),
            })),
            ..Default::default()
        };
        obj.metadata = Some(Box::new(Metadata {
            title: Some("U128String".to_string()),
            description: Some(
                "A u128 value serialized as a decimal string to preserve precision.".to_string(),
            ),
            ..Default::default()
        }));
        obj.into()
    }
}

/// Block index serialized as a decimal string.
///
/// This is a dedicated type (rather than reusing `U128String` directly) so the schema and API
/// are explicit about where a value represents a block index.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Default,
    Serialize,
    Deserialize,
    JsonSchema,
)]
#[serde(transparent)]
pub struct BlockIndex(U128String);

impl BlockIndex {
    /// Returns the inner numeric value.
    pub fn value(&self) -> u128 {
        self.0.value()
    }
}

impl From<u128> for BlockIndex {
    fn from(value: u128) -> Self {
        Self(U128String::from(value))
    }
}

impl From<u64> for BlockIndex {
    fn from(value: u64) -> Self {
        Self(U128String::from(value))
    }
}

impl From<BlockIndex> for u128 {
    fn from(value: BlockIndex) -> Self {
        value.value()
    }
}

/// Amount in base units.
///
/// JSON always carries amounts as a string to preserve precision and avoid
/// unsafe JSON number handling in clients. This type serializes to a
/// JSON string (e.g., `"12345"`). Deserialization expects a string and
/// rejects numeric inputs to ensure the caller does not lose precision.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(transparent)]
pub struct Amount(U128String);

impl Amount {
    /// Returns the inner numeric value.
    pub fn value(&self) -> u128 {
        self.0.value()
    }
}

impl From<u128> for Amount {
    fn from(value: u128) -> Self {
        Self(U128String::new(value))
    }
}

impl From<u64> for Amount {
    fn from(value: u64) -> Self {
        Self(U128String::new(u128::from(value)))
    }
}

impl From<Amount> for u128 {
    fn from(value: Amount) -> Self {
        value.0.value()
    }
}
