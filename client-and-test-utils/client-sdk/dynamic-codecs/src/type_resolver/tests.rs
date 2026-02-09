use super::{ResolvedTypeTree, TypeResolver};
use crate::{
    DynamicCodecError, config::DEFAULT_MAX_RECURSION_DEPTH, test_util::make_type_resolver_abi,
};
use gen_contract_metadata::abi::abi_v1::{
    AbiContract, AbiEncoding, AbiImportedDef, AbiMethod, AbiMethodValueType, AbiParam,
    AbiStructDef, AbiStructField, AbiTypeDefinition, AbiValueType, ComponentTypeIndex,
    PrimitiveType, SystemPath,
};
use gen_contract_metadata::access_modifiers::AccessModifier;

fn resolve_method_tree<'a>(
    resolver: &TypeResolver<'a>,
    ty: &'a AbiMethodValueType,
) -> ResolvedTypeTree {
    resolver
        .resolve_method_type_tree(ty, DEFAULT_MAX_RECURSION_DEPTH.get())
        .expect("should resolve")
}

#[test]
fn find_method_success() {
    let abi = make_type_resolver_abi();
    let resolver = TypeResolver::new(&abi);

    let method = resolver
        .find_method("set_value")
        .expect("method should exist");
    assert_eq!(method.name, "set_value");
}

#[test]
fn find_method_not_found() {
    let abi = make_type_resolver_abi();
    let resolver = TypeResolver::new(&abi);

    let err = resolver
        .find_method("nonexistent")
        .expect_err("should fail");
    assert!(matches!(err, DynamicCodecError::MethodNotFound(name) if name == "nonexistent"));
}

#[test]
fn find_type_success() {
    let abi = make_type_resolver_abi();
    let resolver = TypeResolver::new(&abi);

    let ty = resolver.find_type("Player").expect("type should exist");
    assert_eq!(ty.name, "Player");
}

#[test]
fn find_type_not_found() {
    let abi = make_type_resolver_abi();
    let resolver = TypeResolver::new(&abi);

    let err = resolver.find_type("Unknown").expect_err("should fail");
    assert!(matches!(err, DynamicCodecError::TypeNotFound(name) if name == "Unknown"));
}

#[test]
fn resolve_primitive_type() {
    let abi = make_type_resolver_abi();
    let resolver = TypeResolver::new(&abi);

    let method = resolver.find_method("set_value").expect("method exists");
    let resolved = resolve_method_tree(&resolver, &method.params[0].r#type);

    assert!(matches!(
        resolved,
        ResolvedTypeTree::Primitive(PrimitiveType::U64)
    ));
}

#[test]
fn resolve_named_type() {
    let abi = make_type_resolver_abi();
    let resolver = TypeResolver::new(&abi);

    let method = resolver.find_method("get_player").expect("method exists");
    let resolved = resolve_method_tree(&resolver, &method.returns[0].r#type);

    match resolved {
        ResolvedTypeTree::Struct { type_name, .. } => assert_eq!(type_name, "Player"),
        other => panic!("expected struct Player, got {other:?}"),
    }
}

#[test]
fn resolve_imported_system_type() {
    // AmountInSubunits is a known system type - newtype wrapping u128
    let abi = make_type_resolver_abi();
    let resolver = TypeResolver::new(&abi);

    let method = resolver.find_method("get_balance").expect("method exists");
    let resolved = resolve_method_tree(&resolver, &method.returns[0].r#type);

    // AmountInSubunits layout is a tuple containing u128
    match resolved {
        ResolvedTypeTree::Tuple(elements) => match elements.as_slice() {
            [ResolvedTypeTree::Primitive(PrimitiveType::U128)] => {}
            other => panic!("Expected single-element tuple with U128, got {other:?}"),
        },
        other => panic!("Expected Tuple, got {other:?}"),
    }
}

#[test]
fn resolve_imported_type_prefers_local_definition() {
    // When imported type IS in the types array, use local definition
    let abi = AbiContract::builder()
        .contract_name("test".into())
        .encoding(AbiEncoding::Borsh)
        .module_name("default".into())
        .component_type_index(ComponentTypeIndex::new(0))
        .contract_version("1.0.0".into())
        .methods(vec![
            AbiMethod::builder()
                .name("get_amount".into())
                .access_modifier(AccessModifier::View)
                .params(vec![])
                .returns(vec![AbiParam::new(
                    "amount",
                    AbiMethodValueType::Imported(AbiImportedDef {
                        path: SystemPath::from("genie::AmountInSubunits"),
                        layout: Box::new(AbiValueType::primitive(PrimitiveType::U128)),
                    }),
                )])
                .is_async(false)
                .build()
                .expect("valid method"),
        ])
        .types(vec![
            // Note: even if a local type has the same suffix name as a system type, `imported` types are
            // identified by their full path (e.g. "genie::AmountInSubunits") and should NOT resolve to
            // a local ABI type definition.
            AbiTypeDefinition::builder()
                .name("AmountInSubunits".into())
                .docs(vec![])
                .def(AbiValueType::Struct(AbiStructDef {
                    fields: vec![AbiStructField::new(
                        "value",
                        AbiValueType::primitive(PrimitiveType::U128),
                        vec![],
                    )],
                }))
                .build(),
        ])
        .build();

    let resolver = TypeResolver::new(&abi);
    let method = resolver.find_method("get_amount").expect("method exists");
    let resolved = resolve_method_tree(&resolver, &method.returns[0].r#type);

    // Should resolve to the system type layout (newtype tuple(u128)).
    match resolved {
        ResolvedTypeTree::Tuple(items) => match items.as_slice() {
            [ResolvedTypeTree::Primitive(PrimitiveType::U128)] => {}
            other => panic!("expected tuple(u128), got {other:?}"),
        },
        other => panic!("expected tuple(u128), got {other:?}"),
    }
}

#[test]
fn resolve_unknown_imported_type_fails() {
    let abi = AbiContract::builder()
        .contract_name("test".into())
        .encoding(AbiEncoding::Borsh)
        .module_name("default".into())
        .component_type_index(ComponentTypeIndex::new(0))
        .contract_version("1.0.0".into())
        .methods(vec![
            AbiMethod::builder()
                .name("test".into())
                .access_modifier(AccessModifier::Public)
                .params(vec![AbiParam::new(
                    "value",
                    AbiMethodValueType::Imported(AbiImportedDef {
                        path: SystemPath::from("unknown::UnknownType"),
                        layout: Box::new(AbiValueType::primitive(PrimitiveType::U64)),
                    }),
                )])
                .returns(vec![])
                .is_async(false)
                .build()
                .expect("valid method"),
        ])
        .types(vec![])
        .build();

    let resolver = TypeResolver::new(&abi);
    let method = resolver.find_method("test").expect("method exists");
    let err = resolver
        .resolve_method_type_tree(&method.params[0].r#type, DEFAULT_MAX_RECURSION_DEPTH.get())
        .expect_err("should fail for unknown imported type");

    assert!(matches!(err, DynamicCodecError::UnknownImportedType { .. }));
}

#[test]
fn resolve_nested_types() {
    let abi = AbiContract::builder()
        .contract_name("test".into())
        .encoding(AbiEncoding::Borsh)
        .module_name("default".into())
        .component_type_index(ComponentTypeIndex::new(0))
        .contract_version("1.0.0".into())
        .methods(vec![
            AbiMethod::builder()
                .name("complex".into())
                .access_modifier(AccessModifier::View)
                .params(vec![AbiParam::new(
                    "data",
                    AbiMethodValueType::vector(AbiMethodValueType::option(
                        AbiMethodValueType::named("MyStruct"),
                    )),
                )])
                .returns(vec![])
                .is_async(false)
                .build()
                .expect("valid method"),
        ])
        .types(vec![
            AbiTypeDefinition::builder()
                .name("MyStruct".into())
                .docs(vec![])
                .def(AbiValueType::Struct(AbiStructDef {
                    fields: vec![AbiStructField::new(
                        "value",
                        AbiValueType::primitive(PrimitiveType::U32),
                        vec![],
                    )],
                }))
                .build(),
        ])
        .build();

    let resolver = TypeResolver::new(&abi);
    let method = resolver.find_method("complex").expect("method exists");
    let resolved = resolve_method_tree(&resolver, &method.params[0].r#type);

    // Vec<Option<MyStruct>>
    match resolved {
        ResolvedTypeTree::Vector(inner) => match *inner {
            ResolvedTypeTree::Option(inner) => match *inner {
                ResolvedTypeTree::Struct { type_name, .. } => assert_eq!(type_name, "MyStruct"),
                other => panic!("expected MyStruct inside Option, got {other:?}"),
            },
            _ => panic!("expected Option inside Vector"),
        },
        _ => panic!("expected Vector"),
    }
}

#[test]
fn resolve_array_type() {
    let abi = AbiContract::builder()
        .contract_name("test".into())
        .encoding(AbiEncoding::Borsh)
        .module_name("default".into())
        .component_type_index(ComponentTypeIndex::new(0))
        .contract_version("1.0.0".into())
        .methods(vec![
            AbiMethod::builder()
                .name("with_array".into())
                .access_modifier(AccessModifier::Public)
                .params(vec![AbiParam::new(
                    "bytes",
                    AbiMethodValueType::array(AbiMethodValueType::primitive(PrimitiveType::U8), 32),
                )])
                .returns(vec![])
                .is_async(false)
                .build()
                .expect("valid method"),
        ])
        .types(vec![])
        .build();

    let resolver = TypeResolver::new(&abi);
    let method = resolver.find_method("with_array").expect("method exists");
    let resolved = resolve_method_tree(&resolver, &method.params[0].r#type);

    match resolved {
        ResolvedTypeTree::Array { inner, length } => {
            assert_eq!(length, 32);
            assert!(matches!(
                *inner,
                ResolvedTypeTree::Primitive(PrimitiveType::U8)
            ));
        }
        _ => panic!("expected Array"),
    }
}

#[test]
fn resolve_tuple_type() {
    let abi = AbiContract::builder()
        .contract_name("test".into())
        .encoding(AbiEncoding::Borsh)
        .module_name("default".into())
        .component_type_index(ComponentTypeIndex::new(0))
        .contract_version("1.0.0".into())
        .methods(vec![
            AbiMethod::builder()
                .name("with_tuple".into())
                .access_modifier(AccessModifier::Public)
                .params(vec![AbiParam::new(
                    "pair",
                    AbiMethodValueType::tuple(vec![
                        AbiMethodValueType::primitive(PrimitiveType::U64),
                        AbiMethodValueType::primitive(PrimitiveType::String),
                    ]),
                )])
                .returns(vec![])
                .is_async(false)
                .build()
                .expect("valid method"),
        ])
        .types(vec![])
        .build();

    let resolver = TypeResolver::new(&abi);
    let method = resolver.find_method("with_tuple").expect("method exists");
    let resolved = resolve_method_tree(&resolver, &method.params[0].r#type);

    match resolved {
        ResolvedTypeTree::Tuple(elements) => match elements.as_slice() {
            [
                ResolvedTypeTree::Primitive(PrimitiveType::U64),
                ResolvedTypeTree::Primitive(PrimitiveType::String),
            ] => {}
            other => panic!("Expected 2-element tuple (U64, String), got {other:?}"),
        },
        _ => panic!("expected Tuple"),
    }
}

#[test]
fn resolve_complex_system_type() {
    // CallerIdentity is a complex enum system type
    let abi = AbiContract::builder()
        .contract_name("test".into())
        .encoding(AbiEncoding::Borsh)
        .module_name("default".into())
        .component_type_index(ComponentTypeIndex::new(0))
        .contract_version("1.0.0".into())
        .methods(vec![
            AbiMethod::builder()
                .name("get_caller".into())
                .access_modifier(AccessModifier::View)
                .params(vec![])
                .returns(vec![AbiParam::new(
                    "caller",
                    AbiMethodValueType::Imported(AbiImportedDef {
                        path: SystemPath::from("genie::CallerIdentity"),
                        layout: Box::new(AbiValueType::primitive(PrimitiveType::U64)), // ignored
                    }),
                )])
                .is_async(false)
                .build()
                .expect("valid method"),
        ])
        .types(vec![])
        .build();

    let resolver = TypeResolver::new(&abi);
    let method = resolver.find_method("get_caller").expect("method exists");
    let resolved = resolve_method_tree(&resolver, &method.returns[0].r#type);

    // CallerIdentity resolves to an enum from system_types
    assert!(matches!(resolved, ResolvedTypeTree::Enum { .. }));
}

#[test]
fn resolve_method_type_tree_expands_named() {
    let abi = AbiContract::builder()
        .contract_name("test".into())
        .encoding(AbiEncoding::Borsh)
        .module_name("default".into())
        .component_type_index(ComponentTypeIndex::new(0))
        .contract_version("1.0.0".into())
        .methods(vec![
            AbiMethod::builder()
                .name("get_player".into())
                .access_modifier(AccessModifier::View)
                .params(vec![])
                .returns(vec![AbiParam::new(
                    "player",
                    AbiMethodValueType::Named("Player".into()),
                )])
                .is_async(false)
                .build()
                .expect("valid method"),
        ])
        .types(vec![
            AbiTypeDefinition::builder()
                .name("Stats".into())
                .docs(vec![])
                .def(AbiValueType::Struct(AbiStructDef {
                    fields: vec![AbiStructField::new(
                        "level",
                        AbiValueType::primitive(PrimitiveType::U32),
                        vec![],
                    )],
                }))
                .build(),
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
                        AbiStructField::new("stats", AbiValueType::Named("Stats".into()), vec![]),
                    ],
                }))
                .build(),
        ])
        .build();

    let resolver = TypeResolver::new(&abi);
    let method = resolver.find_method("get_player").expect("method exists");

    let resolved = resolver
        .resolve_method_type_tree(&method.returns[0].r#type, DEFAULT_MAX_RECURSION_DEPTH.get())
        .expect("tree resolves");

    match resolved {
        ResolvedTypeTree::Struct { type_name, fields } => {
            assert_eq!(type_name, "Player");
            let mut found_stats = false;
            for field in &fields {
                if field.name == "stats" {
                    found_stats = true;
                    match &field.r#type {
                        ResolvedTypeTree::Struct {
                            type_name: stats_name,
                            fields: stats_fields,
                        } => {
                            assert_eq!(stats_name, "Stats");
                            assert_eq!(stats_fields.len(), 1);
                        }
                        other => panic!("expected nested struct, got {other:?}"),
                    }
                }
            }
            assert!(found_stats, "expected stats field");
        }
        other => panic!("expected struct root, got {other:?}"),
    }
}

#[test]
fn resolve_imported_named_type_prevents_recursive_resolution() {
    // Regression test:
    // Some ABIs define a named type in `abi.types[]` whose definition is `imported { path, layout }`.
    // When that type is referenced via `named`, the resolver must not loop by re-looking up the
    // same name during imported resolution.
    //
    // Note: `genie::AmountInSubunits` is a system path, so we should use its canonical layout
    // (tuple(u128)) and ignore any embedded layout in the ABI type definition.
    let abi = AbiContract::builder()
        .contract_name("test".into())
        .encoding(AbiEncoding::Borsh)
        .module_name("default".into())
        .component_type_index(ComponentTypeIndex::new(0))
        .contract_version("1.0.0".into())
        .methods(vec![
            AbiMethod::builder()
                .name("get_amount".into())
                .access_modifier(AccessModifier::View)
                .params(vec![])
                .returns(vec![AbiParam::new(
                    "amount",
                    AbiMethodValueType::named("AmountInSubunits"),
                )])
                .is_async(false)
                .build()
                .expect("valid method"),
        ])
        .types(vec![
            AbiTypeDefinition::builder()
                .name("AmountInSubunits".into())
                .docs(vec![])
                .def(AbiValueType::Imported(AbiImportedDef {
                    path: SystemPath::from("genie::AmountInSubunits"),
                    // Intentionally wrong: should be ignored for known system types.
                    layout: Box::new(AbiValueType::primitive(PrimitiveType::U64)),
                }))
                .build(),
        ])
        .build();

    let resolver = TypeResolver::new(&abi);
    let method = resolver.find_method("get_amount").expect("method exists");

    let resolved = resolver
        .resolve_method_type_tree(&method.returns[0].r#type, DEFAULT_MAX_RECURSION_DEPTH.get())
        .expect("tree resolves");

    match resolved {
        ResolvedTypeTree::Tuple(items) => match items.as_slice() {
            [ResolvedTypeTree::Primitive(PrimitiveType::U128)] => {}
            other => panic!("expected tuple(u128), got {other:?}"),
        },
        other => panic!("expected Tuple root, got {other:?}"),
    }
}
