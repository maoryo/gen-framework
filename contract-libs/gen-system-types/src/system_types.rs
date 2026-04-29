//! System types that are available to contracts via the `genie` crate.
//!
//! This module provides the single source of truth for system types used in
//! contract ABIs. Both `gen-macros` (ABI generation) and `client-sdk-macros`
//! (client code generation) consume this list.
//!
//! This module also provides the ABI layouts for these types, used by both
//! `gen-macros` (compile-time ABI generation) and `dynamic-codecs` (runtime
//! encoding/decoding).

use std::str::FromStr;

use borsh::BorshDeserialize;
use gen_contract_metadata::DescribeAbi;
use strum::VariantArray;
use strum_macros::{AsRefStr, EnumString, VariantArray as VariantArrayDerive};

use gen_contract_metadata::abi::abi_v1::{AbiTypeDefinition, AbiValueType, CONTRACT_REF_SEPARATOR};
use gen_types::{
    AmountInSubunits, CallerIdentity, ComponentOwner, EntityId, GenieError, GvmContract, GvmError,
};
use vm_primitives::gvm::{
    ComponentTypeIndex, ContractVersion, DefaultGvmOrigin, GvmComponentCodeId, GvmComponentHeader,
    GvmComponentId, GvmComponentIndex, GvmContractCodeId, GvmPushIndex, VmBytes,
};

/// All system types available to contracts via the `genie` crate.
///
/// This enum is the authoritative source for:
/// - `gen-macros`: Which types have known ABI layouts
/// - `client-sdk-macros`: Which imported types are valid
/// - `client-sdk`: Which types must be re-exported
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, AsRefStr, EnumString, VariantArrayDerive)]
pub enum SystemType {
    /// Amount in subunits (u128).
    AmountInSubunits,
    /// Entity identifier (32-byte array).
    EntityId,
    /// GVM component identifier.
    GvmComponentId,
    /// GVM component header.
    GvmComponentHeader,
    /// GVM component index (specified or unspecified).
    GvmComponentIndex,
    /// GVM push index (u32).
    GvmPushIndex,
    /// GVM root component identifier.
    GvmContract,
    /// GVM contract code identifier (pusher_entity + push_index).
    GvmContractCodeId,
    /// contract version (latest or specific).
    ContractVersion,
    /// Code identifier (32-byte array).
    GvmComponentCodeId,
    /// Role index (u32).
    ComponentTypeIndex,
    /// Caller identity (component or external signer).
    CallerIdentity,
    /// Component owner identity (component, explicit signer, or canonical signer).
    ComponentOwner,
    /// Default GVM origin (entity ID).
    DefaultGvmOrigin,
    /// Genie error type.
    GenieError,
    /// Genie result type (generic, Result<T, GenieError>).
    GenieResult,
    /// Callback result type (generic, Result<T, GvmError>).
    CallbackResult,
    /// Gvm error type.
    GvmError,
    /// Vm bytes type.
    VmBytes,
}

/// Prefix for all system type paths.
const GENIE_PREFIX: &str = "genie::";

impl SystemType {
    /// Returns the simple type name (e.g., "AmountInSubunits").
    pub fn name(&self) -> &str {
        self.as_ref()
    }

    /// Returns the full path in the `genie` crate (e.g., "genie::AmountInSubunits").
    ///
    /// Note: This allocates a new String. For repeated use, consider caching the result.
    pub fn path(&self) -> String {
        format!("{}{}", GENIE_PREFIX, self.name())
    }

    /// Returns the ABI type definition for this system type, or `None` for generic types.
    ///
    /// The definition contains both the type name and its structural layout.
    /// Field types within the layout use `Named(...)` references rather than
    /// inlining nested layouts — consumers should use [`collect_definitions`]
    /// to gather all transitively referenced definitions.
    ///
    /// `GenieResult` is generic (`Result<T, GenieError>`) and has no fixed definition.
    ///
    /// [`collect_definitions`]: gen_contract_metadata::DescribeAbi::collect_definitions
    pub fn definition(&self) -> Option<AbiTypeDefinition> {
        match self {
            SystemType::AmountInSubunits => {
                with_public_name(AmountInSubunits::describe().definition, self.name())
            }
            SystemType::EntityId => EntityId::describe().definition,
            SystemType::GvmComponentId => GvmComponentId::describe().definition,
            SystemType::GvmComponentHeader => GvmComponentHeader::describe().definition,
            SystemType::GvmComponentIndex => GvmComponentIndex::describe().definition,
            SystemType::GvmPushIndex => GvmPushIndex::describe().definition,
            SystemType::GvmContract => GvmContract::describe().definition,
            SystemType::GvmContractCodeId => GvmContractCodeId::describe().definition,
            SystemType::ContractVersion => ContractVersion::describe().definition,
            SystemType::GvmComponentCodeId => GvmComponentCodeId::describe().definition,
            SystemType::ComponentTypeIndex => ComponentTypeIndex::describe().definition,
            SystemType::CallerIdentity => {
                with_public_name(CallerIdentity::describe().definition, self.name())
            }
            SystemType::ComponentOwner => ComponentOwner::describe().definition,
            SystemType::DefaultGvmOrigin => DefaultGvmOrigin::describe().definition,
            SystemType::GenieError => GenieError::describe().definition,
            SystemType::GenieResult => None,
            SystemType::CallbackResult => None,
            SystemType::GvmError => GvmError::describe().definition,
            SystemType::VmBytes => VmBytes::describe().definition,
        }
    }

    /// Returns the fully-expanded ABI layout for this system type, or `None` for
    /// generic types.
    ///
    /// All `Named(...)` references are recursively inlined so the returned layout
    /// is self-contained down to primitives. This is used by `builtin-component-macros`
    /// and `dynamic-codecs` to produce ABI descriptions that do not require external
    /// type resolution.
    pub fn expanded_layout(&self) -> Option<AbiValueType> {
        let def = self.definition()?;
        let all_definitions = self.collect_all_definitions();
        Some(def.def.resolve_named_types(&all_definitions))
    }

    /// Returns the ABI layout for this system type, or `None` for generic types.
    ///
    /// This is a convenience that extracts the `def` field from [`definition`](Self::definition).
    /// The layout may contain `Named(...)` references to other types.
    pub fn layout(&self) -> Option<AbiValueType> {
        self.definition().map(|d| d.def)
    }

    /// Collects all type definitions transitively referenced by this system type.
    fn collect_all_definitions(&self) -> Vec<AbiTypeDefinition> {
        let mut collector = std::collections::BTreeMap::new();
        match self {
            SystemType::AmountInSubunits => AmountInSubunits::collect_definitions(&mut collector),
            SystemType::EntityId => EntityId::collect_definitions(&mut collector),
            SystemType::GvmComponentId => GvmComponentId::collect_definitions(&mut collector),
            SystemType::GvmComponentHeader => {
                GvmComponentHeader::collect_definitions(&mut collector);
            }
            SystemType::GvmComponentIndex => {
                GvmComponentIndex::collect_definitions(&mut collector);
            }
            SystemType::GvmPushIndex => GvmPushIndex::collect_definitions(&mut collector),
            SystemType::GvmContract => GvmContract::collect_definitions(&mut collector),
            SystemType::GvmContractCodeId => {
                GvmContractCodeId::collect_definitions(&mut collector);
            }
            SystemType::ContractVersion => {
                ContractVersion::collect_definitions(&mut collector);
            }
            SystemType::GvmComponentCodeId => {
                GvmComponentCodeId::collect_definitions(&mut collector);
            }
            SystemType::ComponentTypeIndex => {
                ComponentTypeIndex::collect_definitions(&mut collector);
            }
            SystemType::CallerIdentity => CallerIdentity::collect_definitions(&mut collector),
            SystemType::ComponentOwner => ComponentOwner::collect_definitions(&mut collector),
            SystemType::DefaultGvmOrigin => DefaultGvmOrigin::collect_definitions(&mut collector),
            SystemType::GenieError => GenieError::collect_definitions(&mut collector),
            SystemType::GenieResult => {}
            SystemType::CallbackResult => {}
            SystemType::GvmError => GvmError::collect_definitions(&mut collector),
            SystemType::VmBytes => VmBytes::collect_definitions(&mut collector),
        }
        collector.into_values().collect()
    }

    /// Returns whether this system type has an ABI layout.
    ///
    /// Generic types like `GenieResult` return `false`.
    pub const fn has_layout(&self) -> bool {
        !matches!(self, SystemType::GenieResult | SystemType::CallbackResult)
    }

    /// Finds a system type by its full path.
    ///
    /// # Arguments
    ///
    /// * `path` - The full path (e.g., "genie::AmountInSubunits")
    ///
    /// # Returns
    ///
    /// The system type if found, or `None` if not a known system type.
    pub fn from_path(path: &str) -> Option<SystemType> {
        path.strip_prefix(GENIE_PREFIX)?.parse().ok()
    }

    /// Returns whether this system type can be parsed from a human-readable string
    /// (e.g., a bech32m address) instead of requiring the full nested JSON layout.
    pub fn supports_string_parsing(&self) -> bool {
        matches!(self, SystemType::GvmComponentId)
    }

    /// Parse a human-readable string into Borsh bytes.
    /// Returns an error string if parsing or serialization fails.
    ///
    /// Example use case: the CLI receives a `grd@...` component address string from the user,
    /// but contract calls require Borsh-encoded bytes on the wire.
    pub fn parse_string_to_borsh(&self, s: &str) -> Result<Vec<u8>, String> {
        match self {
            SystemType::GvmComponentId => {
                let id = GvmComponentId::from_str(s)
                    .map_err(|e| format!("invalid GvmComponentId: {e}"))?;
                borsh::to_vec(&id).map_err(|e| format!("Borsh serialization failed: {e}"))
            }
            _ => Err(format!("string parsing not supported for {}", self.name())),
        }
    }

    /// Format Borsh bytes into a human-readable string.
    /// Returns an error string if deserialization or formatting fails.
    ///
    /// Example use case: RPC/event payloads contain Borsh bytes, but the CLI/UI should display
    /// a readable `grd@...` component address to users.
    pub fn format_borsh_to_string(&self, bytes: &[u8]) -> Result<String, String> {
        match self {
            SystemType::GvmComponentId => {
                let id = GvmComponentId::try_from_slice(bytes)
                    .map_err(|e| format!("Borsh deserialization failed: {e}"))?;
                Ok(id.to_string())
            }
            _ => Err(format!(
                "string formatting not supported for {}",
                self.name()
            )),
        }
    }
}

fn with_public_name(
    definition: Option<AbiTypeDefinition>,
    public_name: &str,
) -> Option<AbiTypeDefinition> {
    definition.map(|mut abi_definition| {
        abi_definition.name = public_name.into();
        abi_definition
    })
}

// =============================================================================
// Convenience Functions
// =============================================================================

/// Checks if a name is a known system type.
///
/// # Arguments
///
/// * `name` - The simple type name to check
///
/// # Returns
///
/// `true` if the name matches a known system type.
pub fn is_system_type(name: &str) -> bool {
    name.parse::<SystemType>().is_ok()
}

/// Returns an iterator over all system type names.
pub fn system_type_names() -> impl Iterator<Item = &'static str> {
    SystemType::VARIANTS.iter().map(|t| t.name())
}

/// Gets the ABI layout for a system type by name.
///
/// # Arguments
///
/// * `name` - The simple type name (e.g., "AmountInSubunits")
///
/// # Returns
///
/// The ABI value type layout if the type is a known system type with a layout,
/// or `None` if not found or if the type is generic (like `GenieResult<T>`).
pub fn get_layout(name: &str) -> Option<AbiValueType> {
    name.parse::<SystemType>().ok()?.layout()
}

/// Extracts the type name from an import path.
///
/// # Arguments
///
/// * `path` - The full import path (e.g., "genie::AmountInSubunits")
///
/// # Returns
///
/// The type name (e.g., "AmountInSubunits").
pub fn extract_type_name(path: &str) -> &str {
    path.rsplit(CONTRACT_REF_SEPARATOR).next().unwrap_or(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gen_contract_metadata::abi::abi_v1::PrimitiveType;

    #[test]
    fn parse_returns_correct_variant() {
        assert_eq!(
            "AmountInSubunits".parse::<SystemType>().ok(),
            Some(SystemType::AmountInSubunits)
        );
        assert_eq!(
            "GvmComponentId".parse::<SystemType>().ok(),
            Some(SystemType::GvmComponentId)
        );
        assert!("UnknownType".parse::<SystemType>().is_err());
    }

    #[test]
    fn from_path_returns_correct_variant() {
        assert_eq!(
            SystemType::from_path("genie::AmountInSubunits"),
            Some(SystemType::AmountInSubunits)
        );
        assert_eq!(SystemType::from_path("genie::Unknown"), None);
        assert_eq!(SystemType::from_path("other::AmountInSubunits"), None);
    }

    #[test]
    fn name_and_path_are_consistent() {
        for system_type in SystemType::VARIANTS {
            let name = system_type.name();
            let path = system_type.path();

            // Path should end with the name
            assert!(
                path.ends_with(name),
                "Path '{path}' should end with name '{name}'"
            );

            // Path should start with "genie::"
            assert!(
                path.starts_with("genie::"),
                "Path '{path}' should start with 'genie::'"
            );

            // Round-trip through parse
            assert_eq!(
                name.parse::<SystemType>().ok(),
                Some(*system_type),
                "parsing '{name}' should return {system_type:?}"
            );

            // Round-trip through from_path
            assert_eq!(
                SystemType::from_path(&path),
                Some(*system_type),
                "from_path('{path}') should return {system_type:?}"
            );
        }
    }

    #[test]
    fn definition_returns_some_for_non_generic_types() {
        for system_type in SystemType::VARIANTS {
            let def = system_type.definition();
            if !system_type.has_layout() {
                assert!(
                    def.is_none(),
                    "{system_type:?} should not have a definition (it's generic)"
                );
            } else {
                assert!(
                    def.is_some(),
                    "System type {system_type:?} should have a definition"
                );
            }
        }
    }

    #[test]
    fn definition_returns_correct_types() {
        // AmountInSubunits is a newtype wrapping u128
        let amount_def = SystemType::AmountInSubunits
            .definition()
            .expect("should have definition");
        assert_eq!(amount_def.name.as_ref(), "AmountInSubunits");
        if let AbiValueType::Tuple(elements) = amount_def.def {
            assert_eq!(elements.len(), 1);
            assert!(matches!(
                elements[0],
                AbiValueType::Primitive(PrimitiveType::U128)
            ));
        } else {
            panic!(
                "Expected Tuple def for AmountInSubunits, got {:?}",
                amount_def.def
            );
        }

        // ComponentTypeIndex is a newtype wrapping u32
        let component_def = SystemType::ComponentTypeIndex
            .definition()
            .expect("should have definition");
        assert_eq!(component_def.name.as_ref(), "ComponentTypeIndex");
        if let AbiValueType::Tuple(elements) = component_def.def {
            assert_eq!(elements.len(), 1);
            assert!(matches!(
                elements[0],
                AbiValueType::Primitive(PrimitiveType::U32)
            ));
        } else {
            panic!(
                "Expected Tuple def for ComponentTypeIndex, got {:?}",
                component_def.def
            );
        }

        // EntityId is a newtype wrapping H256.
        // With Named references, the definition's layout is Tuple([Named("H256")])
        // rather than deeply-nested inline tuples.
        let entity_def = SystemType::EntityId
            .definition()
            .expect("should have definition");
        assert_eq!(entity_def.name.as_ref(), "EntityId");
        if let AbiValueType::Tuple(elements) = &entity_def.def {
            assert_eq!(elements.len(), 1);
            assert!(
                matches!(&elements[0], AbiValueType::Named(name) if name.as_ref() == "H256"),
                "Expected Named(\"H256\"), got {:?}",
                elements[0]
            );
        } else {
            panic!("Expected Tuple def for EntityId, got {:?}", entity_def.def);
        }

        // CallerIdentity is an enum
        let caller_def = SystemType::CallerIdentity
            .definition()
            .expect("should have definition");
        assert!(matches!(caller_def.def, AbiValueType::Enum(_)));
    }

    #[test]
    fn is_system_type_works() {
        assert!(is_system_type("AmountInSubunits"));
        assert!(is_system_type("GvmComponentId"));
        assert!(is_system_type("GenieError"));
        assert!(!is_system_type("MyCustomType"));
    }

    #[test]
    fn system_type_names_works() {
        let names: Vec<_> = system_type_names().collect();
        assert!(names.contains(&"AmountInSubunits"));
        assert!(names.contains(&"GvmComponentId"));
        assert!(names.contains(&"GenieError"));
        assert!(names.contains(&"GvmError"));
    }

    #[test]
    fn get_layout_works() {
        assert!(get_layout("AmountInSubunits").is_some());
        assert!(get_layout("GenieResult").is_none());
        assert!(get_layout("UnknownType").is_none());
    }

    #[test]
    fn expanded_layout_returns_some_for_non_generic_types() {
        for system_type in SystemType::VARIANTS {
            let expanded = system_type.expanded_layout();
            if !system_type.has_layout() {
                assert!(
                    expanded.is_none(),
                    "{system_type:?} should not have an expanded layout"
                );
            } else {
                assert!(
                    expanded.is_some(),
                    "System type {system_type:?} should have an expanded layout"
                );
            }
        }
    }

    #[test]
    fn expanded_layout_contains_no_named_refs() {
        fn assert_no_named(ty: &AbiValueType, context: &str) {
            match ty {
                AbiValueType::Named(name) => {
                    panic!(
                        "Found Named(\"{}\") in expanded layout of {context}",
                        name.as_ref()
                    );
                }
                AbiValueType::Primitive(_) => {}
                AbiValueType::Array { inner, .. } => assert_no_named(inner, context),
                AbiValueType::Vector(inner)
                | AbiValueType::Option(inner)
                | AbiValueType::Set(inner) => {
                    assert_no_named(inner, context);
                }
                AbiValueType::Map { key, value } => {
                    assert_no_named(key, context);
                    assert_no_named(value, context);
                }
                AbiValueType::Tuple(elements) => {
                    for e in elements {
                        assert_no_named(e, context);
                    }
                }
                AbiValueType::Struct(s) => {
                    for f in &s.fields {
                        assert_no_named(&f.r#type, context);
                    }
                }
                AbiValueType::Enum(e) => {
                    for v in &e.variants {
                        if let Some(fields) = &v.fields {
                            match fields {
                                gen_contract_metadata::abi::abi_v1::AbiVariantFields::Tuple(
                                    types,
                                ) => {
                                    for t in types {
                                        assert_no_named(t, context);
                                    }
                                }
                                gen_contract_metadata::abi::abi_v1::AbiVariantFields::Named(
                                    named,
                                ) => {
                                    for f in named {
                                        assert_no_named(&f.r#type, context);
                                    }
                                }
                            }
                        }
                    }
                }
                AbiValueType::Imported(_) | AbiValueType::ContractRef(_) => {}
            }
        }

        for system_type in SystemType::VARIANTS {
            if let Some(layout) = system_type.expanded_layout() {
                assert_no_named(&layout, system_type.name());
            }
        }
    }

    #[test]
    fn expanded_layout_entity_id_is_fully_resolved() {
        let layout = SystemType::EntityId
            .expanded_layout()
            .expect("EntityId should have expanded layout");
        // EntityId is a newtype chain that ultimately wraps [u8; 32].
        // The expanded layout must be a nested Tuple structure ending in Array(U8, 32).
        // Find the leaf Array by unwrapping Tuple layers.
        fn find_leaf_array(ty: &AbiValueType) -> Option<(&AbiValueType, u32)> {
            match ty {
                AbiValueType::Tuple(elems) if elems.len() == 1 => find_leaf_array(&elems[0]),
                AbiValueType::Array { inner, length } => Some((inner.as_ref(), *length)),
                _ => None,
            }
        }
        let (inner, length) = find_leaf_array(&layout)
            .unwrap_or_else(|| panic!("Expected nested Tuple→Array for EntityId, got {layout:?}"));
        assert_eq!(length, 32);
        assert!(
            matches!(inner, AbiValueType::Primitive(PrimitiveType::U8)),
            "Expected Primitive(U8), got {inner:?}"
        );
    }

    #[test]
    fn extract_type_name_works() {
        assert_eq!(
            extract_type_name("genie::AmountInSubunits"),
            "AmountInSubunits"
        );
        assert_eq!(extract_type_name("foo::bar::Baz"), "Baz");
        assert_eq!(extract_type_name("SimpleType"), "SimpleType");
    }

    fn fixture_gvm_component_id_str() -> &'static str {
        // Valid bech32m 4-part GvmComponentId fixture used across CLI tests.
        // cspell:disable-next-line
        "grd@17p8szdjrmfu28l74pap9hal8926q2jhld7jrmuay79dtxlnxpr7szqqqqq35tg8d,grd@17p8szdjrmfu28l74pap9hal8926q2jhld7jrmuay79dtxlnxpr7szqqqqq35tg8d,grd@17p8szdjrmfu28l74pap9hal8926q2jhld7jrmuay79dtxlnxpr7szqqqqq35tg8d,grd@1qqqqqqqrrzp3j"
    }

    #[test]
    fn supports_string_parsing_is_correct() {
        assert!(SystemType::GvmComponentId.supports_string_parsing());
        assert!(!SystemType::EntityId.supports_string_parsing());
    }

    #[test]
    fn parse_string_to_borsh_gvm_component_id_valid_returns_bytes() {
        let value = fixture_gvm_component_id_str();
        let bytes = SystemType::GvmComponentId
            .parse_string_to_borsh(value)
            .expect("valid GvmComponentId should parse to Borsh bytes");
        assert!(!bytes.is_empty(), "Borsh bytes should not be empty");
    }

    #[test]
    fn parse_string_to_borsh_gvm_component_id_invalid_returns_err() {
        let result = SystemType::GvmComponentId.parse_string_to_borsh("invalid-component-id");
        assert!(result.is_err(), "invalid GvmComponentId should fail");
    }

    #[test]
    fn parse_string_to_borsh_unsupported_type_returns_err() {
        let result = SystemType::EntityId.parse_string_to_borsh(fixture_gvm_component_id_str());
        assert!(result.is_err(), "unsupported system type should fail");
    }

    #[test]
    fn format_borsh_to_string_valid_bytes_returns_original_string() {
        let original = fixture_gvm_component_id_str();
        let component_id =
            GvmComponentId::from_str(original).expect("fixture GvmComponentId should parse");
        let bytes = borsh::to_vec(&component_id).expect("Borsh serialization should succeed");

        let formatted = SystemType::GvmComponentId
            .format_borsh_to_string(&bytes)
            .expect("valid Borsh bytes should format");
        assert_eq!(formatted, original);
    }

    #[test]
    fn format_borsh_to_string_malformed_bytes_returns_err() {
        let malformed_bytes = vec![1, 2, 3];
        let result = SystemType::GvmComponentId.format_borsh_to_string(&malformed_bytes);
        assert!(result.is_err(), "malformed Borsh bytes should fail");
    }

    #[test]
    fn format_borsh_to_string_unsupported_type_returns_err() {
        let original = fixture_gvm_component_id_str();
        let component_id =
            GvmComponentId::from_str(original).expect("fixture GvmComponentId should parse");
        let bytes = borsh::to_vec(&component_id).expect("Borsh serialization should succeed");

        let result = SystemType::EntityId.format_borsh_to_string(&bytes);
        assert!(result.is_err(), "unsupported system type should fail");
    }

    #[test]
    fn parse_and_format_round_trip_for_gvm_component_id() {
        let original = fixture_gvm_component_id_str();
        let bytes = SystemType::GvmComponentId
            .parse_string_to_borsh(original)
            .expect("parse_string_to_borsh should succeed");
        let decoded = SystemType::GvmComponentId
            .format_borsh_to_string(&bytes)
            .expect("format_borsh_to_string should succeed");
        assert_eq!(decoded, original);
    }
}
