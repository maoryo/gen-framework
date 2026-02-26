use gen_contract_metadata::abi::abi_v1::PrimitiveType;
use gen_system_types::SystemType;

/// Owned, fully resolved type tree.
///
/// This variant space contains no unresolved `Named`/`Imported` references and
/// owns its data, so downstream code can traverse it without carrying a
/// resolver.
#[derive(Debug, Clone)]
pub(crate) enum ResolvedTypeTree {
    Primitive(PrimitiveType),
    Array {
        inner: Box<ResolvedTypeTree>,
        length: u32,
    },
    Vector(Box<ResolvedTypeTree>),
    Tuple(Vec<ResolvedTypeTree>),
    Option(Box<ResolvedTypeTree>),
    Map {
        key: Box<ResolvedTypeTree>,
        value: Box<ResolvedTypeTree>,
    },
    Set(Box<ResolvedTypeTree>),
    Struct {
        type_name: String,
        fields: Vec<ResolvedStructField>,
    },
    Enum {
        type_name: String,
        variants: Vec<ResolvedEnumVariant>,
    },
    /// System type that accepts a human-readable string (e.g., bech32m) as JSON input.
    /// Uses dedicated system-type logic for both JSON parse and Borsh decode paths.
    StringParsable {
        system_type: SystemType,
        type_name: String,
    },
}

/// Resolved struct field with owned name and type.
#[derive(Debug, Clone)]
pub(crate) struct ResolvedStructField {
    pub name: String,
    pub r#type: ResolvedTypeTree,
}

/// Resolved enum variant.
#[derive(Debug, Clone)]
pub(crate) struct ResolvedEnumVariant {
    pub name: String,
    pub fields: ResolvedEnumFields,
}

/// Resolved enum fields.
#[derive(Debug, Clone)]
pub(crate) enum ResolvedEnumFields {
    Unit,
    Tuple(Vec<ResolvedTypeTree>),
    Named(Vec<ResolvedStructField>),
}
