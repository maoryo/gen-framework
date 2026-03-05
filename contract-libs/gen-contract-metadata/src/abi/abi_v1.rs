use crate::access_modifiers::AccessModifier;
#[cfg(not(feature = "std"))]
use alloc::{
    boxed::Box,
    format,
    string::{String, ToString},
    vec::Vec,
};
use borsh::{BorshDeserialize, BorshSerialize};
use core::fmt;
use gen_digest::HashDigest;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Version identifier for ABI format v1
pub const ABI_VERSION: u64 = 1;

/// Magic number to identify ABI sections in object files
/// "GenAbi01" in ASCII (with version suffix)
/// Defined as little-endian bytes to ensure consistent interpretation across architectures.
pub const ABI_MAGIC: u64 = u64::from_le_bytes([0x47, 0x45, 0x4E, 0x41, 0x42, 0x49, 0x30, 0x31]);

/// Size of the ABI header in bytes
/// Header contains: magic (8 bytes) + version (8 bytes) + length (8 bytes) = 24 bytes
/// This matches the rodata header format for consistency
pub const ABI_HEADER_SIZE: usize = 24;

/// Separator used in contract reference type paths (e.g., "token_mock::Alpha").
pub const CONTRACT_REF_SEPARATOR: &str = "::";

/// Macro to define multiple ABI newtype with common implementations
macro_rules! define_abi_newtype {
            ($($(#[$meta:meta])* $name:ident),* $(,)?) => {
                $(
                    $(#[$meta])*
                    #[cfg_attr(feature = "std", derive(schemars::JsonSchema))]
                    #[derive(Debug, Clone, PartialOrd, Ord, Serialize, Deserialize, PartialEq, Eq, Hash, BorshSerialize, BorshDeserialize)]
                    pub struct $name(String);

                    impl From<String> for $name {
                        fn from(s: String) -> Self {
                            Self(s)
                        }
                    }

                    impl From<&str> for $name {
                        fn from(s: &str) -> Self {
                            Self(s.to_string())
                        }
                    }

                    impl PartialEq<str> for $name {
                        fn eq(&self, other: &str) -> bool {
                            self.0 == other
                        }
                    }

                    impl PartialEq<&str> for $name {
                        fn eq(&self, other: &&str) -> bool {
                            self.0 == *other
                        }
                    }

                    impl AsRef<str> for $name {
                        fn as_ref(&self) -> &str {
                            &self.0
                        }
                    }

                    impl core::fmt::Display for $name {
                        fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                            write!(f, "{}", self.0)
                        }
                    }

                    impl core::ops::Deref for $name {
                        type Target = str;

                        fn deref(&self) -> &Self::Target {
                            &self.0
                        }
                    }
                )*
            };
        }

// Define all ABI newtype in a single invocation
define_abi_newtype! {
    /// Newtype for contract names
    ContractName,
    /// Newtype for module names
    ModuleName,
    /// Newtype for method names
    MethodName,
    /// Newtype for parameter names
    ParamName,
    /// Newtype for type names
    TypeName,
    /// Name of a struct field
    FieldName,
    /// Name of an enum variant
    VariantName,
    /// Fully-qualified path for imported system types (e.g. "sys::Address")
    SystemPath,
    /// Component code name for contract references (e.g., "token-mock")
    ComponentCodeName,
    /// Contract instance name within a contract (e.g., "alpha", "beta")
    ContractInstanceName,
    /// Hex-encoded entity ID (32 bytes, with or without 0x prefix)
    HexEntityId,
    /// Component name within a contract (e.g., "root", "holder", "issuer")
    ComponentName,
}

/// Macro to define numeric ABI new-types that serialize as strings (for JSON compatibility)
macro_rules! define_abi_numeric_newtype {
    ($($(#[$meta:meta])* $name:ident),* $(,)?) => {
        $(
            $(#[$meta])*
            #[cfg_attr(feature = "std", derive(schemars::JsonSchema))]
            #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
            pub struct $name(u128);

            impl $name {
                pub const fn new(value: u128) -> Self {
                    Self(value)
                }

                pub const fn get(&self) -> u128 {
                    self.0
                }
            }

            impl From<u128> for $name {
                fn from(n: u128) -> Self {
                    Self(n)
                }
            }

            impl Serialize for $name {
                fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
                where
                    S: serde::Serializer,
                {
                    serializer.serialize_str(&self.0.to_string())
                }
            }

            impl<'de> Deserialize<'de> for $name {
                fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
                where
                    D: serde::Deserializer<'de>,
                {
                    let s = <String as Deserialize>::deserialize(deserializer)?;
                    s.parse::<u128>()
                        .map($name)
                        .map_err(serde::de::Error::custom)
                }
            }

            impl BorshSerialize for $name {
                fn serialize<W: borsh::io::Write>(&self, writer: &mut W) -> borsh::io::Result<()> {
                    BorshSerialize::serialize(&self.0, writer)
                }
            }

            impl BorshDeserialize for $name {
                fn deserialize_reader<R: borsh::io::Read>(reader: &mut R) -> borsh::io::Result<Self> {
                    let value = u128::deserialize_reader(reader)?;
                    Ok(Self(value))
                }
            }

            impl HashDigest for $name {
                fn hash_digest<D: digest::Digest>(&self, state: &mut D) {
                    state.update(self.0.to_le_bytes());
                }
            }
        )*
    };
}

// Define all numeric ABI new-types in a single invocation
define_abi_numeric_newtype! {
    /// Newtype for gas limit
    /// Serializes as a string to support u128 in JSON
    GasLimit,
}

/// Newtype for role index
#[cfg_attr(feature = "std", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "std", schemars(rename = "AbiComponentTypeIndex"))]
#[derive(
    Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, BorshSerialize, BorshDeserialize,
)]
pub struct ComponentTypeIndex(u32);

impl From<u32> for ComponentTypeIndex {
    fn from(n: u32) -> Self {
        Self(n)
    }
}

impl PartialEq<u32> for ComponentTypeIndex {
    fn eq(&self, other: &u32) -> bool {
        self.0 == *other
    }
}

impl ComponentTypeIndex {
    pub const fn new(value: u32) -> Self {
        Self(value)
    }

    pub const fn get(&self) -> u32 {
        self.0
    }
}

/// Encoding scheme used by the contract
#[cfg_attr(feature = "std", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub enum AbiEncoding {
    Borsh,
}

/// ABI representation of a complete contract module
#[cfg_attr(feature = "std", derive(schemars::JsonSchema))]
#[derive(
    Debug, Clone, Serialize, Deserialize, BorshSerialize, BorshDeserialize, bon::Builder, PartialEq,
)]
pub struct AbiContract {
    /// Name of the contract
    pub contract_name: ContractName,
    // Encoding scheme used by the contract
    pub encoding: AbiEncoding,
    /// Name of the module (e.g., "root", "issuer", "holder")
    pub module_name: ModuleName,
    /// Role index assigned to this module
    pub component_type_index: ComponentTypeIndex,
    /// List of all methods in this module
    pub methods: Vec<AbiMethod>,
    /// List of user-defined/imported types referenced by entry points
    #[serde(default)]
    #[builder(default)]
    pub types: Vec<AbiTypeDefinition>,
    /// List of error types that can be returned by this contract
    #[serde(default)]
    #[builder(default)]
    pub errors: Vec<AbiTypeDefinition>,
    /// List of event types that can be emitted by this contract
    #[serde(default)]
    #[builder(default)]
    pub events: Vec<AbiTypeDefinition>,
    /// Self-storage schema for this component.
    /// Describes the layout of the component struct stored under the self-storage key.
    /// `None` for unit structs (components with no fields).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub storage: Option<AbiSelfStorageSchema>,
}

/// ABI representation of a single method
#[cfg_attr(feature = "std", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Serialize, Deserialize, BorshSerialize, BorshDeserialize, PartialEq)]
#[serde(try_from = "RawAbiMethod")]
pub struct AbiMethod {
    /// Method name (entry point name)
    pub name: MethodName,
    /// Access modifier for this method (Public, View, Owner, Private, RuntimeOnly)
    pub access_modifier: AccessModifier,
    /// Method parameters
    pub params: Vec<AbiParam>,
    /// Return values
    pub returns: Vec<AbiParam>,
    /// Whether the method is async
    pub is_async: bool,
    /// Minimum gas limit for this method (omitted from JSON if None)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_gas: Option<GasLimit>,
    /// Maximum gas limit for this method (omitted from JSON if None)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_gas: Option<GasLimit>,
}

#[bon::bon]
impl AbiMethod {
    /// Create a new ABI method with validation.
    ///
    /// Returns an error if `min_gas > max_gas`.
    #[builder]
    pub fn new(
        name: MethodName,
        access_modifier: AccessModifier,
        params: Vec<AbiParam>,
        returns: Vec<AbiParam>,
        is_async: bool,
        min_gas: Option<GasLimit>,
        max_gas: Option<GasLimit>,
    ) -> Result<Self, AbiMethodValidationError> {
        Self::validate_gas_bounds(&name, min_gas, max_gas)?;
        Ok(Self {
            name,
            access_modifier,
            params,
            returns,
            is_async,
            min_gas,
            max_gas,
        })
    }

    fn validate_gas_bounds(
        name: &MethodName,
        min_gas: Option<GasLimit>,
        max_gas: Option<GasLimit>,
    ) -> Result<(), AbiMethodValidationError> {
        if let (Some(min), Some(max)) = (min_gas, max_gas)
            && min.get() > max.get()
        {
            return Err(AbiMethodValidationError::GasBoundsInvalid {
                method: name.clone(),
                min: min.get(),
                max: max.get(),
            });
        }

        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum AbiMethodValidationError {
    #[error("Method '{method}' has min_gas {min} exceeds max_gas {max}")]
    GasBoundsInvalid {
        method: MethodName,
        min: u128,
        max: u128,
    },
}

/// Serde-facing representation of `AbiMethod`.
///
/// We deserialize into this "raw" form first so we can run ABI-specific validation
/// (e.g. gas bound invariants) before exposing the strongly-typed `AbiMethod`.
#[cfg_attr(feature = "std", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Serialize, Deserialize)]
struct RawAbiMethod {
    pub name: MethodName,
    pub access_modifier: AccessModifier,
    pub params: Vec<AbiParam>,
    pub returns: Vec<AbiParam>,
    pub is_async: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_gas: Option<GasLimit>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_gas: Option<GasLimit>,
}

impl TryFrom<RawAbiMethod> for AbiMethod {
    type Error = AbiMethodValidationError;

    fn try_from(raw: RawAbiMethod) -> Result<Self, Self::Error> {
        Self::builder()
            .name(raw.name)
            .access_modifier(raw.access_modifier)
            .params(raw.params)
            .returns(raw.returns)
            .is_async(raw.is_async)
            .maybe_min_gas(raw.min_gas)
            .maybe_max_gas(raw.max_gas)
            .build()
    }
}

impl From<AbiMethod> for RawAbiMethod {
    fn from(method: AbiMethod) -> Self {
        Self {
            name: method.name,
            access_modifier: method.access_modifier,
            params: method.params,
            returns: method.returns,
            is_async: method.is_async,
            min_gas: method.min_gas,
            max_gas: method.max_gas,
        }
    }
}

/// ABI representation of a parameter
#[cfg_attr(feature = "std", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Serialize, Deserialize, BorshSerialize, BorshDeserialize, PartialEq)]
pub struct AbiParam {
    /// Parameter name
    pub name: ParamName,
    /// Parameter value type tree
    #[serde(rename = "type")]
    pub r#type: AbiMethodValueType,
}

impl AbiParam {
    /// Create a new ABI parameter
    pub fn new(name: impl Into<ParamName>, r#type: AbiMethodValueType) -> Self {
        Self {
            name: name.into(),
            r#type,
        }
    }
}

// Generates `for_each_recursive` and `for_each_mut` for a type whose variants
// include the four collection kinds (Vector/Option/Set, Array, Tuple, Map) and
// the four leaf kinds (Primitive, Named, Imported, ContractRef).
//
// `AbiMethodValueType` calls this with no extra arms (those eight cover all its
// variants). `AbiValueType` passes additional Struct and Enum arms because those
// variants contain nested `AbiValueType` fields that must be visited too.
//
// The visitor identifier is passed explicitly so that macro hygiene does not
// prevent extra arms from referencing the same binding.
macro_rules! impl_type_traversal {
    ($visitor:ident ; { $($extra_recursive:tt)* } ; { $($extra_mut:tt)* }) => {
        /// Recursively visit this type and all nested types, calling the visitor for each.
        ///
        /// The visitor is called on each node in depth-first pre-order.
        pub fn for_each_recursive<F>(&self, $visitor: &mut F)
        where
            F: FnMut(&Self),
        {
            $visitor(self);
            match self {
                Self::Vector(inner) | Self::Option(inner) | Self::Set(inner) => {
                    inner.for_each_recursive($visitor);
                }
                Self::Array { inner, .. } => {
                    inner.for_each_recursive($visitor);
                }
                Self::Tuple(elements) => {
                    for elem in elements {
                        elem.for_each_recursive($visitor);
                    }
                }
                Self::Map { key, value } => {
                    key.for_each_recursive($visitor);
                    value.for_each_recursive($visitor);
                }
                $($extra_recursive)*
                Self::Primitive(_) | Self::Named(_) | Self::Imported(_) | Self::ContractRef(_) => {}
            }
        }

        /// Recursively visit this type and all nested types mutably.
        ///
        /// The visitor is called on each node in depth-first pre-order.
        pub fn for_each_mut<F>(&mut self, $visitor: &mut F)
        where
            F: FnMut(&mut Self),
        {
            $visitor(self);
            match self {
                Self::Vector(inner) | Self::Option(inner) | Self::Set(inner) => {
                    inner.for_each_mut($visitor);
                }
                Self::Array { inner, .. } => {
                    inner.for_each_mut($visitor);
                }
                Self::Tuple(elements) => {
                    for elem in elements {
                        elem.for_each_mut($visitor);
                    }
                }
                Self::Map { key, value } => {
                    key.for_each_mut($visitor);
                    value.for_each_mut($visitor);
                }
                $($extra_mut)*
                Self::Primitive(_) | Self::Named(_) | Self::Imported(_) | Self::ContractRef(_) => {}
            }
        }
    };
}

/// Restricted type tree for method parameters and return values.
#[cfg_attr(feature = "std", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
#[serde(rename_all = "snake_case")]
pub enum AbiMethodValueType {
    /// Primitive Rust types such as `u64` or `bool`
    Primitive(PrimitiveType),
    /// Named user-defined, imported, or system types referenced by name
    Named(TypeName),
    /// Fixed-size array representation (`[T; N]`)
    Array {
        /// Element type of the array
        inner: Box<AbiMethodValueType>,
        /// Fixed compile-time length
        length: u32,
    },
    /// Vector collection wrapper (`Vec<T>`)
    Vector(Box<AbiMethodValueType>),
    /// Ordered tuple value (`(A, B, ...)`)
    Tuple(Vec<AbiMethodValueType>),
    /// Optional value (`Option<T>`)
    Option(Box<AbiMethodValueType>),
    /// Map collection (`IndexMap<K, V>`, `HashMap<K, V>`, `BTreeMap<K, V>`)
    Map {
        /// Key type of the map
        key: Box<AbiMethodValueType>,
        /// Value type of the map
        value: Box<AbiMethodValueType>,
    },
    /// Set collection (`IndexSet<T>`, `HashSet<T>`, `BTreeSet<T>`)
    Set(Box<AbiMethodValueType>),
    /// Imported type (opaque, referenced via path)
    Imported(AbiImportedDef),
    /// Contract reference type with validation metadata
    ContractRef(AbiContractRefDef),
}

impl AbiMethodValueType {
    pub fn primitive(primitive: PrimitiveType) -> Self {
        Self::Primitive(primitive)
    }

    pub fn named(name: impl Into<TypeName>) -> Self {
        Self::Named(name.into())
    }

    pub fn array(inner: AbiMethodValueType, length: u32) -> Self {
        Self::Array {
            inner: Box::new(inner),
            length,
        }
    }

    pub fn vector(inner: AbiMethodValueType) -> Self {
        Self::Vector(Box::new(inner))
    }

    pub fn tuple(elements: Vec<AbiMethodValueType>) -> Self {
        Self::Tuple(elements)
    }

    pub fn option(inner: AbiMethodValueType) -> Self {
        Self::Option(Box::new(inner))
    }

    pub fn map(key: AbiMethodValueType, value: AbiMethodValueType) -> Self {
        Self::Map {
            key: Box::new(key),
            value: Box::new(value),
        }
    }

    pub fn set(inner: AbiMethodValueType) -> Self {
        Self::Set(Box::new(inner))
    }

    pub fn contract_ref(def: AbiContractRefDef) -> Self {
        Self::ContractRef(def)
    }

    // AbiMethodValueType has no Struct/Enum variants, so no extra arms needed.
    impl_type_traversal!(visitor ; {} ; {});
}

/// Errors converting unrestricted value types into method-safe ones.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum AbiMethodValueTypeError {
    #[error(
        "Inline structs are not allowed inside method signatures. Define the struct under 'types' and reference it by name."
    )]
    InlineStruct,
    #[error(
        "Inline enums are not allowed inside method signatures. Define the enum under 'types' and reference it by name."
    )]
    InlineEnum,
}

impl TryFrom<AbiValueType> for AbiMethodValueType {
    type Error = AbiMethodValueTypeError;

    fn try_from(value: AbiValueType) -> Result<Self, Self::Error> {
        match value {
            AbiValueType::Primitive(primitive) => Ok(Self::Primitive(primitive)),
            AbiValueType::Named(name) => Ok(Self::Named(name)),
            AbiValueType::Array { inner, length } => Ok(Self::Array {
                inner: Box::new(Self::try_from(*inner)?),
                length,
            }),
            AbiValueType::Vector(inner) => Ok(Self::Vector(Box::new(Self::try_from(*inner)?))),
            AbiValueType::Tuple(elements) => elements
                .into_iter()
                .map(Self::try_from)
                .collect::<Result<Vec<_>, _>>()
                .map(Self::Tuple),
            AbiValueType::Option(inner) => Ok(Self::Option(Box::new(Self::try_from(*inner)?))),
            AbiValueType::Map { key, value } => Ok(Self::Map {
                key: Box::new(Self::try_from(*key)?),
                value: Box::new(Self::try_from(*value)?),
            }),
            AbiValueType::Set(inner) => Ok(Self::Set(Box::new(Self::try_from(*inner)?))),
            AbiValueType::Imported(imported) => Ok(Self::Imported(imported)),
            AbiValueType::ContractRef(contract_ref) => Ok(Self::ContractRef(contract_ref)),
            AbiValueType::Struct(_) => Err(AbiMethodValueTypeError::InlineStruct),
            AbiValueType::Enum(_) => Err(AbiMethodValueTypeError::InlineEnum),
        }
    }
}

/// Structured representation for any value type used by ABI elements or type definitions.
///
/// ## Rust mapping notes (structs and tuples)
///
/// - **Named-field structs** (e.g. `struct S { a: u32 }`) are represented as
///   [`AbiValueType::Struct`] with [`AbiStructDef`] fields.
/// - **Unnamed-field structs / tuple structs** (e.g. `struct S(u32, bool)`) are represented as
///   [`AbiValueType::Tuple`] with one entry per field, in declaration order.
///
/// ### Single unnamed field (newtype) is **not** ABI-transparent
///
/// A tuple struct with exactly one field (e.g. `struct Amount(u64)`) is represented as a **1-element
/// tuple** in the ABI. It is **not** treated as equivalent to the inner type (`u64`) at the ABI
/// level.
///
/// This is intentional: the ABI describes the **shape** of the value, and a 1-element tuple is a
/// distinct ABI type from the inner element type.
///
/// ### Encoding note: serialization *may* be wire-transparent (e.g. Borsh)
///
/// Some encodings/serializers (including Borsh) serialize a 1-field tuple struct identically to
/// its inner field (i.e., no wrapper bytes on the wire). That wire-format transparency does **not**
/// change the ABI type: consumers should still treat the type as a 1-element tuple in the ABI.
#[cfg_attr(feature = "std", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
#[serde(rename_all = "snake_case")]
pub enum AbiValueType {
    /// Primitive Rust types such as `u64` or `bool`
    Primitive(PrimitiveType),
    /// Named user-defined, imported, or system types referenced by name
    Named(TypeName),
    /// Fixed-size array representation (`[T; N]`)
    Array {
        /// Element type of the array
        inner: Box<AbiValueType>,
        /// Fixed compile-time length
        length: u32,
    },
    /// Vector collection wrapper (`Vec<T>`)
    Vector(Box<AbiValueType>),
    /// Ordered tuple value (`(A, B, ...)`).
    ///
    /// This is also used to represent Rust **tuple structs** (unnamed-field structs), including
    /// 1-field new-types (which become a 1-element tuple rather than being ABI-transparent).
    Tuple(Vec<AbiValueType>),
    /// Optional value (`Option<T>`)
    Option(Box<AbiValueType>),
    /// Map collection (`IndexMap<K, V>`, `HashMap<K, V>`, `BTreeMap<K, V>`)
    Map {
        /// Key type of the map
        key: Box<AbiValueType>,
        /// Value type of the map
        value: Box<AbiValueType>,
    },
    /// Set collection (`IndexSet<T>`, `HashSet<T>`, `BTreeSet<T>`)
    Set(Box<AbiValueType>),
    /// Imported type (opaque, referenced via path)
    Imported(AbiImportedDef),
    /// Inline struct definition
    Struct(AbiStructDef),
    /// Inline enum definition
    Enum(AbiEnumDef),
    /// Contract reference type with validation metadata
    ContractRef(AbiContractRefDef),
}

impl AbiValueType {
    pub fn primitive(primitive: PrimitiveType) -> Self {
        Self::Primitive(primitive)
    }

    pub fn named(name: impl Into<TypeName>) -> Self {
        Self::Named(name.into())
    }

    pub fn array(inner: AbiValueType, length: u32) -> Self {
        Self::Array {
            inner: Box::new(inner),
            length,
        }
    }

    pub fn contract_ref(def: AbiContractRefDef) -> Self {
        Self::ContractRef(def)
    }

    pub fn vector(inner: AbiValueType) -> Self {
        Self::Vector(Box::new(inner))
    }

    pub fn tuple(elements: Vec<AbiValueType>) -> Self {
        Self::Tuple(elements)
    }

    pub fn option(inner: AbiValueType) -> Self {
        Self::Option(Box::new(inner))
    }

    pub fn map(key: AbiValueType, value: AbiValueType) -> Self {
        Self::Map {
            key: Box::new(key),
            value: Box::new(value),
        }
    }

    pub fn set(inner: AbiValueType) -> Self {
        Self::Set(Box::new(inner))
    }

    impl_type_traversal!(
        visitor
        ;
        {
            // Extra arms for for_each_recursive: visit Struct fields and Enum variant fields.
            Self::Struct(def) => {
                for field in &def.fields {
                    field.r#type.for_each_recursive(visitor);
                }
            }
            Self::Enum(def) => {
                for variant in &def.variants {
                    match &variant.fields {
                        Some(AbiVariantFields::Named(fields)) => {
                            for f in fields {
                                f.r#type.for_each_recursive(visitor);
                            }
                        }
                        Some(AbiVariantFields::Tuple(items)) => {
                            for item in items {
                                item.for_each_recursive(visitor);
                            }
                        }
                        None => {}
                    }
                }
            }
        }
        ;
        {
            // Extra arms for for_each_mut: same structure but with mutable references.
            Self::Struct(s) => {
                for field in &mut s.fields {
                    field.r#type.for_each_mut(visitor);
                }
            }
            Self::Enum(e) => {
                for variant in &mut e.variants {
                    if let Some(fields) = &mut variant.fields {
                        match fields {
                            AbiVariantFields::Tuple(types) => {
                                for ty in types {
                                    ty.for_each_mut(visitor);
                                }
                            }
                            AbiVariantFields::Named(fields) => {
                                for field in fields {
                                    field.r#type.for_each_mut(visitor);
                                }
                            }
                        }
                    }
                }
            }
        }
    );

    /// Recursively resolve all `Named(...)` references by looking up their definitions
    /// and inlining the structural layout. References not found in `definitions` are
    /// left as `Named(...)`.
    ///
    /// This produces a fully-expanded layout where every type is described down to
    /// primitives, suitable for self-contained ABI descriptions.
    ///
    /// # Arguments
    ///
    /// * `definitions` - Slice of type definitions to resolve `Named` references against.
    ///
    /// # Returns
    ///
    /// A new `AbiValueType` with all resolvable `Named` references replaced by their
    /// full structural layout.
    #[cfg(feature = "std")]
    pub fn resolve_named_types(self, definitions: &[AbiTypeDefinition]) -> Self {
        let mut visited = std::collections::HashSet::new();
        self.resolve_named_types_inner(definitions, &mut visited)
    }

    #[cfg(feature = "std")]
    fn resolve_named_types_inner(
        self,
        definitions: &[AbiTypeDefinition],
        visited: &mut std::collections::HashSet<String>,
    ) -> Self {
        match self {
            Self::Named(ref name) => {
                if visited.contains(name.as_ref()) {
                    return self;
                }
                if let Some(def) = definitions.iter().find(|d| d.name == *name) {
                    visited.insert(name.to_string());
                    let resolved = def
                        .def
                        .clone()
                        .resolve_named_types_inner(definitions, visited);
                    visited.remove(name.as_ref());
                    resolved
                } else {
                    self
                }
            }
            Self::Vector(inner) => Self::Vector(Box::new(
                inner.resolve_named_types_inner(definitions, visited),
            )),
            Self::Option(inner) => Self::Option(Box::new(
                inner.resolve_named_types_inner(definitions, visited),
            )),
            Self::Set(inner) => Self::Set(Box::new(
                inner.resolve_named_types_inner(definitions, visited),
            )),
            Self::Array { inner, length } => Self::Array {
                inner: Box::new(inner.resolve_named_types_inner(definitions, visited)),
                length,
            },
            Self::Tuple(elements) => Self::Tuple(
                elements
                    .into_iter()
                    .map(|e| e.resolve_named_types_inner(definitions, visited))
                    .collect(),
            ),
            Self::Map { key, value } => Self::Map {
                key: Box::new(key.resolve_named_types_inner(definitions, visited)),
                value: Box::new(value.resolve_named_types_inner(definitions, visited)),
            },
            Self::Struct(s) => {
                let fields = s
                    .fields
                    .into_iter()
                    .map(|f| resolve_struct_field(f, definitions, visited))
                    .collect();
                Self::Struct(AbiStructDef::new(fields))
            }
            Self::Enum(e) => {
                let variants = e
                    .variants
                    .into_iter()
                    .map(|v| resolve_enum_variant(v, definitions, visited))
                    .collect();
                Self::Enum(AbiEnumDef { variants })
            }
            Self::Primitive(_) | Self::Imported(_) | Self::ContractRef(_) => self,
        }
    }
}

#[cfg(feature = "std")]
fn resolve_struct_field(
    f: AbiStructField,
    definitions: &[AbiTypeDefinition],
    visited: &mut std::collections::HashSet<String>,
) -> AbiStructField {
    AbiStructField::new(
        f.name,
        f.r#type.resolve_named_types_inner(definitions, visited),
        f.docs,
    )
}

#[cfg(feature = "std")]
fn resolve_enum_variant(
    v: AbiVariant,
    definitions: &[AbiTypeDefinition],
    visited: &mut std::collections::HashSet<String>,
) -> AbiVariant {
    let fields = v.fields.map(|fields| match fields {
        AbiVariantFields::Tuple(types) => AbiVariantFields::Tuple(
            types
                .into_iter()
                .map(|t| t.resolve_named_types_inner(definitions, visited))
                .collect(),
        ),
        AbiVariantFields::Named(named_fields) => AbiVariantFields::Named(
            named_fields
                .into_iter()
                .map(|f| resolve_struct_field(f, definitions, visited))
                .collect(),
        ),
    });

    AbiVariant {
        name: v.name,
        fields,
        docs: v.docs,
    }
}

/// Definition of all user-defined or imported types referenced by ABI methods
#[cfg_attr(feature = "std", derive(schemars::JsonSchema))]
#[derive(
    Debug,
    Clone,
    Serialize,
    Deserialize,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    bon::Builder,
)]
pub struct AbiTypeDefinition {
    /// Public name of the type, as referenced in entry points
    pub name: TypeName,
    /// Doc comments extracted from the source type declaration
    #[serde(default)]
    pub docs: Vec<String>,
    /// The concrete representation for the type
    pub def: AbiValueType,
}

impl AbiTypeDefinition {
    /// Creates a new type definition.
    pub fn new(name: impl Into<TypeName>, docs: Vec<String>, def: AbiValueType) -> Self {
        Self {
            name: name.into(),
            docs,
            def,
        }
    }
}

/// Combined type reference and definition returned by [`DescribeAbi::describe`].
///
/// This struct merges what were previously two separate trait methods:
/// - `reference`: How the type appears when referenced (e.g., `Named("Foo")` for user types)
/// - `definition`: The full structural layout for the ABI types table (structs/enums only)
///
/// Primitives and collections have `definition = None` since they're described inline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AbiTypeInfo {
    /// The type reference — how this type appears when used as a field, parameter, or return type.
    pub reference: AbiValueType,
    /// The type definition — the full layout for user-defined types (structs/enums).
    /// `None` for primitives, collections, and tuples.
    pub definition: Option<AbiTypeDefinition>,
}

impl AbiTypeInfo {
    /// Creates a new `AbiTypeInfo` with both reference and definition.
    pub fn new(reference: AbiValueType, definition: Option<AbiTypeDefinition>) -> Self {
        Self {
            reference,
            definition,
        }
    }

    /// Creates an `AbiTypeInfo` for a primitive or collection (no definition).
    pub fn reference_only(reference: AbiValueType) -> Self {
        Self {
            reference,
            definition: None,
        }
    }

    /// Creates an `AbiTypeInfo` for a named type with its definition.
    pub fn named_with_def(definition: AbiTypeDefinition) -> Self {
        Self {
            reference: AbiValueType::named(definition.name.clone()),
            definition: Some(definition),
        }
    }
}

/// Named struct definition.
///
/// Note: Rust **tuple structs** (unnamed-field structs) are represented via [`AbiValueType::Tuple`]
/// rather than [`AbiStructDef`], because there are no stable field names to carry in the ABI.
#[cfg_attr(feature = "std", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct AbiStructDef {
    /// Struct fields, must preserve the original AST order
    pub fields: Vec<AbiStructField>,
}

impl AbiStructDef {
    /// Creates a new struct definition from the provided fields.
    pub fn new(fields: Vec<AbiStructField>) -> Self {
        Self { fields }
    }
}

/// Field within a named struct definition
#[cfg_attr(feature = "std", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct AbiStructField {
    /// Field name
    pub name: FieldName,
    /// Field value type
    #[serde(rename = "type")]
    pub r#type: AbiValueType,
    /// Doc comments extracted from the field
    #[serde(default)]
    pub docs: Vec<String>,
}

impl AbiStructField {
    /// Helper constructor for struct fields
    pub fn new(name: impl Into<FieldName>, r#type: AbiValueType, docs: Vec<String>) -> Self {
        Self {
            name: name.into(),
            r#type,
            docs,
        }
    }
}

/// Self-storage schema for component struct serialization.
///
/// This schema describes the structure of a component's self-storage, allowing
/// client code to deserialize the component's state from storage reads.
#[cfg_attr(feature = "std", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct AbiSelfStorageSchema {
    /// The name of the component struct in the contract source code.
    /// Used to generate a matching struct name in client code for storage deserialization.
    pub struct_name: String,
    /// The storage key used for self-storage (human-readable string).
    /// At runtime, this is hashed with SHA256 to produce the actual storage key bytes.
    pub key: String,
    /// Fields of the component struct in declaration order.
    /// Used for Borsh deserialization of the stored blob.
    pub fields: Vec<AbiStructField>,
}

impl AbiSelfStorageSchema {
    /// Creates a new self-storage schema.
    ///
    /// Parameters: `struct_name` (component struct name from contract), `key` (human-readable storage key string),
    /// and `fields` (component struct fields in declaration order).
    pub fn new(
        struct_name: impl Into<String>,
        key: impl Into<String>,
        fields: Vec<AbiStructField>,
    ) -> Self {
        Self {
            struct_name: struct_name.into(),
            key: key.into(),
            fields,
        }
    }
}

/// Named enum definition with strongly typed variants.
///
/// The wire format discriminant is derived from the variant's position in the [`variants`](Self::variants)
/// vector (0, 1, 2, ...). This matches Borsh's default wire format, which writes the variant's
/// position as a `u8` byte.
///
/// **Note:** Explicit Rust discriminant values (e.g., `Foo = 100`) do not affect the ABI.
/// Only the declaration order matters.
///
/// Maximum 256 variants (Borsh uses `u8` for the index).
#[cfg_attr(feature = "std", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
#[serde(try_from = "RawAbiEnumDef")]
pub struct AbiEnumDef {
    /// Ordered variants, preserving source order.
    pub variants: Vec<AbiVariant>,
}

/// Serde-facing representation of `AbiEnumDef`.
///
/// We convert into this shape first so that invariants (variant count,
/// duplicate name checks, etc.) can be enforced before publishing an `AbiEnumDef`.
#[cfg_attr(feature = "std", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
struct RawAbiEnumDef {
    variants: Vec<AbiVariant>,
}

impl From<AbiEnumDef> for RawAbiEnumDef {
    fn from(value: AbiEnumDef) -> Self {
        Self {
            variants: value.variants,
        }
    }
}

impl TryFrom<RawAbiEnumDef> for AbiEnumDef {
    type Error = AbiEnumValidationError;

    fn try_from(raw: RawAbiEnumDef) -> Result<Self, Self::Error> {
        AbiEnumDef::new(raw.variants)
    }
}

/// Physical representation of a single enum variant.
///
/// The wire format discriminant is derived from the variant's position in the
/// parent [`AbiEnumDef::variants`] vector (0, 1, 2, ...). This matches Borsh's
/// default serialization which writes the variant index as a `u8` byte.
#[cfg_attr(feature = "std", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct AbiVariant {
    /// Variant identifier
    pub name: VariantName,
    /// Optional tuple or named fields encoded alongside the discriminant.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fields: Option<AbiVariantFields>,
    /// Doc comments captured from source
    #[serde(default)]
    pub docs: Vec<String>,
}

impl AbiVariant {
    pub fn unit(name: impl Into<VariantName>) -> Self {
        Self {
            name: name.into(),
            fields: None,
            docs: Vec::new(),
        }
    }

    pub fn tuple(name: impl Into<VariantName>, fields: Vec<AbiValueType>) -> Self {
        Self {
            name: name.into(),
            fields: Some(AbiVariantFields::Tuple(fields)),
            docs: Vec::new(),
        }
    }

    pub fn named(name: impl Into<VariantName>, fields: Vec<AbiStructField>) -> Self {
        Self {
            name: name.into(),
            fields: Some(AbiVariantFields::Named(fields)),
            docs: Vec::new(),
        }
    }
}

/// Enum variant payload layout.
///
/// Represents the data carried by an enum variant beyond its discriminant.
///
/// # Example
///
/// Given this Rust enum:
///
/// ```ignore
/// enum Message {
///     Quit,                           // Unit variant  -> fields: None
///     Move { x: i32, y: i32 },        // Named variant -> fields: Some(Named([...]))
///     Write(String),                  // Tuple variant -> fields: Some(Tuple([...]))
///     ChangeColor(u8, u8, u8),        // Tuple variant -> fields: Some(Tuple([...]))
/// }
/// ```
///
/// The ABI represents each variant's payload as:
/// - `Quit`: `fields: None`
/// - `Move`: `fields: Some(Named([AbiStructField { name: "x", .. }, AbiStructField { name: "y", .. }]))`
/// - `Write`: `fields: Some(Tuple([AbiValueType::Primitive(String)]))`
/// - `ChangeColor`: `fields: Some(Tuple([AbiValueType::Primitive(U8), ...]))`
#[cfg_attr(feature = "std", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
#[serde(rename_all = "snake_case")]
pub enum AbiVariantFields {
    Tuple(Vec<AbiValueType>),
    Named(Vec<AbiStructField>),
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum AbiEnumValidationError {
    #[error("Enum has {count} variants, but Borsh supports at most 256 (u8 index range)")]
    TooManyVariants { count: usize },
    #[error("Enum variant name '{name}' is duplicated")]
    DuplicateVariantName { name: VariantName },
}

impl AbiEnumDef {
    /// Creates a new enum definition with the given variants.
    ///
    /// Performs full validation before returning:
    /// - At most 256 variants (Borsh uses u8 index)
    /// - Variant names must be unique
    ///
    /// The wire format discriminant is implicitly the variant's index in the vector (0, 1, 2, ...),
    /// so no explicit discriminant validation is needed.
    ///
    /// # Errors
    ///
    /// Returns [`AbiEnumValidationError`] if any validation fails.
    pub fn new(variants: Vec<AbiVariant>) -> Result<Self, AbiEnumValidationError> {
        Self::validate_variants(&variants)?;
        Ok(Self { variants })
    }

    /// Validates enum variants for ABI compatibility with Borsh wire format.
    ///
    /// Performs two checks:
    /// 1. **Variant count** - At most 256 variants (Borsh uses u8 for variant index)
    /// 2. **Unique variant names** - No two variants may share the same name
    ///
    /// The wire format discriminant is implicitly the variant's position in the vector.
    ///
    /// # Errors
    ///
    /// Returns the first validation error encountered.
    pub fn validate_variants(variants: &[AbiVariant]) -> Result<(), AbiEnumValidationError> {
        // Check variant count (Borsh uses u8 index, so max 256)
        if variants.len() > 256 {
            return Err(AbiEnumValidationError::TooManyVariants {
                count: variants.len(),
            });
        }

        // `no_std + alloc` friendly duplicate check.
        // ABI enums are capped at 256 variants, so O(n^2) is bounded and avoids hashing deps.
        let mut seen_names: Vec<VariantName> = Vec::with_capacity(variants.len());
        for variant in variants {
            if seen_names.contains(&variant.name) {
                return Err(AbiEnumValidationError::DuplicateVariantName {
                    name: variant.name.clone(),
                });
            }
            seen_names.push(variant.name.clone());
        }
        Ok(())
    }

    /// Re-validates an existing enum definition.
    ///
    /// Useful after deserialization or manual modification to ensure invariants hold.
    pub fn ensure_valid(&self) -> Result<(), AbiEnumValidationError> {
        Self::validate_variants(&self.variants)
    }
}

/// Imported type definition metadata
#[cfg_attr(feature = "std", derive(schemars::JsonSchema))]
#[derive(
    Debug,
    Clone,
    Serialize,
    Deserialize,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    bon::Builder,
)]
pub struct AbiImportedDef {
    /// Fully-qualified path that can be resolved by downstream tooling.
    pub path: SystemPath,
    /// Canonical fallback describing the physical layout of the import.
    pub layout: Box<AbiValueType>,
    /// Generic type arguments, empty for non-generic types.
    ///
    /// For generic system types like `CallbackResult<T>`, this contains the
    /// concrete type arguments (e.g., `[Primitive(Bool)]` for `CallbackResult<bool>`).
    #[builder(default)]
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub type_args: Vec<AbiMethodValueType>,
}

/// Contract reference definition with validation metadata.
///
/// This enum captures the validation parameters for contract reference types,
/// enabling ABI consumers to understand what address or code ID a reference
/// type validates against.
///
/// Uses compact addressing:
/// - Instance: `contract` field with format "deployer_entity::component_index"
/// - Implementation: `code_id` field with format "pusher_entity::push_index"
///
/// ## JSON Format
///
/// Instance references serialize as:
/// ```json
/// {
///   "instance": {
///     "component_code_name": "token-mock",
///     "contract_instance_name": "alpha",
///     "contract": "656e746974795f30...::1"
///   }
/// }
/// ```
///
/// Implementation references serialize as:
/// ```json
/// {
///   "implementation": {
///     "component_code_name": "token-mock",
///     "code_id": "656e746974795f30...::1"
///   }
/// }
/// ```
#[cfg_attr(feature = "std", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
#[serde(rename_all = "snake_case")]
pub enum AbiContractRefDef {
    /// Instance reference - validates contract address using compact `contract` field.
    /// Format: "deployer_entity::component_index"
    Instance {
        /// Component code name (e.g., "token-mock")
        component_code_name: ComponentCodeName,
        /// Contract instance name (e.g., "alpha", "beta", or "alpha::root" for component refs)
        contract_instance_name: ContractInstanceName,
        /// Compact contract address "deployer_entity::component_index"
        #[serde(skip_serializing_if = "Option::is_none")]
        contract: Option<String>,
        /// Component type index for component-level references.
        /// When present, validates both contract address AND component type index.
        #[serde(skip_serializing_if = "Option::is_none")]
        component_type_index: Option<u32>,
    },
    /// Implementation reference - validates code ID using compact `code_id` field.
    /// Format: "pusher_entity::push_index"
    Implementation {
        /// Component code name (e.g., "token-mock")
        component_code_name: ComponentCodeName,
        /// Compact code ID "pusher_entity::push_index"
        #[serde(skip_serializing_if = "Option::is_none")]
        code_id: Option<String>,
        /// Component type index for component-level references.
        /// When present, validates both code ID AND component type index.
        #[serde(skip_serializing_if = "Option::is_none")]
        component_type_index: Option<u32>,
    },
    /// Self-reference - validates same contract instance + component type index at runtime.
    /// Unlike Instance/Implementation refs, the contract address is not known at compile time.
    SelfRef {
        /// Component name (e.g., "holder", "root")
        component_name: ComponentName,
        /// Component type index for runtime validation
        component_type_index: u32,
    },
}

impl AbiContractRefDef {
    /// Creates a new instance reference (validates contract address only).
    pub fn instance(
        component_code_name: impl Into<ComponentCodeName>,
        contract_instance_name: impl Into<ContractInstanceName>,
        contract: Option<String>,
    ) -> Self {
        Self::Instance {
            component_code_name: component_code_name.into(),
            contract_instance_name: contract_instance_name.into(),
            contract,
            component_type_index: None,
        }
    }

    /// Creates a new instance component reference (validates contract address AND component type index).
    pub fn instance_component(
        component_code_name: impl Into<ComponentCodeName>,
        contract_instance_name: impl Into<ContractInstanceName>,
        contract: Option<String>,
        component_type_index: u32,
    ) -> Self {
        Self::Instance {
            component_code_name: component_code_name.into(),
            contract_instance_name: contract_instance_name.into(),
            contract,
            component_type_index: Some(component_type_index),
        }
    }

    /// Creates a new implementation reference (validates code ID only).
    pub fn implementation(
        component_code_name: impl Into<ComponentCodeName>,
        code_id: Option<String>,
    ) -> Self {
        Self::Implementation {
            component_code_name: component_code_name.into(),
            code_id,
            component_type_index: None,
        }
    }

    /// Creates a new implementation component reference (validates code ID AND component type index).
    pub fn implementation_component(
        component_code_name: impl Into<ComponentCodeName>,
        code_id: Option<String>,
        component_type_index: u32,
    ) -> Self {
        Self::Implementation {
            component_code_name: component_code_name.into(),
            code_id,
            component_type_index: Some(component_type_index),
        }
    }

    /// Creates a new self-reference (validates same contract instance + component type index at runtime).
    pub fn self_ref(component_name: impl Into<ComponentName>, component_type_index: u32) -> Self {
        Self::SelfRef {
            component_name: component_name.into(),
            component_type_index,
        }
    }

    /// Returns the component code name for Instance/Implementation refs.
    ///
    /// # Panics
    ///
    /// Panics if called on a SelfRef variant. Use `self_ref_component_name()` for SelfRef.
    pub fn component_code_name(&self) -> &ComponentCodeName {
        match self {
            Self::Instance {
                component_code_name,
                ..
            } => component_code_name,
            Self::Implementation {
                component_code_name,
                ..
            } => component_code_name,
            Self::SelfRef { .. } => {
                panic!("component_code_name() called on SelfRef - use self_ref_component_name()")
            }
        }
    }

    /// Returns the component name for SelfRef variants.
    pub fn self_ref_component_name(&self) -> Option<&ComponentName> {
        match self {
            Self::SelfRef { component_name, .. } => Some(component_name),
            _ => None,
        }
    }

    /// Returns true if this is an instance reference.
    pub fn is_instance(&self) -> bool {
        matches!(self, Self::Instance { .. })
    }

    /// Returns true if this is an implementation reference.
    pub fn is_implementation(&self) -> bool {
        matches!(self, Self::Implementation { .. })
    }

    /// Returns true if this is a self-reference.
    pub fn is_self_ref(&self) -> bool {
        matches!(self, Self::SelfRef { .. })
    }

    /// Returns true if this is a component-level reference (has component_type_index).
    pub fn is_component_ref(&self) -> bool {
        self.component_type_index().is_some()
    }

    /// Returns the component type index if present.
    pub fn component_type_index(&self) -> Option<u32> {
        match self {
            Self::Instance {
                component_type_index,
                ..
            } => *component_type_index,
            Self::Implementation {
                component_type_index,
                ..
            } => *component_type_index,
            Self::SelfRef {
                component_type_index,
                ..
            } => Some(*component_type_index),
        }
    }

    /// Parse the `contract` field into (entity_hex, component_index).
    ///
    /// Returns `None` if this is not an instance reference or if the field is missing/malformed.
    pub fn parse_contract(&self) -> Option<(String, u32)> {
        match self {
            Self::Instance { contract, .. } => {
                contract.as_ref().and_then(|c| parse_compact_address(c))
            }
            _ => None,
        }
    }

    /// Parse the `code_id` field into (pusher_entity_hex, push_index).
    ///
    /// Returns `None` if this is not an implementation reference or if the field is missing/malformed.
    pub fn parse_code_id(&self) -> Option<(String, u32)> {
        match self {
            Self::Implementation { code_id, .. } => {
                code_id.as_ref().and_then(|c| parse_compact_address(c))
            }
            _ => None,
        }
    }

    /// Returns the contract instance name for instance types, "implementation" for implementation,
    /// or the component name for self-refs.
    pub fn contract_instance_name_or_default(&self) -> &str {
        match self {
            Self::Instance {
                contract_instance_name,
                ..
            } => contract_instance_name.as_ref(),
            Self::Implementation { .. } => "implementation",
            Self::SelfRef { component_name, .. } => component_name.as_ref(),
        }
    }
}

/// Parse a compact address in format "entity_hex::index" into (entity, index).
///
/// Returns `None` if the format is invalid (wrong format, empty entity, or unparseable index).
pub fn parse_compact_address(s: &str) -> Option<(String, u32)> {
    let parts: Vec<&str> = s.split(CONTRACT_REF_SEPARATOR).collect();
    if parts.len() != 2 {
        return None;
    }
    let entity = parts[0].to_string();
    if entity.is_empty() {
        return None;
    }
    let index = parts[1].parse::<u32>().ok()?;
    Some((entity, index))
}

/// Format a compact address from entity hex and index.
pub fn format_compact_address(entity_hex: &str, index: u32) -> String {
    format!("{entity_hex}::{index}")
}

/// Canonical primitive Rust types supported by ABI generation
#[cfg_attr(feature = "std", derive(schemars::JsonSchema))]
#[derive(
    Debug,
    Clone,
    Copy,
    Serialize,
    Deserialize,
    PartialEq,
    Eq,
    Hash,
    BorshSerialize,
    BorshDeserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum PrimitiveType {
    Bool,
    String,
    U8,
    U16,
    U32,
    U64,
    U128,
    I8,
    I16,
    I32,
    I64,
    I128,
}

impl PrimitiveType {
    pub const fn as_str(&self) -> &'static str {
        match self {
            PrimitiveType::Bool => "bool",
            PrimitiveType::String => "String",
            PrimitiveType::U8 => "u8",
            PrimitiveType::U16 => "u16",
            PrimitiveType::U32 => "u32",
            PrimitiveType::U64 => "u64",
            PrimitiveType::U128 => "u128",
            PrimitiveType::I8 => "i8",
            PrimitiveType::I16 => "i16",
            PrimitiveType::I32 => "i32",
            PrimitiveType::I64 => "i64",
            PrimitiveType::I128 => "i128",
        }
    }
}

/// Error returned when parsing an unknown primitive type name.
/// Wraps the offending type name as a string.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("Unknown primitive type: {0}")]
pub struct UnknownPrimitiveType(String);

impl TryFrom<&str> for PrimitiveType {
    type Error = UnknownPrimitiveType;

    fn try_from(name: &str) -> Result<Self, Self::Error> {
        let normalized = name.to_ascii_lowercase();
        match normalized.as_str() {
            "bool" => Ok(Self::Bool),
            "string" => Ok(Self::String),
            "u8" => Ok(Self::U8),
            "u16" => Ok(Self::U16),
            "u32" => Ok(Self::U32),
            "u64" => Ok(Self::U64),
            "u128" => Ok(Self::U128),
            "i8" => Ok(Self::I8),
            "i16" => Ok(Self::I16),
            "i32" => Ok(Self::I32),
            "i64" => Ok(Self::I64),
            "i128" => Ok(Self::I128),
            _ => Err(UnknownPrimitiveType(name.to_string())),
        }
    }
}

impl fmt::Display for PrimitiveType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use crate::abi::abi_v1::AbiEncoding;

    #[cfg(not(feature = "std"))]
    use alloc::{boxed::Box, format, string::ToString, vec, vec::Vec};

    use super::{
        AbiContract, AbiContractRefDef, AbiEnumDef, AbiEnumValidationError, AbiImportedDef,
        AbiMethod, AbiMethodValidationError, AbiMethodValueType, AbiParam, AbiStructDef,
        AbiStructField, AbiTypeDefinition, AbiValueType, AbiVariant, AbiVariantFields,
        AccessModifier, ComponentTypeIndex, FieldName, GasLimit, PrimitiveType, SystemPath,
        VariantName,
    };
    use serde_json::json;

    fn field(name: &str, ty: AbiValueType) -> AbiStructField {
        AbiStructField::new(name, ty, Vec::new())
    }

    #[test]
    fn abi_value_type_serializes_core_variants() {
        let primitive_json =
            serde_json::to_value(AbiValueType::primitive(PrimitiveType::U64)).unwrap();
        assert_eq!(primitive_json, json!({ "primitive": "u64" }));

        let named_json = serde_json::to_value(AbiValueType::named("Receipt")).unwrap();
        assert_eq!(named_json, json!({ "named": "Receipt" }));

        let tuple_json = serde_json::to_value(AbiValueType::tuple(vec![
            AbiValueType::primitive(PrimitiveType::Bool),
            AbiValueType::named("Receipt"),
        ]))
        .unwrap();
        assert_eq!(
            tuple_json,
            json!({ "tuple": [ { "primitive": "bool" }, { "named": "Receipt" } ] })
        );

        let vector_json = serde_json::to_value(AbiValueType::vector(AbiValueType::primitive(
            PrimitiveType::U8,
        )))
        .unwrap();
        assert_eq!(vector_json, json!({ "vector": { "primitive": "u8" } }));

        let option_json =
            serde_json::to_value(AbiValueType::option(AbiValueType::named("Receipt"))).unwrap();
        assert_eq!(option_json, json!({ "option": { "named": "Receipt" } }));

        let array_json = serde_json::to_value(AbiValueType::array(
            AbiValueType::primitive(PrimitiveType::U8),
            64,
        ))
        .unwrap();
        assert_eq!(
            array_json,
            json!({ "array": { "inner": { "primitive": "u8" }, "length": 64 } })
        );
    }

    #[test]
    fn abi_enum_definition_serializes_variants() {
        // Wire format discriminant is the variant's position in the vector (0, 1, 2)
        let enum_def = AbiEnumDef {
            variants: vec![
                AbiVariant {
                    name: VariantName::from("Empty"),
                    fields: None,
                    docs: vec![],
                },
                AbiVariant {
                    name: VariantName::from("TupleVariant"),
                    fields: Some(AbiVariantFields::Tuple(vec![
                        AbiValueType::primitive(PrimitiveType::U64),
                        AbiValueType::named("Receipt"),
                    ])),
                    docs: vec![],
                },
                AbiVariant {
                    name: VariantName::from("Named"),
                    fields: Some(AbiVariantFields::Named(vec![field(
                        "value",
                        AbiValueType::primitive(PrimitiveType::U8),
                    )])),
                    docs: vec![" variant docs".into()],
                },
            ],
        };

        let json_value = serde_json::to_value(enum_def).expect("serialize enum");
        assert_eq!(
            json_value,
            json!({
                "variants": [
                    { "name": "Empty", "docs": [] },
                    {
                        "name": "TupleVariant",
                        "fields": {
                            "tuple": [
                                { "primitive": "u64" },
                                { "named": "Receipt" }
                            ]
                        },
                        "docs": []
                    },
                    {
                        "name": "Named",
                        "fields": {
                            "named": [
                                { "name": "value", "type": { "primitive": "u8" }, "docs": [] }
                            ]
                        },
                        "docs": [" variant docs"]
                    }
                ]
            })
        );
    }

    #[test]
    fn abi_enum_accepts_256_variants() {
        // Borsh uses u8 for variant index, so max 256 variants
        let variants: Vec<AbiVariant> = (0u16..256)
            .map(|i| AbiVariant {
                name: VariantName::from(format!("Variant{i}")),
                fields: None,
                docs: Vec::new(),
            })
            .collect();

        AbiEnumDef::new(variants).expect("256 variants should be allowed");
    }

    #[test]
    fn abi_enum_rejects_257_variants() {
        // More than 256 variants exceeds u8 index range
        let variants: Vec<AbiVariant> = (0u16..257)
            .map(|i| AbiVariant {
                name: VariantName::from(format!("Variant{i}")),
                fields: None,
                docs: Vec::new(),
            })
            .collect();

        let err = AbiEnumDef::new(variants).expect_err("257 variants should be rejected");
        assert!(
            matches!(err, AbiEnumValidationError::TooManyVariants { count: 257 }),
            "Unexpected error: {err}"
        );
    }

    #[test]
    fn abi_enum_rejects_duplicate_variant_names() {
        let err = AbiEnumDef::validate_variants(&[
            AbiVariant {
                name: VariantName::from("Dup"),
                fields: None,
                docs: Vec::new(),
            },
            AbiVariant {
                name: VariantName::from("Dup"),
                fields: None,
                docs: Vec::new(),
            },
        ])
        .expect_err("duplicate names should be rejected");

        assert!(
            matches!(err, AbiEnumValidationError::DuplicateVariantName { .. }),
            "Unexpected error: {err}"
        );
    }

    #[test]
    fn abi_enum_accepts_unique_variant_names() {
        AbiEnumDef::validate_variants(&[
            AbiVariant {
                name: VariantName::from("A"),
                fields: None,
                docs: Vec::new(),
            },
            AbiVariant {
                name: VariantName::from("B"),
                fields: None,
                docs: Vec::new(),
            },
            AbiVariant {
                name: VariantName::from("C"),
                fields: None,
                docs: Vec::new(),
            },
        ])
        .expect("unique variant names should be valid");
    }

    #[test]
    fn test_gas_serialization_with_values() {
        let method = AbiMethod::builder()
            .name("test_method".into())
            .access_modifier(AccessModifier::Public)
            .params(vec![])
            .returns(vec![])
            .is_async(false)
            .min_gas(GasLimit::new(1000))
            .max_gas(GasLimit::new(5000))
            .build()
            .expect("valid gas bounds");

        let json = serde_json::to_string_pretty(&method).expect("Failed to serialize");

        assert!(json.contains("\"min_gas\": \"1000\""));
        assert!(json.contains("\"max_gas\": \"5000\""));

        let deserialized: AbiMethod = serde_json::from_str(&json).expect("Failed to deserialize");
        assert_eq!(
            deserialized.min_gas.expect("min_gas should be Some").get(),
            1000
        );
        assert_eq!(
            deserialized.max_gas.expect("max_gas should be Some").get(),
            5000
        );
    }

    #[test]
    fn test_gas_serialization_with_none_values() {
        let method = AbiMethod::builder()
            .name("test_method".into())
            .access_modifier(AccessModifier::View)
            .params(vec![])
            .returns(vec![])
            .is_async(true)
            .build()
            .expect("valid method");

        let json = serde_json::to_string_pretty(&method).expect("Failed to serialize");
        assert!(!json.contains("min_gas"));
        assert!(!json.contains("max_gas"));

        let deserialized: AbiMethod = serde_json::from_str(&json).expect("Failed to deserialize");
        assert!(deserialized.min_gas.is_none());
        assert!(deserialized.max_gas.is_none());
    }

    #[test]
    fn test_builder() {
        let method = AbiMethod::builder()
            .name("test".into())
            .access_modifier(AccessModifier::Public)
            .params(vec![])
            .returns(vec![])
            .is_async(false)
            .min_gas(GasLimit::new(1000))
            .max_gas(GasLimit::new(5000))
            .build()
            .expect("valid gas bounds");

        assert_eq!(method.name, "test");
        assert_eq!(method.min_gas.expect("min_gas should be Some").get(), 1000);
        assert_eq!(method.max_gas.expect("max_gas should be Some").get(), 5000);
    }

    #[test]
    fn test_builder_validates_gas_bounds() {
        let result = AbiMethod::builder()
            .name("bad".into())
            .access_modifier(AccessModifier::Public)
            .params(vec![])
            .returns(vec![])
            .is_async(false)
            .min_gas(GasLimit::new(100))
            .max_gas(GasLimit::new(50))
            .build();

        let err = result.expect_err("should fail validation");
        assert!(
            matches!(
                err,
                AbiMethodValidationError::GasBoundsInvalid {
                    min: 100,
                    max: 50,
                    ..
                }
            ),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn test_gas_u128_extremes() {
        let method = AbiMethod::builder()
            .name("test_max".into())
            .access_modifier(AccessModifier::Public)
            .params(vec![])
            .returns(vec![])
            .is_async(false)
            .min_gas(GasLimit::new(0))
            .max_gas(GasLimit::new(u128::MAX))
            .build()
            .expect("valid gas bounds");

        let json = serde_json::to_string_pretty(&method).expect("Failed to serialize");
        assert!(json.contains("\"min_gas\": \"0\""));
        assert!(json.contains(&format!("\"max_gas\": \"{}\"", u128::MAX)));

        let deserialized: AbiMethod = serde_json::from_str(&json).expect("Failed to deserialize");
        assert_eq!(deserialized.min_gas.unwrap().get(), 0);
        assert_eq!(deserialized.max_gas.unwrap().get(), u128::MAX);
    }

    #[test]
    fn test_gas_value_above_u128_max_fails() {
        let invalid_json = json!({
            "name": "test_overflow",
            "access_modifier": "public",
            "params": [],
            "returns": [],
            "is_async": false,
            "min_gas": "340282366920938463463374607431768211456"
        });

        let result = serde_json::from_value::<AbiMethod>(invalid_json);
        assert!(result.is_err());
    }

    #[test]
    fn abi_method_rejects_min_greater_than_max() {
        let invalid_json = json!({
            "name": "bad_range",
            "access_modifier": "public",
            "params": [],
            "returns": [],
            "is_async": false,
            "min_gas": "20",
            "max_gas": "10"
        });

        let err = serde_json::from_value::<AbiMethod>(invalid_json).expect_err("should fail");
        let err = err.to_string();
        assert!(
            err.contains("min_gas 20 exceeds max_gas 10"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn abi_method_accepts_valid_gas_bounds() {
        let valid_json = json!({
            "name": "ok",
            "access_modifier": "public",
            "params": [],
            "returns": [],
            "is_async": false,
            "min_gas": "10",
            "max_gas": "10"
        });

        serde_json::from_value::<AbiMethod>(valid_json).expect("valid gas bounds should parse");
    }

    #[test]
    fn abi_method_serializes_unit_returns_as_empty_vector() {
        let method = AbiMethod::builder()
            .name("unit".into())
            .access_modifier(AccessModifier::Public)
            .params(vec![])
            .returns(vec![])
            .is_async(false)
            .build()
            .expect("valid method");

        let json_value =
            serde_json::to_value(&method).expect("unit return method should serialize");
        assert_eq!(json_value["returns"], json!([]));
    }

    #[test]
    fn abi_value_types_are_structured() {
        let method = AbiMethod::builder()
            .name("complex".into())
            .access_modifier(AccessModifier::Public)
            .params(vec![
                AbiParam::new(
                    "payload",
                    AbiMethodValueType::vector(AbiMethodValueType::primitive(PrimitiveType::U8)),
                ),
                AbiParam::new(
                    "signature",
                    AbiMethodValueType::array(AbiMethodValueType::primitive(PrimitiveType::U8), 64),
                ),
            ])
            .returns(vec![
                AbiParam::new(
                    "return_0",
                    AbiMethodValueType::primitive(PrimitiveType::Bool),
                ),
                AbiParam::new(
                    "return_1",
                    AbiMethodValueType::option(AbiMethodValueType::named("Receipt")),
                ),
            ])
            .is_async(false)
            .build()
            .expect("valid method");

        let json = serde_json::to_value(&method).expect("serialize method");
        assert_eq!(
            json["params"][0]["type"],
            json!({ "vector": { "primitive": "u8" } })
        );
        assert_eq!(
            json["params"][1]["type"],
            json!({ "array": { "inner": { "primitive": "u8" }, "length": 64 } })
        );
        assert_eq!(
            json["returns"],
            json!([
                { "name": "return_0", "type": { "primitive": "bool" } },
                { "name": "return_1", "type": { "option": { "named": "Receipt" } } }
            ])
        );
    }

    #[test]
    fn abi_method_rejects_inline_struct_params() {
        let inline_struct_param = json!({
            "name": "inline_struct",
            "access_modifier": "public",
            "params": [{
                "name": "input",
                "type": {
                    "struct": {
                        "fields": [
                            {
                                "name": "value",
                                "type": { "primitive": "u64" },
                                "docs": []
                            }
                        ]
                    }
                }
            }],
            "returns": [],
            "is_async": false
        });

        let result = serde_json::from_value::<AbiMethod>(inline_struct_param);
        assert!(
            result.is_err(),
            "inline structs inside methods must be rejected"
        );
    }

    #[test]
    fn abi_method_rejects_inline_enum_returns() {
        let inline_enum_return = json!({
            "name": "inline_enum",
            "access_modifier": "public",
            "params": [],
            "returns": [{
                "name": "result",
                "type": {
                    "enum": {
                        "variants": [{
                            "name": "Variant",
                            "docs": [],
                            "fields": {
                                "tuple": [{ "primitive": "bool" }]
                            }
                        }]
                    }
                }
            }],
            "is_async": false
        });

        let result = serde_json::from_value::<AbiMethod>(inline_enum_return);
        assert!(
            result.is_err(),
            "inline enums inside methods must be rejected"
        );
    }

    #[test]
    fn abi_method_accepts_allowed_value_shapes() {
        let method_json = json!({
            "name": "allowed",
            "access_modifier": "public",
            "params": [
                { "name": "primitive", "type": { "primitive": "u64" } },
                { "name": "named", "type": { "named": "MyType" } },
                { "name": "array", "type": { "array": { "inner": { "primitive": "u8" }, "length": 32 } } },
                { "name": "vector", "type": { "vector": { "named": "Receipt" } } },
                { "name": "tuple", "type": { "tuple": [
                    { "primitive": "bool" },
                    { "named": "Receipt" }
                ] } },
                { "name": "option", "type": { "option": { "named": "Receipt" } } },
                { "name": "imported", "type": { "imported": {
                    "path": "sys::Address",
                    "layout": { "primitive": "u128" }
                } } }
            ],
            "returns": [],
            "is_async": false
        });

        let method =
            serde_json::from_value::<AbiMethod>(method_json).expect("allowed shapes should parse");
        assert_eq!(method.params.len(), 7);
    }

    #[test]
    fn types_and_docs_always_serialize_even_when_empty() {
        let contract = AbiContract::builder()
            .contract_name("test_contract".into())
            .encoding(AbiEncoding::Borsh)
            .module_name("system".into())
            .component_type_index(ComponentTypeIndex::new(0))
            .methods(vec![
                AbiMethod::builder()
                    .name("noop".into())
                    .access_modifier(AccessModifier::Public)
                    .params(vec![])
                    .returns(vec![])
                    .is_async(false)
                    .build()
                    .expect("valid method"),
            ])
            .types(vec![
                AbiTypeDefinition::builder()
                    .name("Example".into())
                    .docs(Vec::new())
                    .def(AbiValueType::Struct(AbiStructDef {
                        fields: vec![field("value", AbiValueType::primitive(PrimitiveType::U32))],
                    }))
                    .build(),
            ])
            .build();

        let json_value = serde_json::to_value(&contract).expect("serialize contract");
        assert!(json_value.get("types").is_some());
        let type_entry = json_value["types"]
            .as_array()
            .and_then(|arr| arr.first())
            .expect("type entry serialized");
        assert!(type_entry.get("docs").is_some());
        let first_field = type_entry["def"]["struct"]["fields"]
            .as_array()
            .and_then(|arr| arr.first())
            .expect("field serialized");
        assert!(first_field.get("docs").is_some());
    }

    #[test]
    fn abi_contract_serializes_types_section() {
        let contract = AbiContract::builder()
            .contract_name("test_contract".into())
            .encoding(AbiEncoding::Borsh)
            .module_name("holder".into())
            .component_type_index(ComponentTypeIndex::new(2))
            .methods(vec![
                AbiMethod::builder()
                    .name("noop".into())
                    .access_modifier(AccessModifier::Public)
                    .params(vec![AbiParam::new(
                        "player",
                        AbiMethodValueType::named("Player"),
                    )])
                    .returns(vec![])
                    .is_async(false)
                    .build()
                    .expect("valid method"),
            ])
            .types(vec![
                AbiTypeDefinition::builder()
                    .name("Player".into())
                    .docs(vec![" Player struct".into()])
                    .def(AbiValueType::Struct(AbiStructDef {
                        fields: vec![
                            AbiStructField {
                                name: FieldName::from("name"),
                                r#type: AbiValueType::primitive(PrimitiveType::String),
                                docs: vec![" Player name".into()],
                            },
                            AbiStructField {
                                name: FieldName::from("inventory"),
                                r#type: AbiValueType::vector(AbiValueType::named("Item")),
                                docs: vec![],
                            },
                        ],
                    }))
                    .build(),
                AbiTypeDefinition::builder()
                    .name("Item".into())
                    .docs(vec![])
                    .def(AbiValueType::tuple(vec![
                        AbiValueType::primitive(PrimitiveType::U64),
                        AbiValueType::primitive(PrimitiveType::U8),
                    ]))
                    .build(),
                AbiTypeDefinition::builder()
                    .name("AmountInSubunits".into())
                    .docs(vec![" System import".into()])
                    .def(AbiValueType::Imported(
                        AbiImportedDef::builder()
                            .path(SystemPath::from("genie::AmountInSubunits"))
                            .layout(Box::new(AbiValueType::primitive(PrimitiveType::U128)))
                            .build(),
                    ))
                    .build(),
            ])
            .build();

        let json_value =
            serde_json::to_value(&contract).expect("abi contract should serialize to JSON");
        assert_eq!(
            json_value["types"],
            json!([
                {
                    "name": "Player",
                    "docs": [" Player struct"],
                    "def": {
                        "struct": {
                            "fields": [
                                {
                                    "name": "name",
                                    "type": { "primitive": "string" },
                                    "docs": [" Player name"]
                                },
                                {
                                    "name": "inventory",
                                    "type": { "vector": { "named": "Item" } },
                                    "docs": []
                                }
                            ]
                        }
                    }
                },
                {
                    "name": "Item",
                    "docs": [],
                    "def": {
                        "tuple": [
                            { "primitive": "u64" },
                            { "primitive": "u8" }
                        ]
                    }
                },
                {
                    "name": "AmountInSubunits",
                    "docs": [" System import"],
                    "def": {
                        "imported": {
                            "path": "genie::AmountInSubunits",
                            "layout": { "primitive": "u128" }
                        }
                    }
                }
            ])
        );
    }

    #[test]
    fn abi_contract_deserializes_types_section() {
        let json = json!({
            "contract_name": "demo",
            "encoding": "Borsh",
            "module_name": "issuer",
            "component_type_index": 1,
            "methods": [],
            "types": [
                {
                    "name": "Wallet",
                    "docs": [],
                    "def": {
                        "struct": {
                            "fields": [
                                {
                                    "name": "owner",
                                    "type": { "primitive": "string" },
                                    "docs": []
                                },
                                {
                                    "name": "balance",
                                    "type": { "named": "AmountInSubunits" },
                                    "docs": [" Current balance"]
                                }
                            ]
                        }
                    }
                },
                {
                    "name": "AmountInSubunits",
                    "docs": [],
                    "def": {
                        "imported": {
                            "path": "genie::AmountInSubunits",
                            "layout": { "primitive": "u128" }
                        }
                    }
                }
            ]
        });

        let contract: AbiContract =
            serde_json::from_value(json).expect("types section should deserialize");

        assert_eq!(contract.types.len(), 2);
        assert_eq!(contract.types[0].name, "Wallet");
        match &contract.types[0].def {
            AbiValueType::Struct(def) => {
                assert_eq!(def.fields.len(), 2);
                assert_eq!(def.fields[1].docs, vec![" Current balance".to_string()]);
                assert!(matches!(
                    &def.fields[0].r#type,
                    AbiValueType::Primitive(PrimitiveType::String)
                ));
                assert!(matches!(
                    &def.fields[1].r#type,
                    AbiValueType::Named(name) if name == "AmountInSubunits"
                ));
            }
            other => panic!("expected struct definition, got {other:?}"),
        }
    }

    #[test]
    fn abi_contract_defaults_types_when_missing() {
        let json = json!({
            "contract_name": "demo",
            "encoding": "Borsh",
            "module_name": "issuer",
            "component_type_index": 1,
            "methods": []
        });

        let contract: AbiContract =
            serde_json::from_value(json).expect("contract should deserialize without types");
        assert!(contract.types.is_empty());

        let serialized =
            serde_json::to_value(&contract).expect("contract should serialize back to JSON");
        assert_eq!(serialized.get("types"), Some(&json!([])));
    }

    #[test]
    fn abi_type_definition_tuple_round_trip() {
        let json = json!({
            "name": "Pair",
            "docs": [],
            "def": {
                "tuple": [
                    { "primitive": "u64" },
                    { "named": "AmountInSubunits" }
                ]
            }
        });

        let definition: AbiTypeDefinition =
            serde_json::from_value(json.clone()).expect("tuple definition should deserialize");
        assert_eq!(definition.name, "Pair");
        match &definition.def {
            AbiValueType::Tuple(fields) => {
                assert_eq!(
                    fields,
                    &vec![
                        AbiValueType::primitive(PrimitiveType::U64),
                        AbiValueType::named("AmountInSubunits")
                    ]
                );
            }
            other => panic!("expected tuple definition, got {other:?}"),
        }

        let serialized =
            serde_json::to_value(&definition).expect("tuple definition should serialize");
        assert_eq!(serialized, json);
    }

    #[test]
    fn abi_imported_definition_serializes_source_metadata() {
        let definition = AbiTypeDefinition {
            name: "AmountInSubunits".into(),
            docs: vec![],
            def: AbiValueType::Imported(
                AbiImportedDef::builder()
                    .path(SystemPath::from("genie::AmountInSubunits"))
                    .layout(Box::new(AbiValueType::primitive(PrimitiveType::U128)))
                    .build(),
            ),
        };

        let serialized =
            serde_json::to_value(&definition).expect("imported definition should serialize");
        assert_eq!(
            serialized,
            json!({
                "name": "AmountInSubunits",
                "docs": [],
                "def": {
                    "imported": {
                        "path": "genie::AmountInSubunits",
                        "layout": { "primitive": "u128" }
                    }
                }
            })
        );
    }

    #[test]
    fn abi_array_definition_serializes() {
        let definition = AbiTypeDefinition {
            name: "[u8; 32]".into(),
            docs: vec![],
            def: AbiValueType::array(AbiValueType::primitive(PrimitiveType::U8), 32),
        };

        let serialized =
            serde_json::to_value(&definition).expect("array definition should serialize");
        assert_eq!(
            serialized,
            json!({
                "name": "[u8; 32]",
                "docs": [],
                "def": {
                    "array": {
                        "inner": { "primitive": "u8" },
                        "length": 32
                    }
                }
            })
        );
    }

    #[test]
    fn abi_vec_definition_serializes() {
        let definition = AbiTypeDefinition {
            name: "Vec<u8>".into(),
            docs: vec![],
            def: AbiValueType::vector(AbiValueType::primitive(PrimitiveType::U8)),
        };

        let serialized =
            serde_json::to_value(&definition).expect("vector definition should serialize");
        assert_eq!(
            serialized,
            json!({
                "name": "Vec<u8>",
                "docs": [],
                "def": { "vector": { "primitive": "u8" } }
            })
        );
    }

    #[test]
    fn abi_value_type_tracks_array_structure() {
        let ty = AbiValueType::array(AbiValueType::primitive(PrimitiveType::U8), 32);
        match ty {
            AbiValueType::Array { inner, length } => {
                assert_eq!(length, 32);
                assert!(matches!(*inner, AbiValueType::Primitive(PrimitiveType::U8)));
            }
            other => panic!("expected array variant, got {other:?}"),
        }
    }

    #[test]
    fn primitive_type_round_trip() {
        let primitives = [
            PrimitiveType::Bool,
            PrimitiveType::String,
            PrimitiveType::U128,
            PrimitiveType::U64,
            PrimitiveType::I128,
        ];

        for primitive in primitives {
            let json = serde_json::to_string(&primitive).expect("serialize primitive");
            let parsed: PrimitiveType = serde_json::from_str(&json).expect("deserialize primitive");
            assert_eq!(primitive, parsed);
        }
    }

    #[test]
    fn primitive_type_unknown_yields_error() {
        let err = PrimitiveType::try_from("not_a_type")
            .expect_err("unknown primitive should produce an error");
        // Optional: assert on the wrapped name if needed
        let msg = err.to_string();
        assert!(msg.contains("not_a_type"));
    }

    #[test]
    fn test_gas_limit_borsh_roundtrip() {
        let original = GasLimit::new(12345);
        let bytes = borsh::to_vec(&original).expect("serialize");
        let deserialized = borsh::from_slice::<GasLimit>(&bytes).expect("deserialize");
        assert_eq!(deserialized.get(), original.get());
    }

    #[test]
    fn abi_contract_ref_def_roundtrip() {
        let ref_def = AbiContractRefDef::instance(
            "token-mock",
            "beta",
            Some("0000000000000000000000000000000000000000000000000000000000000bbb::2".to_string()),
        );

        let json = serde_json::to_string(&ref_def).expect("serialize");
        let deserialized: AbiContractRefDef = serde_json::from_str(&json).expect("deserialize");

        assert_eq!(ref_def, deserialized);
    }

    #[test]
    fn abi_contract_ref_def_implementation_roundtrip() {
        let ref_def = AbiContractRefDef::implementation(
            "token-mock",
            Some("0000000000000000000000000000000000000000000000000000000000001234::1".to_string()),
        );

        let json = serde_json::to_string(&ref_def).expect("serialize");
        let deserialized: AbiContractRefDef = serde_json::from_str(&json).expect("deserialize");

        assert_eq!(ref_def, deserialized);
    }

    #[test]
    fn abi_type_definition_with_contract_ref() {
        let type_def = AbiTypeDefinition::builder()
            .name("Alpha".into())
            .docs(vec!["Contract reference to token-mock::alpha".to_string()])
            .def(AbiValueType::ContractRef(AbiContractRefDef::instance(
                "token-mock",
                "alpha",
                Some("0xaaa::1".to_string()),
            )))
            .build();

        let json_value = serde_json::to_value(&type_def).expect("serialize");
        assert_eq!(json_value["name"], "Alpha");
        assert!(json_value["def"]["contract_ref"].is_object());
        assert_eq!(
            json_value["def"]["contract_ref"]["instance"]["component_code_name"],
            "token-mock"
        );
    }

    #[test]
    fn abi_contract_ref_def_helper_methods() {
        let instance =
            AbiContractRefDef::instance("token-mock", "alpha", Some("abc123::42".to_string()));
        let implementation =
            AbiContractRefDef::implementation("token-mock", Some("def456::7".to_string()));

        // Test is_instance / is_implementation
        assert!(instance.is_instance());
        assert!(!instance.is_implementation());
        assert!(!implementation.is_instance());
        assert!(implementation.is_implementation());

        // Test component_code_name
        assert_eq!(instance.component_code_name().as_ref(), "token-mock");
        assert_eq!(implementation.component_code_name().as_ref(), "token-mock");

        // Test contract_instance_name_or_default
        assert_eq!(instance.contract_instance_name_or_default(), "alpha");
        assert_eq!(
            implementation.contract_instance_name_or_default(),
            "implementation"
        );

        // Test parse_contract / parse_code_id
        let (entity, index) = instance.parse_contract().expect("should parse contract");
        assert_eq!(entity, "abc123");
        assert_eq!(index, 42);
        assert!(instance.parse_code_id().is_none());

        let (pusher, push_idx) = implementation
            .parse_code_id()
            .expect("should parse code_id");
        assert_eq!(pusher, "def456");
        assert_eq!(push_idx, 7);
        assert!(implementation.parse_contract().is_none());
    }

    #[test]
    fn parse_compact_address_works() {
        let (entity, index) = super::parse_compact_address("abc123::42").expect("should parse");
        assert_eq!(entity, "abc123");
        assert_eq!(index, 42);
    }

    #[test]
    fn parse_compact_address_rejects_invalid() {
        assert!(super::parse_compact_address("no_separator").is_none());
        assert!(super::parse_compact_address("entity::not_a_number").is_none());
        assert!(super::parse_compact_address("too::many::parts").is_none());
        assert!(super::parse_compact_address("::42").is_none()); // empty entity
    }

    #[test]
    fn format_compact_address_works() {
        let result = super::format_compact_address("abc123", 42);
        assert_eq!(result, "abc123::42");
    }
}
