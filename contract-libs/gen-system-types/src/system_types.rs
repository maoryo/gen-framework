//! System types that are available to contracts via the `genie` crate.
//!
//! This module provides the single source of truth for system types used in
//! contract ABIs. Both `gen-macros` (ABI generation) and `client-sdk-macros`
//! (client code generation) consume this list.
//!
//! This module also provides the ABI layouts for these types, used by both
//! `gen-macros` (compile-time ABI generation) and `dynamic-codecs` (runtime
//! encoding/decoding).

use gen_contract_metadata::DescribeAbi;
use strum::VariantArray;
use strum_macros::{AsRefStr, EnumString, VariantArray as VariantArrayDerive};

use gen_contract_metadata::abi::abi_v1::{AbiValueType, CONTRACT_REF_SEPARATOR};
use gen_types::{AmountInSubunits, CallerIdentity, EntityId, GenieError, GvmContract, GvmError};
use vm_primitives::gvm::{
    ComponentTypeIndex, DefaultGvmOrigin, GvmComponentCodeId, GvmComponentHeader, GvmComponentId,
    GvmComponentIndex, GvmContractCodeId, GvmContractVersion, GvmPushIndex,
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
    /// GVM contract version (latest or specific).
    GvmContractVersion,
    /// Code identifier (32-byte array).
    GvmComponentCodeId,
    /// Role index (u32).
    ComponentTypeIndex,
    /// Caller identity (component or external signer).
    CallerIdentity,
    /// Default GVM origin (entity ID).
    DefaultGvmOrigin,
    /// Genie error type.
    GenieError,
    /// Genie result type (generic, no fixed layout).
    GenieResult,
    /// Gvm error type.
    GvmError,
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

    /// Returns the ABI layout for this system type, or `None` for generic types.
    ///
    /// `GenieResult` is generic (`Result<T, GenieError>`) and has no fixed layout.
    pub fn layout(&self) -> Option<AbiValueType> {
        match self {
            SystemType::AmountInSubunits => Some(AmountInSubunits::describe()),
            SystemType::EntityId => Some(EntityId::describe()),
            SystemType::GvmComponentId => Some(GvmComponentId::describe()),
            SystemType::GvmComponentHeader => Some(GvmComponentHeader::describe()),
            SystemType::GvmComponentIndex => Some(GvmComponentIndex::describe()),
            SystemType::GvmPushIndex => Some(GvmPushIndex::describe()),
            SystemType::GvmContract => Some(GvmContract::describe()),
            SystemType::GvmContractCodeId => Some(GvmContractCodeId::describe()),
            SystemType::GvmContractVersion => Some(GvmContractVersion::describe()),
            SystemType::GvmComponentCodeId => Some(GvmComponentCodeId::describe()),
            SystemType::ComponentTypeIndex => Some(ComponentTypeIndex::describe()),
            SystemType::CallerIdentity => Some(CallerIdentity::describe()),
            SystemType::DefaultGvmOrigin => Some(DefaultGvmOrigin::describe()),
            SystemType::GenieError => Some(GenieError::describe()),
            SystemType::GenieResult => None, // Generic type, no fixed layout
            SystemType::GvmError => Some(GvmError::describe()),
        }
    }

    /// Returns whether this system type has an ABI layout.
    ///
    /// Generic types like `GenieResult` return `false`.
    pub const fn has_layout(&self) -> bool {
        !matches!(self, SystemType::GenieResult)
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
    fn layout_returns_some_for_non_generic_types() {
        for system_type in SystemType::VARIANTS {
            let layout = system_type.layout();
            if *system_type == SystemType::GenieResult {
                assert!(
                    layout.is_none(),
                    "GenieResult should not have a layout (it's generic)"
                );
                assert!(!system_type.has_layout());
            } else {
                assert!(
                    layout.is_some(),
                    "System type {system_type:?} should have a layout"
                );
                assert!(system_type.has_layout());
            }
        }
    }

    #[test]
    fn layout_returns_correct_types() {
        // AmountInSubunits is a newtype wrapping u128
        let layout = SystemType::AmountInSubunits.layout();
        if let Some(AbiValueType::Tuple(elements)) = layout {
            assert_eq!(elements.len(), 1);
            assert!(matches!(
                elements[0],
                AbiValueType::Primitive(PrimitiveType::U128)
            ));
        } else {
            panic!("Expected Tuple for AmountInSubunits");
        }

        // ComponentTypeIndex is a newtype wrapping u32
        let layout = SystemType::ComponentTypeIndex.layout();
        if let Some(AbiValueType::Tuple(elements)) = layout {
            assert_eq!(elements.len(), 1);
            assert!(matches!(
                elements[0],
                AbiValueType::Primitive(PrimitiveType::U32)
            ));
        } else {
            panic!("Expected Tuple for ComponentTypeIndex");
        }

        // EntityId is a newtype wrapping H256 (which wraps PTH256 wrapping [u8; 32]).
        //
        // All three are tuple structs, and tuple structs are represented as ABI tuples (including
        // single-field new-types). That means we expect three nested tuples:
        // EntityId -> (H256) -> (PTH256) -> ([u8; 32]).
        let layout = SystemType::EntityId.layout();
        fn unwrap_singleton_tuples(mut ty: AbiValueType) -> AbiValueType {
            while let AbiValueType::Tuple(elements) = ty {
                if elements.len() != 1 {
                    return AbiValueType::Tuple(elements);
                }
                ty = elements
                    .into_iter()
                    .next()
                    .expect("len == 1 implies one element");
            }
            ty
        }

        let unwrapped = match layout {
            Some(ty) => unwrap_singleton_tuples(ty),
            None => panic!("Expected layout for EntityId"),
        };

        if let AbiValueType::Array { inner, length } = unwrapped {
            assert_eq!(length, 32);
            assert!(matches!(*inner, AbiValueType::Primitive(PrimitiveType::U8)));
        } else {
            panic!("Expected Array after unwrapping singleton tuples for EntityId");
        }

        // CallerIdentity is an enum
        assert!(matches!(
            SystemType::CallerIdentity.layout(),
            Some(AbiValueType::Enum(_))
        ));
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
    fn extract_type_name_works() {
        assert_eq!(
            extract_type_name("genie::AmountInSubunits"),
            "AmountInSubunits"
        );
        assert_eq!(extract_type_name("foo::bar::Baz"), "Baz");
        assert_eq!(extract_type_name("SimpleType"), "SimpleType");
    }
}
