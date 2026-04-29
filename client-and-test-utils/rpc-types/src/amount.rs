//! RPC amount type.

use crate::u128_string::U128String;
use borsh::{BorshDeserialize, BorshSerialize};
use schemars::{
    JsonSchema,
    r#gen::SchemaGenerator,
    schema::{InstanceType, Schema, SchemaObject, StringValidation},
};
use serde::{Deserialize, Serialize};
use vm_primitives::Amount as VmAmount;

/// Amount in base units.
///
/// JSON always carries amounts as a string to preserve precision and avoid
/// unsafe JSON number handling in clients. This type serializes to a
/// JSON string (e.g., `"12345"`). Deserialization expects a string and
/// rejects numeric inputs to ensure the caller does not lose precision.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    BorshSerialize,
    BorshDeserialize,
    Serialize,
    Deserialize,
)]
#[serde(transparent)]
pub struct Amount(U128String);

impl JsonSchema for Amount {
    fn schema_name() -> String {
        "Amount".to_owned()
    }

    fn json_schema(_generator: &mut SchemaGenerator) -> Schema {
        let mut schema = SchemaObject {
            instance_type: Some(InstanceType::String.into()),
            string: Some(Box::new(StringValidation {
                min_length: Some(1),
                max_length: None,
                pattern: Some(r"^[0-9]+$".to_owned()),
            })),
            ..Default::default()
        };
        schema.metadata = Some(Box::new(schemars::schema::Metadata {
            title: Some("Amount".to_owned()),
            description: Some(
                "An amount value serialized as a decimal string to preserve precision.".to_owned(),
            ),
            ..Default::default()
        }));
        schema.into()
    }
}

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

impl From<VmAmount> for Amount {
    fn from(value: VmAmount) -> Self {
        Self::from(u128::from(value))
    }
}

impl From<Amount> for u128 {
    fn from(value: Amount) -> Self {
        value.0.value()
    }
}

impl From<Amount> for VmAmount {
    fn from(value: Amount) -> Self {
        Self::new(value.0.value())
    }
}

#[cfg(test)]
mod tests {
    use super::Amount;
    use schemars::schema_for;

    #[test]
    fn amount_json_schema_uses_public_amount_name() {
        let schema = schema_for!(Amount);
        let schema_json =
            serde_json::to_value(&schema).expect("schema serialization should succeed");

        assert_eq!(
            schema_json
                .pointer("/title")
                .and_then(serde_json::Value::as_str),
            Some("Amount")
        );
        assert_eq!(
            schema_json
                .pointer("/type")
                .and_then(serde_json::Value::as_str),
            Some("string")
        );
    }
}
