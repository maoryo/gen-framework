//! Macro for defining integer types that serialize as decimal strings.
//!
//! JSON carries large integers as strings to preserve precision and avoid
//! unsafe JSON number handling in clients.

/// Defines a newtype over an integer that serializes to/from a JSON decimal string.
#[macro_export]
macro_rules! define_numeric_string {
    (
        $(#[$meta:meta])*
        $vis:vis struct $Name:ident($inner:ty);
    ) => {
        $(#[$meta])*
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
            borsh::BorshSerialize,
            borsh::BorshDeserialize,
        )]
        $vis struct $Name($inner);

        impl $Name {
            $vis fn new(value: $inner) -> Self {
                Self(value)
            }

            $vis fn value(&self) -> $inner {
                self.0
            }
        }

        impl From<$inner> for $Name {
            fn from(value: $inner) -> Self {
                Self(value)
            }
        }

        impl From<$Name> for $inner {
            fn from(value: $Name) -> Self {
                value.0
            }
        }

        impl serde::Serialize for $Name {
            fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
            where
                S: serde::Serializer,
            {
                serializer.serialize_str(&self.0.to_string())
            }
        }

        impl<'de> serde::Deserialize<'de> for $Name {
            fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
            where
                D: serde::Deserializer<'de>,
            {
                struct Visitor;

                impl<'de> serde::de::Visitor<'de> for Visitor {
                    type Value = $Name;

                    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                        write!(f, "a string representing a decimal {}", stringify!($inner))
                    }

                    fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<Self::Value, E> {
                        v.parse::<$inner>()
                            .map($Name)
                            .map_err(|_| E::custom(
                                concat!("invalid string, expected decimal ", stringify!($inner))
                            ))
                    }

                    fn visit_borrowed_str<E: serde::de::Error>(
                        self,
                        v: &'de str,
                    ) -> Result<Self::Value, E> {
                        self.visit_str(v)
                    }

                    fn visit_string<E: serde::de::Error>(
                        self,
                        v: String,
                    ) -> Result<Self::Value, E> {
                        self.visit_str(&v)
                    }
                }

                deserializer.deserialize_str(Visitor)
            }
        }

        impl schemars::JsonSchema for $Name {
            fn schema_name() -> String {
                stringify!($Name).to_string()
            }

            fn json_schema(
                _gen: &mut schemars::r#gen::SchemaGenerator,
            ) -> schemars::schema::Schema {
                let mut obj = schemars::schema::SchemaObject {
                    instance_type: Some(schemars::schema::InstanceType::String.into()),
                    string: Some(Box::new(schemars::schema::StringValidation {
                        min_length: Some(1),
                        max_length: None,
                        pattern: Some(r"^[0-9]+$".to_string()),
                    })),
                    ..Default::default()
                };
                obj.metadata = Some(Box::new(schemars::schema::Metadata {
                    title: Some(stringify!($Name).to_string()),
                    description: Some(format!(
                        "A {} value serialized as a decimal string to preserve precision.",
                        stringify!($inner),
                    )),
                    ..Default::default()
                }));
                obj.into()
            }
        }
    };
}
