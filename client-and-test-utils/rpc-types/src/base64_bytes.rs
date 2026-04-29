//! Wire-format type for base64-encoded bytes.
//!
//! On the JSON-RPC wire, binary data is encoded as base64 strings. Internally
//! the value is stored as `bytes::Bytes` for zero-copy sharing.

use base64::{Engine as _, engine::general_purpose::STANDARD};
use bytes::Bytes;
use schemars::{
    JsonSchema,
    r#gen::SchemaGenerator,
    schema::{InstanceType, Schema, SchemaObject},
};
use serde::{Deserialize, Serialize, de};
use std::fmt;
use thiserror::Error;

/// Error type for base64 validation.
#[derive(Debug, Error, Clone, PartialEq, Eq, defmt::Format)]
pub enum Base64ValidationError {
    #[error("base64 value cannot be empty")]
    Empty,
    #[error("invalid base64 value: {0}")]
    InvalidFormat(String),
}

/// Base64-encoded bytes on the wire that remain `Bytes` internally.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Base64Bytes(Bytes);

impl JsonSchema for Base64Bytes {
    fn schema_name() -> String {
        "Base64Bytes".to_string()
    }

    fn json_schema(_gen: &mut SchemaGenerator) -> Schema {
        SchemaObject {
            metadata: Some(Box::new(schemars::schema::Metadata {
                description: Some("Arbitrary binary data encoded as a base64 string.".to_string()),
                ..Default::default()
            })),
            instance_type: Some(InstanceType::String.into()),
            format: Some("byte".to_string()),
            ..Default::default()
        }
        .into()
    }
}

impl Base64Bytes {
    pub fn new(bytes: Bytes) -> Self {
        Self(bytes)
    }

    pub fn as_bytes(&self) -> &Bytes {
        &self.0
    }

    /// Converts the wrapper into the underlying `Bytes`.
    pub fn into_bytes(self) -> Bytes {
        self.0
    }
}

impl From<Bytes> for Base64Bytes {
    fn from(value: Bytes) -> Self {
        Self(value)
    }
}

impl From<&[u8]> for Base64Bytes {
    fn from(value: &[u8]) -> Self {
        Self(Bytes::copy_from_slice(value))
    }
}

impl From<Vec<u8>> for Base64Bytes {
    fn from(value: Vec<u8>) -> Self {
        Self(Bytes::from(value))
    }
}

impl TryFrom<String> for Base64Bytes {
    type Error = Base64ValidationError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::try_from(value.as_str())
    }
}

impl TryFrom<&str> for Base64Bytes {
    type Error = Base64ValidationError;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        if value.is_empty() {
            return Err(Base64ValidationError::Empty);
        }
        STANDARD
            .decode(value)
            .map(Bytes::from)
            .map(Self)
            .map_err(|e| Base64ValidationError::InvalidFormat(e.to_string()))
    }
}

impl From<Base64Bytes> for Bytes {
    fn from(value: Base64Bytes) -> Self {
        value.0
    }
}

impl AsRef<[u8]> for Base64Bytes {
    fn as_ref(&self) -> &[u8] {
        self.0.as_ref()
    }
}

impl Serialize for Base64Bytes {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        if serializer.is_human_readable() {
            let encoded = STANDARD.encode(self.0.as_ref());
            serializer.serialize_str(&encoded)
        } else {
            serializer.serialize_bytes(self.0.as_ref())
        }
    }
}

impl<'de> Deserialize<'de> for Base64Bytes {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        if deserializer.is_human_readable() {
            struct Base64Visitor;

            impl<'de> de::Visitor<'de> for Base64Visitor {
                type Value = Base64Bytes;

                fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                    formatter.write_str("a base64-encoded string")
                }

                fn visit_str<E>(self, v: &str) -> Result<Self::Value, E>
                where
                    E: de::Error,
                {
                    STANDARD
                        .decode(v)
                        .map(Bytes::from)
                        .map(Base64Bytes)
                        .map_err(|err| E::custom(format!("invalid base64 string: {err}")))
                }

                fn visit_string<E>(self, v: String) -> Result<Self::Value, E>
                where
                    E: de::Error,
                {
                    self.visit_str(&v)
                }

                fn visit_borrowed_str<E>(self, v: &'de str) -> Result<Self::Value, E>
                where
                    E: de::Error,
                {
                    self.visit_str(v)
                }
            }

            deserializer.deserialize_str(Base64Visitor)
        } else {
            struct BytesVisitor;

            impl<'de> de::Visitor<'de> for BytesVisitor {
                type Value = Base64Bytes;

                fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                    formatter.write_str("raw bytes")
                }

                fn visit_bytes<E>(self, v: &[u8]) -> Result<Self::Value, E>
                where
                    E: de::Error,
                {
                    Ok(Base64Bytes::from(v))
                }

                fn visit_borrowed_bytes<E>(self, v: &'de [u8]) -> Result<Self::Value, E>
                where
                    E: de::Error,
                {
                    self.visit_bytes(v)
                }

                fn visit_byte_buf<E>(self, v: Vec<u8>) -> Result<Self::Value, E>
                where
                    E: de::Error,
                {
                    Ok(Base64Bytes::from(v))
                }
            }

            deserializer.deserialize_bytes(BytesVisitor)
        }
    }
}
