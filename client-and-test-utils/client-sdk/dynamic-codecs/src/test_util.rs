//! Shared test utilities for dynamic-codecs tests (Borsh codec).
//!
//! This module provides common ABI builders and test types used across
//! multiple test modules.

use borsh::{BorshDeserialize, BorshSerialize};
use gen_contract_metadata::abi::abi_v1::{
    AbiContract, AbiEncoding, AbiEnumDef, AbiImportedDef, AbiMethod, AbiMethodValueType, AbiParam,
    AbiStructDef, AbiStructField, AbiTypeDefinition, AbiValueType, AbiVariant, AbiVariantFields,
    ComponentTypeIndex, PrimitiveType, SystemPath, VariantName,
};
use gen_contract_metadata::access_modifiers::AccessModifier;

// =============================================================================
// Shared contract builders
// =============================================================================

/// Creates a test ABI contract with common defaults.
pub(crate) fn make_test_contract(
    methods: Vec<AbiMethod>,
    types: Vec<AbiTypeDefinition>,
) -> AbiContract {
    AbiContract::builder()
        .contract_name("test".into())
        .encoding(AbiEncoding::Borsh)
        .module_name("default".into())
        .component_type_index(ComponentTypeIndex::new(0))
        .contract_version("1.0.0".into())
        .methods(methods)
        .types(types)
        .build()
}

/// Defines the shared Player struct used in multiple ABI fixtures.
pub(crate) fn make_player_type_def() -> AbiTypeDefinition {
    AbiTypeDefinition::builder()
        .name("Player".into())
        .docs(vec![])
        .def(AbiValueType::Struct(AbiStructDef {
            fields: vec![
                AbiStructField::new(
                    "name",
                    AbiValueType::primitive(PrimitiveType::String),
                    vec![],
                ),
                AbiStructField::new("score", AbiValueType::primitive(PrimitiveType::U64), vec![]),
            ],
        }))
        .build()
}

/// Defines a tuple Item type used in type resolver tests.
pub(crate) fn make_item_type_def() -> AbiTypeDefinition {
    AbiTypeDefinition::builder()
        .name("Item".into())
        .docs(vec![])
        .def(AbiValueType::tuple(vec![
            AbiValueType::primitive(PrimitiveType::U64),
            AbiValueType::primitive(PrimitiveType::String),
        ]))
        .build()
}

/// Creates a getter for the Player struct.
pub(crate) fn make_get_player_method() -> AbiMethod {
    AbiMethod::builder()
        .name("get_player".into())
        .access_modifier(AccessModifier::View)
        .params(vec![])
        .returns(vec![AbiParam::new(
            "player",
            AbiMethodValueType::named("Player"),
        )])
        .is_async(false)
        .build()
        .expect("valid method")
}

/// Creates a getter for an imported AmountInSubunits system type.
pub(crate) fn make_get_balance_method() -> AbiMethod {
    AbiMethod::builder()
        .name("get_balance".into())
        .access_modifier(AccessModifier::View)
        .params(vec![])
        .returns(vec![AbiParam::new(
            "balance",
            AbiMethodValueType::Imported(AbiImportedDef {
                path: SystemPath::from("genie::AmountInSubunits"),
                layout: Box::new(AbiValueType::primitive(PrimitiveType::U128)),
            }),
        )])
        .is_async(false)
        .build()
        .expect("valid method")
}

/// ABI used in the type resolver tests: set_value, get_player, get_balance.
pub(crate) fn make_type_resolver_abi() -> AbiContract {
    make_test_contract(
        vec![
            make_param_method("set_value", PrimitiveType::U64),
            make_get_player_method(),
            make_get_balance_method(),
        ],
        vec![make_player_type_def(), make_item_type_def()],
    )
}

// =============================================================================
// Test Types - Rust types matching ABI definitions
// =============================================================================

/// Player struct matching the ABI definition from `make_player_abi()`.
#[derive(Debug, Clone, PartialEq, BorshSerialize, BorshDeserialize)]
pub(crate) struct Player {
    pub name: String,
    pub score: u64,
}

/// Status enum matching the ABI definition from `make_status_abi()`.
#[derive(Debug, Clone, PartialEq, BorshSerialize, BorshDeserialize)]
pub(crate) enum Status {
    Active,
    Inactive,
    WithData(u64),
}

// =============================================================================
// Primitive ABI - Methods for each primitive type
// =============================================================================

/// Creates an ABI with methods for testing all primitive types.
///
/// Methods:
/// - `set_bool`, `set_u8`, ..., `set_string` - take a primitive parameter
/// - `get_bool`, `get_u8`, ..., `get_string` - return a primitive value
pub(crate) fn make_primitives_abi() -> AbiContract {
    AbiContract::builder()
        .contract_name("test".into())
        .encoding(AbiEncoding::Borsh)
        .module_name("default".into())
        .component_type_index(ComponentTypeIndex::new(0))
        .contract_version("1.0.0".into())
        .methods(vec![
            // Setter methods (for encode tests)
            make_param_method("set_bool", PrimitiveType::Bool),
            make_param_method("set_u8", PrimitiveType::U8),
            make_param_method("set_u16", PrimitiveType::U16),
            make_param_method("set_u32", PrimitiveType::U32),
            make_param_method("set_u64", PrimitiveType::U64),
            make_param_method("set_u128", PrimitiveType::U128),
            make_param_method("set_i8", PrimitiveType::I8),
            make_param_method("set_i16", PrimitiveType::I16),
            make_param_method("set_i32", PrimitiveType::I32),
            make_param_method("set_i64", PrimitiveType::I64),
            make_param_method("set_i128", PrimitiveType::I128),
            make_param_method("set_string", PrimitiveType::String),
            // Getter methods (for decode tests)
            make_return_method("get_bool", PrimitiveType::Bool),
            make_return_method("get_u8", PrimitiveType::U8),
            make_return_method("get_u16", PrimitiveType::U16),
            make_return_method("get_u32", PrimitiveType::U32),
            make_return_method("get_u64", PrimitiveType::U64),
            make_return_method("get_u128", PrimitiveType::U128),
            make_return_method("get_i8", PrimitiveType::I8),
            make_return_method("get_i16", PrimitiveType::I16),
            make_return_method("get_i32", PrimitiveType::I32),
            make_return_method("get_i64", PrimitiveType::I64),
            make_return_method("get_i128", PrimitiveType::I128),
            make_return_method("get_string", PrimitiveType::String),
            // Void method
            AbiMethod::builder()
                .name("void_method".into())
                .access_modifier(AccessModifier::View)
                .params(vec![])
                .returns(vec![])
                .is_async(false)
                .build()
                .expect("valid method"),
        ])
        .types(vec![])
        .build()
}

/// Creates a method that takes a primitive parameter.
pub(crate) fn make_param_method(name: &str, prim: PrimitiveType) -> AbiMethod {
    AbiMethod::builder()
        .name(name.into())
        .access_modifier(AccessModifier::Public)
        .params(vec![AbiParam::new(
            "value",
            AbiMethodValueType::primitive(prim),
        )])
        .returns(vec![])
        .is_async(false)
        .build()
        .expect("valid method")
}

/// Creates a method that returns a primitive value.
pub(crate) fn make_return_method(name: &str, prim: PrimitiveType) -> AbiMethod {
    AbiMethod::builder()
        .name(name.into())
        .access_modifier(AccessModifier::View)
        .params(vec![])
        .returns(vec![AbiParam::new(
            "value",
            AbiMethodValueType::primitive(prim),
        )])
        .is_async(false)
        .build()
        .expect("valid method")
}

// =============================================================================
// Player Struct ABI
// =============================================================================

/// Creates an ABI with a Player struct type.
///
/// Player struct has fields: `name: String`, `score: u64`
///
/// Methods:
/// - `set_player` - takes a Player parameter
/// - `get_player` - returns a Player
pub(crate) fn make_player_abi() -> AbiContract {
    make_test_contract(
        vec![
            AbiMethod::builder()
                .name("set_player".into())
                .access_modifier(AccessModifier::Public)
                .params(vec![AbiParam::new(
                    "player",
                    AbiMethodValueType::named("Player"),
                )])
                .returns(vec![])
                .is_async(false)
                .build()
                .expect("valid method"),
            make_get_player_method(),
        ],
        vec![make_player_type_def()],
    )
}

// =============================================================================
// Status Enum ABI
// =============================================================================

/// Creates an ABI with a Status enum type.
///
/// Status enum has variants: `Active`, `Inactive`, `WithData(u64)`
///
/// Methods:
/// - `set_status` - takes a Status parameter
/// - `get_status` - returns a Status
pub(crate) fn make_status_abi() -> AbiContract {
    AbiContract::builder()
        .contract_name("test".into())
        .encoding(AbiEncoding::Borsh)
        .module_name("default".into())
        .component_type_index(ComponentTypeIndex::new(0))
        .contract_version("1.0.0".into())
        .methods(vec![
            AbiMethod::builder()
                .name("set_status".into())
                .access_modifier(AccessModifier::Public)
                .params(vec![AbiParam::new(
                    "status",
                    AbiMethodValueType::named("Status"),
                )])
                .returns(vec![])
                .is_async(false)
                .build()
                .expect("valid method"),
            AbiMethod::builder()
                .name("get_status".into())
                .access_modifier(AccessModifier::View)
                .params(vec![])
                .returns(vec![AbiParam::new(
                    "status",
                    AbiMethodValueType::named("Status"),
                )])
                .is_async(false)
                .build()
                .expect("valid method"),
        ])
        .types(vec![
            AbiTypeDefinition::builder()
                .name("Status".into())
                .docs(vec![])
                .def(AbiValueType::Enum(
                    AbiEnumDef::new(vec![
                        AbiVariant {
                            name: VariantName::from("Active"),
                            fields: None,
                            docs: vec![],
                        },
                        AbiVariant {
                            name: VariantName::from("Inactive"),
                            fields: None,
                            docs: vec![],
                        },
                        AbiVariant {
                            name: VariantName::from("WithData"),
                            fields: Some(AbiVariantFields::Tuple(vec![AbiValueType::primitive(
                                PrimitiveType::U64,
                            )])),
                            docs: vec![],
                        },
                    ])
                    .expect("valid enum"),
                ))
                .build(),
        ])
        .build()
}

// =============================================================================
// Containers ABI - Vector, Array, Option, Tuple
// =============================================================================

/// Creates an ABI with container type methods.
///
/// Methods:
/// - `set_vector` / `get_vector` - `Vec<u32>`
/// - `set_array` / `get_array` - `[u8; 4]`
/// - `set_option` / `get_option` - `Option<u64>`
/// - `set_tuple` / `get_tuple` - `(u32, String)`
pub(crate) fn make_containers_abi() -> AbiContract {
    AbiContract::builder()
        .contract_name("test".into())
        .encoding(AbiEncoding::Borsh)
        .module_name("default".into())
        .component_type_index(ComponentTypeIndex::new(0))
        .contract_version("1.0.0".into())
        .methods(vec![
            // Vector
            AbiMethod::builder()
                .name("set_vector".into())
                .access_modifier(AccessModifier::Public)
                .params(vec![AbiParam::new(
                    "values",
                    AbiMethodValueType::vector(AbiMethodValueType::primitive(PrimitiveType::U32)),
                )])
                .returns(vec![])
                .is_async(false)
                .build()
                .expect("valid method"),
            AbiMethod::builder()
                .name("get_vector".into())
                .access_modifier(AccessModifier::View)
                .params(vec![])
                .returns(vec![AbiParam::new(
                    "values",
                    AbiMethodValueType::vector(AbiMethodValueType::primitive(PrimitiveType::U32)),
                )])
                .is_async(false)
                .build()
                .expect("valid method"),
            // Array
            AbiMethod::builder()
                .name("set_array".into())
                .access_modifier(AccessModifier::Public)
                .params(vec![AbiParam::new(
                    "bytes",
                    AbiMethodValueType::array(AbiMethodValueType::primitive(PrimitiveType::U8), 4),
                )])
                .returns(vec![])
                .is_async(false)
                .build()
                .expect("valid method"),
            AbiMethod::builder()
                .name("get_array".into())
                .access_modifier(AccessModifier::View)
                .params(vec![])
                .returns(vec![AbiParam::new(
                    "bytes",
                    AbiMethodValueType::array(AbiMethodValueType::primitive(PrimitiveType::U8), 4),
                )])
                .is_async(false)
                .build()
                .expect("valid method"),
            // Option
            AbiMethod::builder()
                .name("set_option".into())
                .access_modifier(AccessModifier::Public)
                .params(vec![AbiParam::new(
                    "maybe",
                    AbiMethodValueType::option(AbiMethodValueType::primitive(PrimitiveType::U64)),
                )])
                .returns(vec![])
                .is_async(false)
                .build()
                .expect("valid method"),
            AbiMethod::builder()
                .name("get_option".into())
                .access_modifier(AccessModifier::View)
                .params(vec![])
                .returns(vec![AbiParam::new(
                    "maybe",
                    AbiMethodValueType::option(AbiMethodValueType::primitive(PrimitiveType::U64)),
                )])
                .is_async(false)
                .build()
                .expect("valid method"),
            // Tuple
            AbiMethod::builder()
                .name("set_tuple".into())
                .access_modifier(AccessModifier::Public)
                .params(vec![AbiParam::new(
                    "pair",
                    AbiMethodValueType::tuple(vec![
                        AbiMethodValueType::primitive(PrimitiveType::U32),
                        AbiMethodValueType::primitive(PrimitiveType::String),
                    ]),
                )])
                .returns(vec![])
                .is_async(false)
                .build()
                .expect("valid method"),
            AbiMethod::builder()
                .name("get_tuple".into())
                .access_modifier(AccessModifier::View)
                .params(vec![])
                .returns(vec![AbiParam::new(
                    "pair",
                    AbiMethodValueType::tuple(vec![
                        AbiMethodValueType::primitive(PrimitiveType::U32),
                        AbiMethodValueType::primitive(PrimitiveType::String),
                    ]),
                )])
                .is_async(false)
                .build()
                .expect("valid method"),
        ])
        .types(vec![])
        .build()
}
