#[cfg(test)]
pub(crate) mod tests {
    use crate::abi_generation::{
        AbiGenerationOutput, ComponentsEnumMetadata, ComponentsEnumVariant, FunctionLists,
        InstallationContext, TypeCollector, TypeMetadata, generate_module_abi,
    };
    use crate::contract_macro::parsing::extract_component_info;
    use crate::contract_macro::types::{ComponentInfo, StructField};
    use crate::tests::contract_macro_tests::{create_root_test_module, create_user_test_module};
    use gen_contract_metadata::abi::abi_v1::{AbiMethodValueType, AbiValueType, PrimitiveType};
    use gen_contract_metadata::access_modifiers::AccessModifier;
    use proc_macro2::Span;
    use quote::quote;
    use rand::Rng;
    use std::collections::{HashMap, HashSet};
    use syn::{Item, ItemMod, Type, parse_quote, parse2};

    const RANDOM_TEST_MIN_METHODS: usize = 1;
    const RANDOM_TEST_MAX_METHODS: usize = 50;
    const RANDOM_TEST_MIN_DEPLOY_PARAMS: usize = 0;
    const RANDOM_TEST_MAX_DEPLOY_PARAMS: usize = 5;
    const RANDOM_TEST_MIN_METHOD_PARAMS: usize = 1;
    const RANDOM_TEST_MAX_METHOD_PARAMS: usize = 10;
    const RANDOM_TEST_MIN_RETURN_COUNT: usize = 0;
    const RANDOM_TEST_MAX_RETURN_COUNT: usize = 5;
    const RANDOM_TEST_METHOD_NAME_RANGE: usize = 1000000;
    const RANDOM_TEST_STRUCT_NAME_RANGE: usize = 1000;
    const RANDOM_TEST_MIN_WRAPPER_DEPTH: usize = 0;
    const RANDOM_TEST_MAX_WRAPPER_DEPTH: usize = 2;
    const RANDOM_TEST_WRAPPER_TYPE_COUNT: usize = 3;
    const RANDOM_TEST_ASYNC_PROBABILITY: f64 = 0.5;
    const RANDOM_TEST_PRIMITIVE_TYPE_PROBABILITY: f64 = 0.7;
    const RANDOM_TEST_TUPLE_PRIMITIVE_PROBABILITY: f64 = 0.5;

    fn abi_value_type_to_string(value: &AbiValueType) -> String {
        match value {
            AbiValueType::Primitive(primitive) => primitive.as_str().to_string(),
            AbiValueType::Named(name) => name.to_string(),
            AbiValueType::Vector(inner) => {
                format!("Vec<{}>", abi_value_type_to_string(inner))
            }
            AbiValueType::Option(inner) => {
                format!("Option<{}>", abi_value_type_to_string(inner))
            }
            AbiValueType::Array { inner, length } => {
                format!("[{}; {}]", abi_value_type_to_string(inner), length)
            }
            AbiValueType::Tuple(elements) => {
                if elements.is_empty() {
                    "()".to_string()
                } else {
                    let parts: Vec<String> =
                        elements.iter().map(abi_value_type_to_string).collect();
                    format!("({})", parts.join(", "))
                }
            }
            AbiValueType::Map {
                key,
                value: map_val,
            } => {
                format!(
                    "Map<{}, {}>",
                    abi_value_type_to_string(key),
                    abi_value_type_to_string(map_val)
                )
            }
            AbiValueType::Set(inner) => {
                format!("Set<{}>", abi_value_type_to_string(inner))
            }
            AbiValueType::Struct(_) => "struct".to_string(),
            AbiValueType::Enum(_) => "enum".to_string(),
            AbiValueType::Imported(imported) => imported.path.to_string(),
            AbiValueType::ContractRef(contract_ref) => {
                if contract_ref.is_self_ref() {
                    format!(
                        "SelfRef<{}>",
                        contract_ref.contract_instance_name_or_default()
                    )
                } else {
                    format!(
                        "ContractRef<{}::{}>",
                        contract_ref.component_code_name(),
                        contract_ref.contract_instance_name_or_default()
                    )
                }
            }
        }
    }

    fn abi_method_type_to_string(value: &AbiMethodValueType) -> String {
        match value {
            AbiMethodValueType::Primitive(primitive) => primitive.as_str().to_string(),
            AbiMethodValueType::Named(name) => name.to_string(),
            AbiMethodValueType::Vector(inner) => {
                format!("Vec<{}>", abi_method_type_to_string(inner))
            }
            AbiMethodValueType::Option(inner) => {
                format!("Option<{}>", abi_method_type_to_string(inner))
            }
            AbiMethodValueType::Array { inner, length } => {
                format!("[{}; {}]", abi_method_type_to_string(inner), length)
            }
            AbiMethodValueType::Tuple(elements) => {
                if elements.is_empty() {
                    "()".to_string()
                } else {
                    let parts: Vec<String> =
                        elements.iter().map(abi_method_type_to_string).collect();
                    format!("({})", parts.join(", "))
                }
            }
            AbiMethodValueType::Map {
                key,
                value: map_val,
            } => {
                format!(
                    "Map<{}, {}>",
                    abi_method_type_to_string(key),
                    abi_method_type_to_string(map_val)
                )
            }
            AbiMethodValueType::Set(inner) => {
                format!("Set<{}>", abi_method_type_to_string(inner))
            }
            AbiMethodValueType::Imported(imported) => {
                if imported.type_args.is_empty() {
                    imported.path.to_string()
                } else {
                    let args: Vec<String> = imported
                        .type_args
                        .iter()
                        .map(abi_method_type_to_string)
                        .collect();
                    format!("{}<{}>", imported.path, args.join(", "))
                }
            }
            AbiMethodValueType::ContractRef(contract_ref) => {
                if contract_ref.is_self_ref() {
                    format!(
                        "SelfRef<{}>",
                        contract_ref.contract_instance_name_or_default()
                    )
                } else {
                    format!(
                        "ContractRef<{}::{}>",
                        contract_ref.component_code_name(),
                        contract_ref.contract_instance_name_or_default()
                    )
                }
            }
        }
    }

    fn return_type_strings(
        returns: &[gen_contract_metadata::abi::abi_v1::AbiParam],
    ) -> Vec<String> {
        returns
            .iter()
            .map(|param| abi_method_type_to_string(&param.r#type))
            .collect()
    }

    /// Assert helper for method parameters/returns (`AbiMethodValueType`).
    fn assert_method_type_string(value: &AbiMethodValueType, expected: &str) {
        assert_eq!(abi_method_type_to_string(value), expected);
    }

    /// Assert helper for type definitions (`AbiValueType`), including inline struct/enum layouts.
    fn assert_type_definition_string(value: &AbiValueType, expected: &str) {
        assert_eq!(abi_value_type_to_string(value), expected);
    }

    /// Builder for generating ABI from `ComponentInfo` with customizable options.
    ///
    /// Reduces boilerplate in tests by providing sensible defaults for most parameters.
    struct AbiGenerator<'a> {
        info: &'a ComponentInfo,
        installation_context: InstallationContext<'a>,
        struct_fields: &'a [StructField],
        component_type_names: HashSet<String>,
        contract_components_enum: Option<ComponentsEnumMetadata>,
        error_type_names: &'a [syn::Ident],
        event_type_names: &'a [syn::Ident],
        self_ref_types: HashMap<String, u32>,
    }

    impl<'a> AbiGenerator<'a> {
        fn new(info: &'a ComponentInfo) -> Self {
            Self {
                info,
                installation_context: InstallationContext::default(),
                struct_fields: &[],
                component_type_names: HashSet::new(),
                contract_components_enum: None,
                error_type_names: &[],
                event_type_names: &[],
                self_ref_types: HashMap::new(),
            }
        }

        fn with_installation_context(mut self, ctx: InstallationContext<'a>) -> Self {
            self.installation_context = ctx;
            self
        }

        fn with_contract_components_enum(mut self, enum_meta: ComponentsEnumMetadata) -> Self {
            self.contract_components_enum = Some(enum_meta);
            self
        }

        fn generate(self) -> Result<AbiGenerationOutput, syn::Error> {
            generate_module_abi(
                FunctionLists {
                    entry_functions: &self.info.entry_functions,
                    private_functions: &self.info.private_functions,
                    install_functions: &self.info.install_functions,
                    deploy_functions: &self.info.deploy_functions,
                },
                self.installation_context,
                TypeMetadata {
                    struct_definitions: &self.info.struct_definitions,
                    enum_definitions: &self.info.enum_definitions,
                    type_alias_definitions: &self.info.type_alias_definitions,
                    imports: &self.info.imports,
                    component_type_names: &self.component_type_names,
                    contract_components_enum: self.contract_components_enum,
                    error_type_names: self.error_type_names,
                    event_type_names: self.event_type_names,
                    self_ref_types: &self.self_ref_types,
                    struct_name: &self.info.struct_name,
                    struct_fields: self.struct_fields,
                },
            )
        }
    }

    mod type_collector_unit_tests {
        use super::{AbiValueType, HashMap, HashSet, PrimitiveType, TypeCollector};
        use gen_contract_metadata::abi::abi_v1::{AbiVariant, AbiVariantFields};
        use proc_macro2::Span;
        use syn::{ItemStruct, parse_quote};

        fn assert_is_primitive_u64(value: &AbiValueType) {
            assert!(
                matches!(value, AbiValueType::Primitive(PrimitiveType::U64)),
                "expected primitive u64, got {value:?}",
            );
        }

        fn assert_variant_has_named_u64_fields(variant: &AbiVariant, expected_names: &[&str]) {
            let variant_fields = variant
                .fields
                .as_ref()
                .expect("variant should have a payload");

            match variant_fields {
                AbiVariantFields::Named(named_fields) => {
                    assert_eq!(named_fields.len(), expected_names.len());
                    for (field, expected_name) in named_fields.iter().zip(expected_names) {
                        assert_eq!(field.name, *expected_name);
                        assert_is_primitive_u64(&field.r#type);
                    }
                }
                other => panic!("expected named fields payload, got {other:?}"),
            }
        }

        fn assert_variant_has_single_u64_tuple_payload(variant: &AbiVariant) {
            let variant_fields = variant
                .fields
                .as_ref()
                .expect("variant should have a payload");

            match variant_fields {
                AbiVariantFields::Tuple(tuple_fields) => match tuple_fields.as_slice() {
                    [value] => assert_is_primitive_u64(value),
                    other => panic!("expected a single tuple payload, got len={}", other.len()),
                },
                other => panic!("expected tuple payload, got {other:?}"),
            }
        }

        fn map_with_structs(items: Vec<ItemStruct>) -> HashMap<String, ItemStruct> {
            items
                .into_iter()
                .map(|item| (item.ident.to_string(), item))
                .collect()
        }

        #[test]
        fn collects_named_and_tuple_structs() {
            let structs = map_with_structs(vec![
                parse_quote! {
                    /// Player struct
                    pub struct Player {
                        /// Player name
                        name: String,
                        score: u64,
                        inventory: Vec<Item>,
                    }
                },
                parse_quote! {
                    pub struct Item(u64, u8);
                },
            ]);

            let enums: HashMap<String, syn::ItemEnum> = HashMap::new();
            let component_types = HashSet::new();
            let mut collector = TypeCollector::new(&structs, &enums, &[], &component_types, None)
                .expect("empty imports");
            collector
                .resolve_value_type(&parse_quote!(Player))
                .expect("player should be collected");

            let defs = collector.into_definitions_and_unresolved().0;
            assert_eq!(defs.len(), 2);

            let player_def = defs
                .iter()
                .find(|def| def.name == "Player")
                .expect("Player definition missing");
            assert_eq!(player_def.docs, vec!["Player struct".to_string()]);
            match &player_def.def {
                AbiValueType::Struct(def) => {
                    assert_eq!(def.fields.len(), 3);
                    assert_eq!(def.fields[0].docs, vec!["Player name".to_string()]);
                    match &def.fields[2].r#type {
                        AbiValueType::Vector(inner) => match inner.as_ref() {
                            AbiValueType::Named(name) => assert_eq!(name, "Item"),
                            other => panic!("expected named Item inner type, got {other:?}"),
                        },
                        other => panic!("expected vector type, got {other:?}"),
                    }
                }
                other => panic!("expected struct def, got {other:?}"),
            }

            let item_def = defs
                .iter()
                .find(|def| def.name == "Item")
                .expect("Item definition missing");
            match &item_def.def {
                AbiValueType::Tuple(fields) => {
                    assert_eq!(
                        fields,
                        &vec![
                            AbiValueType::primitive(PrimitiveType::U64),
                            AbiValueType::primitive(PrimitiveType::U8)
                        ]
                    );
                }
                other => panic!("expected tuple def, got {other:?}"),
            }
        }

        #[test]
        fn rejects_structs_with_generics_when_exposed() {
            let structs = map_with_structs(vec![parse_quote! {
                pub struct Wrapper<T> {
                    inner: T,
                }
            }]);

            let enums: HashMap<String, syn::ItemEnum> = HashMap::new();
            let component_types = HashSet::new();
            let mut collector = TypeCollector::new(&structs, &enums, &[], &component_types, None)
                .expect("empty imports");
            let err = collector
                .resolve_value_type(&parse_quote!(Wrapper))
                .expect_err("Generic struct used in ABI should error");
            assert!(err.to_string().contains("generics"));
        }

        #[test]
        fn rejects_result_types_in_abi_definitions() {
            let structs = HashMap::new();
            let enums: HashMap<String, syn::ItemEnum> = HashMap::new();
            let component_types = HashSet::new();
            let mut collector = TypeCollector::new(&structs, &enums, &[], &component_types, None)
                .expect("empty imports");

            let genie_result_err = collector
                .resolve_value_type(&parse_quote!(genie::Result<String>))
                .expect_err("Result types should be rejected in ABI definitions");
            assert!(
                genie_result_err.to_string().contains("Result"),
                "Unexpected error message: {genie_result_err}"
            );

            let std_result_err = collector
                .resolve_value_type(&parse_quote!(Result<String, GenieError>))
                .expect_err("Result types with explicit errors should be rejected");
            assert!(
                std_result_err.to_string().contains("Result"),
                "Unexpected error message: {std_result_err}"
            );
        }

        #[test]
        fn collects_imported_system_types() {
            let structs = HashMap::new();
            let enums: HashMap<String, syn::ItemEnum> = HashMap::new();
            let component_types = HashSet::new();
            let mut collector = TypeCollector::new(&structs, &enums, &[], &component_types, None)
                .expect("empty imports");
            collector
                .resolve_value_type(&parse_quote!(AmountInSubunits))
                .expect("system imports should be collected");

            let defs = collector.into_definitions_and_unresolved().0;
            match defs.as_slice() {
                [definition] => match &definition.def {
                    AbiValueType::Imported(imported) => {
                        assert_eq!(imported.path, "genie::AmountInSubunits");
                    }
                    other => panic!("expected imported def, got {other:?}"),
                },
                other => panic!("Expected exactly one definition, got {other:?}"),
            }
        }

        #[test]
        fn unlisted_genie_types_produce_named_placeholder() {
            let structs = HashMap::new();
            let enums: HashMap<String, syn::ItemEnum> = HashMap::new();
            let component_types = HashSet::new();
            let mut collector = TypeCollector::new(&structs, &enums, &[], &component_types, None)
                .expect("empty imports");

            // Types without a local definition or import path are tolerated as Named
            // placeholders. This covers cases like types propagated across modules
            // (e.g., installation_request return types) or qualified path references.
            let result = collector
                .resolve_value_type(&parse_quote!(genie::MysteryType))
                .expect("unlisted genie types should produce Named placeholder");
            assert!(
                matches!(&result, AbiValueType::Named(n) if n.as_ref() == "MysteryType"),
                "expected Named(MysteryType), got: {result:?}"
            );

            // Since there is no import entry for this type, unresolved_types should be empty.
            let (_, unresolved) = collector.into_definitions_and_unresolved();
            assert!(
                unresolved.is_empty(),
                "types without import paths should not appear in unresolved list"
            );
        }

        #[test]
        fn wildcard_imports_produce_compile_error() {
            let structs = HashMap::new();
            let enums: HashMap<String, syn::ItemEnum> = HashMap::new();
            let component_types = HashSet::new();
            let imports: Vec<syn::ItemUse> = vec![parse_quote! {
                use some_crate::module::*;
            }];

            let err = TypeCollector::new(&structs, &enums, &imports, &component_types, None)
                .err()
                .expect("wildcard imports should produce an error");
            assert!(
                err.to_string().contains("Wildcard imports"),
                "expected wildcard error, got: {err}"
            );
        }

        #[test]
        fn qualified_path_records_expanded_unresolved_type() {
            let structs = HashMap::new();
            let enums: HashMap<String, syn::ItemEnum> = HashMap::new();
            let component_types = HashSet::new();
            // Import the `alpha` module — this makes `alpha` a known key in the import_map
            let imports: Vec<syn::ItemUse> = vec![parse_quote! {
                use token_mock::component_refs::alpha;
            }];
            let mut collector =
                TypeCollector::new(&structs, &enums, &imports, &component_types, None)
                    .expect("explicit imports");

            let result = collector
                .resolve_value_type(&parse_quote!(alpha::Root))
                .expect("qualified path should produce Named placeholder");

            // ABI name preserves the source-level qualified path
            assert!(
                matches!(&result, AbiValueType::Named(n) if n.as_ref() == "alpha::Root"),
                "expected Named(alpha::Root), got: {result:?}"
            );

            let (_, unresolved) = collector.into_definitions_and_unresolved();
            assert_eq!(
                unresolved.len(),
                1,
                "should record exactly one unresolved type"
            );
            assert_eq!(unresolved[0].abi_name(), "alpha::Root");
            assert_eq!(
                unresolved[0].rust_path(),
                &["token_mock", "component_refs", "alpha", "Root"]
            );
        }

        #[test]
        fn collects_nested_struct_dependencies() {
            let structs = map_with_structs(vec![
                parse_quote! {
                    pub struct Inventory {
                        slots: Vec<Item>,
                    }
                },
                parse_quote! {
                    pub struct Item {
                        quantity: u64,
                    }
                },
            ]);

            let enums: HashMap<String, syn::ItemEnum> = HashMap::new();
            let component_types = HashSet::new();
            let mut collector = TypeCollector::new(&structs, &enums, &[], &component_types, None)
                .expect("empty imports");
            collector
                .resolve_value_type(&parse_quote!(Inventory))
                .expect("inventory should be collected");

            let defs = collector.into_definitions_and_unresolved().0;
            assert_eq!(defs.len(), 2);
            let inventory_def = defs
                .iter()
                .find(|def| def.name == "Inventory")
                .expect("Inventory definition missing");
            match &inventory_def.def {
                AbiValueType::Struct(def) => match &def.fields[0].r#type {
                    AbiValueType::Vector(inner) => match inner.as_ref() {
                        AbiValueType::Named(name) => assert_eq!(name, "Item"),
                        other => panic!("expected named Item inner, got {other:?}"),
                    },
                    other => panic!("expected vector field, got {other:?}"),
                },
                other => panic!("expected struct def, got {other:?}"),
            }
            assert!(defs.iter().any(|def| def.name == "Item"));
        }

        #[test]
        fn rejects_structs_with_lifetimes_when_exposed() {
            let structs = map_with_structs(vec![parse_quote! {
                pub struct Borrowed<'a> {
                    data: &'a str,
                }
            }]);

            let enums: HashMap<String, syn::ItemEnum> = HashMap::new();
            let component_types = HashSet::new();
            let mut collector = TypeCollector::new(&structs, &enums, &[], &component_types, None)
                .expect("empty imports");
            let err = collector
                .resolve_value_type(&parse_quote!(Borrowed))
                .expect_err("structs with lifetimes should fail");
            assert!(
                err.to_string()
                    .contains("cannot use generics or lifetimes when exposed via ABI"),
                "error should mention generics/lifetimes, got {err}"
            );
        }

        #[test]
        fn resolves_arrays_and_slices() {
            let structs = map_with_structs(vec![parse_quote! {
                pub struct BlobHolder {
                    data: [u8; 32],
                }
            }]);

            let enums: HashMap<String, syn::ItemEnum> = HashMap::new();
            let component_types = HashSet::new();
            let mut collector = TypeCollector::new(&structs, &enums, &[], &component_types, None)
                .expect("empty imports");
            collector
                .resolve_value_type(&parse_quote!(BlobHolder))
                .expect("arrays should be supported");
            let defs = collector.into_definitions_and_unresolved().0;
            // Only BlobHolder is registered; arrays are inline and not registered as type definitions
            assert_eq!(defs.len(), 1);

            let struct_def = defs
                .iter()
                .find(|def| def.name == "BlobHolder")
                .expect("Struct definition missing");

            match &struct_def.def {
                AbiValueType::Struct(def) => match &def.fields[0].r#type {
                    AbiValueType::Array { inner, length } => {
                        assert_eq!(*length, 32);
                        match inner.as_ref() {
                            AbiValueType::Primitive(primitive) => {
                                assert_eq!(*primitive, PrimitiveType::U8);
                            }
                            other => panic!("expected primitive array inner, got {other:?}"),
                        }
                    }
                    other => panic!("expected array type, got {other:?}"),
                },
                other => panic!("expected struct def, got {other:?}"),
            }
        }

        #[test]
        fn box_wrappers_are_transparent() {
            let structs = map_with_structs(vec![parse_quote! {
                pub struct Player {
                    id: u64,
                }
            }]);

            let enums: HashMap<String, syn::ItemEnum> = HashMap::new();
            let component_types = HashSet::new();
            let mut collector = TypeCollector::new(&structs, &enums, &[], &component_types, None)
                .expect("empty imports");
            let value = collector
                .resolve_value_type(&parse_quote!(Box<Player>))
                .expect("Box wrapper should resolve");

            match value {
                AbiValueType::Named(name) => assert_eq!(name, "Player"),
                other => panic!("expected named Player type, got {other:?}"),
            }

            let defs = collector.into_definitions_and_unresolved().0;
            assert!(defs.iter().any(|def| def.name == "Player"));
            assert!(
                !defs.iter().any(|def| def.name == "Box<Player>"),
                "transparent boxes should not emit separate type definitions"
            );
        }

        #[test]
        fn collects_primitive_collections() {
            let structs = HashMap::new();
            let enums: HashMap<String, syn::ItemEnum> = HashMap::new();
            let component_types = HashSet::new();
            let mut collector = TypeCollector::new(&structs, &enums, &[], &component_types, None)
                .expect("empty imports");
            let value = collector
                .resolve_value_type(&parse_quote!(Vec<u8>))
                .expect("primitive collections should be collected");

            match value {
                AbiValueType::Vector(inner) => match inner.as_ref() {
                    AbiValueType::Primitive(primitive) => assert_eq!(*primitive, PrimitiveType::U8),
                    other => panic!("expected primitive inner type, got {other:?}"),
                },
                other => panic!("expected vector type, got {other:?}"),
            }

            assert!(
                collector.into_definitions_and_unresolved().0.is_empty(),
                "primitive vectors should not create type definitions"
            );
        }

        #[test]
        fn collects_bytes_as_primitive_vector() {
            let structs = HashMap::new();
            let enums: HashMap<String, syn::ItemEnum> = HashMap::new();
            let component_types = HashSet::new();
            let mut collector = TypeCollector::new(&structs, &enums, &[], &component_types, None)
                .expect("empty imports");
            let value = collector
                .resolve_value_type(&parse_quote!(Bytes))
                .expect("Bytes should be collected as a primitive vector");

            match value {
                AbiValueType::Vector(inner) => match inner.as_ref() {
                    AbiValueType::Primitive(primitive) => assert_eq!(*primitive, PrimitiveType::U8),
                    other => panic!("expected primitive inner type, got {other:?}"),
                },
                other => panic!("expected vector type, got {other:?}"),
            }

            assert!(
                collector.into_definitions_and_unresolved().0.is_empty(),
                "Bytes should not create type definitions"
            );
        }

        #[test]
        fn collects_renamed_bytes_import_as_primitive_vector() {
            let structs = HashMap::new();
            let enums: HashMap<String, syn::ItemEnum> = HashMap::new();
            let imports = vec![parse_quote!(
                use bytes::Bytes as BytesBytes;
            )];
            let component_types = HashSet::new();
            let mut collector =
                TypeCollector::new(&structs, &enums, &imports, &component_types, None)
                    .expect("bytes import should build");
            let value = collector
                .resolve_value_type(&parse_quote!(BytesBytes))
                .expect("renamed Bytes should be collected as a primitive vector");

            match value {
                AbiValueType::Vector(inner) => match inner.as_ref() {
                    AbiValueType::Primitive(primitive) => assert_eq!(*primitive, PrimitiveType::U8),
                    other => panic!("expected primitive inner type, got {other:?}"),
                },
                other => panic!("expected vector type, got {other:?}"),
            }

            assert!(
                collector.into_definitions_and_unresolved().0.is_empty(),
                "renamed Bytes should not create type definitions"
            );
        }

        #[test]
        fn resolves_inline_tuple_types() {
            let structs = HashMap::new();
            let enums: HashMap<String, syn::ItemEnum> = HashMap::new();
            let component_types = HashSet::new();
            let mut collector = TypeCollector::new(&structs, &enums, &[], &component_types, None)
                .expect("empty imports");
            let value = collector
                .resolve_value_type(&parse_quote!((u64, bool)))
                .expect("tuples should be resolved");

            match value {
                AbiValueType::Tuple(elements) => {
                    assert_eq!(
                        elements,
                        vec![
                            AbiValueType::primitive(PrimitiveType::U64),
                            AbiValueType::primitive(PrimitiveType::Bool)
                        ]
                    );
                }
                other => panic!("expected tuple value type, got {other:?}"),
            }

            assert!(
                collector.into_definitions_and_unresolved().0.is_empty(),
                "inline tuples should not create type definitions"
            );
        }

        #[test]
        fn nested_collections_emit_definitions_for_user_types() {
            let structs = map_with_structs(vec![parse_quote! {
                pub struct Receipt {
                    id: u64,
                }
            }]);

            let enums: HashMap<String, syn::ItemEnum> = HashMap::new();
            let component_types = HashSet::new();
            let mut collector = TypeCollector::new(&structs, &enums, &[], &component_types, None)
                .expect("empty imports");
            let value = collector
                .resolve_value_type(&parse_quote!(Option<Vec<Receipt>>))
                .expect("should resolve nested collections");

            match value {
                AbiValueType::Option(option_inner) => match option_inner.as_ref() {
                    AbiValueType::Vector(vector_inner) => match vector_inner.as_ref() {
                        AbiValueType::Named(name) => assert_eq!(name, "Receipt"),
                        other => panic!("expected named Receipt, got {other:?}"),
                    },
                    AbiValueType::Array { .. } => panic!("vector expected, got array"),
                    other => panic!("expected inner vector type, got {other:?}"),
                },
                AbiValueType::Array { .. } => panic!("option expected, got array"),
                other => panic!("expected option type tree, got {other:?}"),
            }

            let defs = collector.into_definitions_and_unresolved().0;
            // Only Receipt is registered; Option and Vec are inline and not registered as type definitions
            assert!(defs.iter().any(|def| def.name == "Receipt"));
            assert!(
                !defs.iter().any(|def| def.name == "Option<Vec<Receipt>>"),
                "Option types should not be registered as type definitions"
            );
        }

        #[test]
        fn resolves_structs_from_crate_imports() {
            let imports = vec![parse_quote! {
                use crate::tests::fixtures::token_store::Metadata;
            }];

            let structs = HashMap::new();
            let enums: HashMap<String, syn::ItemEnum> = HashMap::new();
            let component_types = HashSet::new();
            let mut collector =
                TypeCollector::new(&structs, &enums, &imports, &component_types, None)
                    .expect("explicit imports");
            let value = collector
                .resolve_value_type(&parse_quote!(Metadata))
                .expect("metadata should resolve via crate imports");

            match value {
                AbiValueType::Named(name) => assert_eq!(name, "Metadata"),
                other => panic!("expected named Metadata type, got {other:?}"),
            }

            let defs = collector.into_definitions_and_unresolved().0;
            assert!(
                defs.iter().any(|def| def.name == "Metadata"),
                "Metadata definition should be registered"
            );
        }

        #[test]
        fn resolves_structs_from_nested_inline_module_crate_imports() {
            let imports = vec![parse_quote! {
                use crate::tests::fixtures::nested_types::types::root::Metadata;
            }];

            let structs = HashMap::new();
            let enums: HashMap<String, syn::ItemEnum> = HashMap::new();
            let component_types = HashSet::new();
            let mut collector =
                TypeCollector::new(&structs, &enums, &imports, &component_types, None)
                    .expect("explicit imports");
            let value = collector
                .resolve_value_type(&parse_quote!(Metadata))
                .expect("nested root Metadata should resolve via crate imports");

            match value {
                AbiValueType::Named(name) => assert_eq!(name, "Metadata"),
                other => panic!("expected named Metadata type, got {other:?}"),
            }

            let defs = collector.into_definitions_and_unresolved().0;
            let metadata = defs
                .iter()
                .find(|def| def.name == "Metadata")
                .expect("Metadata definition should be registered");
            match &metadata.def {
                AbiValueType::Struct(struct_def) => {
                    assert_eq!(struct_def.fields.len(), 1);
                    assert_eq!(struct_def.fields[0].name, "root_value");
                }
                other => panic!("expected struct definition, got {other:?}"),
            }
        }

        #[test]
        fn resolves_structs_from_nested_inline_module_with_colliding_names() {
            let imports = vec![parse_quote! {
                use crate::tests::fixtures::nested_types::types::holder::Metadata;
            }];

            let structs = HashMap::new();
            let enums: HashMap<String, syn::ItemEnum> = HashMap::new();
            let component_types = HashSet::new();
            let mut collector =
                TypeCollector::new(&structs, &enums, &imports, &component_types, None)
                    .expect("explicit imports");
            let value = collector
                .resolve_value_type(&parse_quote!(Metadata))
                .expect("nested holder Metadata should resolve via crate imports");

            match value {
                AbiValueType::Named(name) => assert_eq!(name, "Metadata"),
                other => panic!("expected named Metadata type, got {other:?}"),
            }

            let defs = collector.into_definitions_and_unresolved().0;
            let metadata = defs
                .iter()
                .find(|def| def.name == "Metadata")
                .expect("Metadata definition should be registered");
            match &metadata.def {
                AbiValueType::Struct(struct_def) => {
                    assert_eq!(struct_def.fields.len(), 1);
                    assert_eq!(struct_def.fields[0].name, "holder_value");
                }
                other => panic!("expected struct definition, got {other:?}"),
            }
        }

        #[test]
        fn resolves_error_types_from_imported_module_aliases() {
            let imports = vec![parse_quote! {
                pub use crate::tests::fixtures::nested_error_event_modules::errors::holder as errors;
            }];

            let structs = HashMap::new();
            let enums: HashMap<String, syn::ItemEnum> = HashMap::new();
            let component_types = HashSet::new();
            let mut collector =
                TypeCollector::new(&structs, &enums, &imports, &component_types, None)
                    .expect("explicit imports");
            let resolved = collector
                .resolve_error_type("HolderError", Span::call_site())
                .expect("holder error should resolve from imported module alias");
            let holder_error_def =
                resolved.expect("holder error definition should be discovered via alias import");

            assert_eq!(holder_error_def.name, "HolderError");
            match holder_error_def.def {
                AbiValueType::Enum(ref enum_def) => {
                    assert_eq!(enum_def.variants.len(), 2);
                    assert_eq!(enum_def.variants[0].name, "Denied");
                    assert_eq!(enum_def.variants[1].name, "Overflow");
                }
                other => panic!("expected enum definition, got {other:?}"),
            }
        }

        #[test]
        fn resolves_event_types_from_imported_module_aliases() {
            let imports = vec![parse_quote! {
                pub use crate::tests::fixtures::nested_error_event_modules::events::holder as events;
            }];

            let structs = HashMap::new();
            let enums: HashMap<String, syn::ItemEnum> = HashMap::new();
            let component_types = HashSet::new();
            let mut collector =
                TypeCollector::new(&structs, &enums, &imports, &component_types, None)
                    .expect("explicit imports");
            let resolved = collector
                .resolve_event_type("TransferCompletedEvent", Span::call_site())
                .expect("event type should resolve from imported module alias");
            let event_def =
                resolved.expect("event type definition should be discovered via alias import");

            assert_eq!(event_def.name, "TransferCompletedEvent");
            match event_def.def {
                AbiValueType::Struct(ref struct_def) => {
                    assert_eq!(struct_def.fields.len(), 1);
                    assert_eq!(struct_def.fields[0].name, "amount");
                }
                other => panic!("expected struct definition, got {other:?}"),
            }
        }

        #[test]
        fn does_not_resolve_unimported_event_from_direct_type_import() {
            let imports = vec![parse_quote! {
                use crate::tests::fixtures::token_store::Metadata;
            }];

            let structs = HashMap::new();
            let enums: HashMap<String, syn::ItemEnum> = HashMap::new();
            let component_types = HashSet::new();
            let mut collector =
                TypeCollector::new(&structs, &enums, &imports, &component_types, None)
                    .expect("explicit imports");

            let resolved = collector
                .resolve_event_type("TokenStore", Span::call_site())
                .expect("unimported event lookup should not error");

            assert!(
                resolved.is_none(),
                "unimported event types must not be discovered via sibling scanning"
            );
        }

        #[test]
        fn resolves_enums_from_crate_imports() {
            let imports = vec![parse_quote! {
                use crate::tests::fixtures::token_store::TokenStatus;
            }];

            let structs = HashMap::new();
            let enums: HashMap<String, syn::ItemEnum> = HashMap::new();
            let component_types = HashSet::new();
            let mut collector =
                TypeCollector::new(&structs, &enums, &imports, &component_types, None)
                    .expect("explicit imports");
            let value = collector
                .resolve_value_type(&parse_quote!(TokenStatus))
                .expect("TokenStatus enum should resolve via crate imports");

            match value {
                AbiValueType::Named(name) => assert_eq!(name, "TokenStatus"),
                other => panic!("expected named TokenStatus type, got {other:?}"),
            }

            let defs = collector.into_definitions_and_unresolved().0;
            let enum_def = defs
                .iter()
                .find(|def| def.name == "TokenStatus")
                .expect("TokenStatus definition should be registered");

            match &enum_def.def {
                AbiValueType::Enum(def) => {
                    assert_eq!(def.variants.len(), 3);
                    assert_eq!(def.variants[0].name, "Active");
                    assert_eq!(def.variants[1].name, "Frozen");
                    assert_eq!(def.variants[2].name, "Burned");
                }
                other => panic!("expected enum definition, got {other:?}"),
            }
        }

        #[test]
        fn resolves_complex_enums_from_crate_imports() {
            let imports = vec![parse_quote! {
                use crate::tests::fixtures::token_store::TokenEvent;
            }];

            let structs = HashMap::new();
            let enums: HashMap<String, syn::ItemEnum> = HashMap::new();
            let component_types = HashSet::new();
            let mut collector =
                TypeCollector::new(&structs, &enums, &imports, &component_types, None)
                    .expect("explicit imports");
            let value = collector
                .resolve_value_type(&parse_quote!(TokenEvent))
                .expect("TokenEvent enum should resolve via crate imports");

            match value {
                AbiValueType::Named(name) => assert_eq!(name, "TokenEvent"),
                other => panic!("expected named TokenEvent type, got {other:?}"),
            }

            let defs = collector.into_definitions_and_unresolved().0;
            let enum_def = defs
                .iter()
                .find(|def| def.name == "TokenEvent")
                .expect("TokenEvent definition should be registered");

            match &enum_def.def {
                AbiValueType::Enum(def) => match def.variants.as_slice() {
                    [transfer, mint, burn] => {
                        assert_eq!(transfer.name, "Transfer");
                        assert_eq!(mint.name, "Mint");
                        assert_eq!(burn.name, "Burn");

                        assert_variant_has_named_u64_fields(transfer, &["from", "to", "amount"]);
                        for variant in [mint, burn] {
                            assert_variant_has_single_u64_tuple_payload(variant);
                        }
                    }
                    other => panic!("expected exactly 3 variants, got {}", other.len()),
                },
                other => panic!("expected enum definition, got {other:?}"),
            }
        }

        #[test]
        fn resolves_type_aliases_from_crate_imports() {
            let imports = vec![parse_quote! {
                use crate::tests::fixtures::token_store::TokenAmount;
            }];

            let structs = HashMap::new();
            let enums: HashMap<String, syn::ItemEnum> = HashMap::new();
            let component_types = HashSet::new();
            let mut collector =
                TypeCollector::new(&structs, &enums, &imports, &component_types, None)
                    .expect("explicit imports");
            let value = collector
                .resolve_value_type(&parse_quote!(TokenAmount))
                .expect("TokenAmount type alias should resolve via crate imports");

            // Type alias should resolve to its underlying type (u64), which is a primitive
            match value {
                AbiValueType::Primitive(prim) => {
                    assert_eq!(prim, PrimitiveType::U64);
                }
                other => panic!("expected primitive u64 type, got {other:?}"),
            }
        }

        #[test]
        fn imported_type_alias_to_external_path_records_unresolved() {
            let imports = vec![parse_quote! {
                use crate::tests::fixtures::token_store::ExternalSystemTypeAlias;
            }];

            let structs = HashMap::new();
            let enums: HashMap<String, syn::ItemEnum> = HashMap::new();
            let component_types = HashSet::new();
            let mut collector =
                TypeCollector::new(&structs, &enums, &imports, &component_types, None)
                    .expect("explicit imports");

            let value = collector
                .resolve_value_type(&parse_quote!(ExternalSystemTypeAlias))
                .expect("external alias should resolve to named placeholder");

            match value {
                AbiValueType::Named(name) => assert_eq!(name, "SystemType"),
                other => panic!("expected named SystemType type, got {other:?}"),
            }

            let (_, unresolved) = collector.into_definitions_and_unresolved();
            assert_eq!(
                unresolved.len(),
                1,
                "external alias target should be emitted as unresolved type"
            );
            assert_eq!(unresolved[0].abi_name(), "SystemType");
            assert_eq!(
                unresolved[0].rust_path(),
                &["gen_system_types", "SystemType"]
            );
        }

        #[test]
        fn resolves_local_type_aliases() {
            let structs = HashMap::new();
            let enums: HashMap<String, syn::ItemEnum> = HashMap::new();
            let component_types = HashSet::new();
            let mut type_aliases = HashMap::new();
            type_aliases.insert(
                "LocalAmount".to_string(),
                parse_quote!(
                    type LocalAmount = u64;
                ),
            );

            let mut collector = TypeCollector::new(&structs, &enums, &[], &component_types, None)
                .expect("empty imports");
            collector.set_local_type_alias_definitions(&type_aliases);
            let value = collector
                .resolve_value_type(&parse_quote!(LocalAmount))
                .expect("local type alias should resolve");

            match value {
                AbiValueType::Primitive(prim) => {
                    assert_eq!(prim, PrimitiveType::U64);
                }
                other => panic!("expected primitive u64 type, got {other:?}"),
            }
        }

        #[test]
        fn resolves_local_type_aliases_to_structs() {
            let mut structs = HashMap::new();
            structs.insert(
                "MyType".to_string(),
                parse_quote! {
                    struct MyType {
                        x: u64,
                    }
                },
            );
            let enums: HashMap<String, syn::ItemEnum> = HashMap::new();
            let component_types = HashSet::new();
            let mut type_aliases = HashMap::new();
            type_aliases.insert(
                "AliasType".to_string(),
                parse_quote!(
                    type AliasType = MyType;
                ),
            );

            let mut collector = TypeCollector::new(&structs, &enums, &[], &component_types, None)
                .expect("empty imports");
            collector.set_local_type_alias_definitions(&type_aliases);
            let value = collector
                .resolve_value_type(&parse_quote!(AliasType))
                .expect("local type alias to struct should resolve");

            match value {
                AbiValueType::Named(name) => assert_eq!(name, "MyType"),
                other => panic!("expected named MyType type, got {other:?}"),
            }

            let defs = collector.into_definitions_and_unresolved().0;
            let struct_def = defs
                .iter()
                .find(|def| def.name == "MyType")
                .expect("MyType definition should be registered");
            match &struct_def.def {
                AbiValueType::Struct(def) => {
                    assert_eq!(def.fields.len(), 1);
                    assert_eq!(def.fields[0].name, "x");
                    match &def.fields[0].r#type {
                        AbiValueType::Primitive(prim) => assert_eq!(prim, &PrimitiveType::U64),
                        other => panic!("expected primitive u64 field, got {other:?}"),
                    }
                }
                other => panic!("expected struct definition, got {other:?}"),
            }
        }

        #[test]
        fn rejects_cyclic_type_aliases() {
            let structs = HashMap::new();
            let enums: HashMap<String, syn::ItemEnum> = HashMap::new();
            let component_types = HashSet::new();
            let mut type_aliases = HashMap::new();
            type_aliases.insert(
                "AliasA".to_string(),
                parse_quote!(
                    type AliasA = AliasB;
                ),
            );
            type_aliases.insert(
                "AliasB".to_string(),
                parse_quote!(
                    type AliasB = AliasA;
                ),
            );

            let mut collector = TypeCollector::new(&structs, &enums, &[], &component_types, None)
                .expect("empty imports");
            collector.set_local_type_alias_definitions(&type_aliases);
            let err = collector
                .resolve_value_type(&parse_quote!(AliasA))
                .expect_err("cyclic type aliases should error");
            assert!(
                err.to_string().contains("Cyclic type alias"),
                "Unexpected error message: {err}"
            );
        }

        #[test]
        fn resolves_renamed_imported_enums() {
            let imports = vec![parse_quote! {
                use crate::tests::fixtures::token_store::TokenStatus as LocalStatus;
            }];

            let structs = HashMap::new();
            let enums: HashMap<String, syn::ItemEnum> = HashMap::new();
            let component_types = HashSet::new();
            let mut collector =
                TypeCollector::new(&structs, &enums, &imports, &component_types, None)
                    .expect("explicit imports");
            let value = collector
                .resolve_value_type(&parse_quote!(LocalStatus))
                .expect("renamed enum should resolve via crate imports");

            match value {
                AbiValueType::Named(name) => assert_eq!(name, "LocalStatus"),
                other => panic!("expected named LocalStatus type, got {other:?}"),
            }

            let defs = collector.into_definitions_and_unresolved().0;
            let enum_def = defs
                .iter()
                .find(|def| def.name == "LocalStatus")
                .expect("LocalStatus definition should be registered");

            match &enum_def.def {
                AbiValueType::Enum(def) => {
                    assert_eq!(def.variants.len(), 3);
                    assert_eq!(def.variants[0].name, "Active");
                }
                other => panic!("expected enum definition, got {other:?}"),
            }
        }

        #[test]
        fn resolves_recursive_enums_without_recursing_forever() {
            let structs = HashMap::new();
            let mut enums: HashMap<String, syn::ItemEnum> = HashMap::new();
            enums.insert(
                "Node".to_string(),
                parse_quote! {
                    enum Node {
                        Next(Box<Node>),
                        End,
                    }
                },
            );
            let component_types = HashSet::new();
            let mut collector = TypeCollector::new(&structs, &enums, &[], &component_types, None)
                .expect("empty imports");
            let value = collector
                .resolve_value_type(&parse_quote!(Node))
                .expect("recursive enum should resolve");

            match value {
                AbiValueType::Named(name) => assert_eq!(name, "Node"),
                other => panic!("expected named Node type, got {other:?}"),
            }

            let defs = collector.into_definitions_and_unresolved().0;
            let enum_def = defs
                .iter()
                .find(|def| def.name == "Node")
                .expect("Node definition should be registered");

            match &enum_def.def {
                AbiValueType::Enum(def) => {
                    assert_eq!(def.variants.len(), 2);
                    assert_eq!(def.variants[0].name, "Next");
                    assert_eq!(def.variants[1].name, "End");
                }
                other => panic!("expected enum definition, got {other:?}"),
            }
        }

        #[test]
        fn resolves_component_types() {
            let mut component_types = HashSet::new();
            component_types.insert("FungibleTokenHolderComponent".to_string());
            component_types.insert("FungibleTokenRootComponent".to_string());

            let structs = HashMap::new();
            let enums: HashMap<String, syn::ItemEnum> = HashMap::new();
            let mut collector = TypeCollector::new(&structs, &enums, &[], &component_types, None)
                .expect("empty imports");

            let value = collector
                .resolve_value_type(&parse_quote!(FungibleTokenHolderComponent))
                .expect("component type should resolve");

            match value {
                AbiValueType::Named(name) => assert_eq!(name, "FungibleTokenHolderComponent"),
                other => panic!("expected named component type, got {other:?}"),
            }

            let defs = collector.into_definitions_and_unresolved().0;
            let component_def = defs
                .iter()
                .find(|def| def.name == "FungibleTokenHolderComponent")
                .expect("component definition missing");

            match &component_def.def {
                AbiValueType::Struct(struct_def) => {
                    assert_eq!(struct_def.fields.len(), 1);
                    assert_eq!(struct_def.fields[0].name, "component_id");
                    match &struct_def.fields[0].r#type {
                        AbiValueType::Named(name) => assert_eq!(name, "GvmComponentId"),
                        other => panic!("expected GvmComponentId type, got {other:?}"),
                    }
                }
                other => panic!("expected struct definition, got {other:?}"),
            }
        }
    }

    #[test]
    fn parses_type_alias_definitions_from_module() {
        let module_tokens = quote! {
            pub mod alias_parse_test {
                use genie::{installation_request, public, Result};

                type LocalAmount = u64;

                pub struct AliasComponent;

                pub enum AliasParseTestComponents {
                    Root,
                }

                impl AliasComponent {
                    #[installation_request]
                    pub async fn installation_request(
                        &mut self,
                        _component_type: AliasParseTestComponents,
                    ) -> Result<()> {
                        Ok(())
                    }

                    #[public]
                    pub fn mirror(amount: LocalAmount) -> Result<LocalAmount> {
                        Ok(amount)
                    }
                }
            }
        };

        let module: ItemMod = parse2(module_tokens).expect("Failed to parse alias module");
        let info = extract_component_info(&module).expect("Failed to extract component info");

        let alias = info
            .type_alias_definitions
            .get("LocalAmount")
            .expect("Expected LocalAmount alias to be collected");
        let alias_target = match &*alias.ty {
            Type::Path(type_path) => type_path
                .path
                .segments
                .last()
                .map(|segment| segment.ident.to_string()),
            other => panic!("expected alias path type, got {other:?}"),
        };
        assert_eq!(alias_target.as_deref(), Some("u64"));
    }

    #[test]
    fn parses_enum_definitions_from_module() {
        let module_tokens = quote! {
            pub mod enum_parse_test {
                use genie::{installation_request, public, Result};

                pub enum LocalStatus {
                    Active,
                    Frozen,
                }

                pub struct EnumComponent;

                pub enum EnumParseTestComponents {
                    Root,
                }

                impl EnumComponent {
                    #[installation_request]
                    pub async fn installation_request(
                        &mut self,
                        _component_type: EnumParseTestComponents,
                    ) -> Result<()> {
                        Ok(())
                    }

                    #[public]
                    pub fn status() -> Result<LocalStatus> {
                        Ok(LocalStatus::Active)
                    }
                }
            }
        };

        let module: ItemMod = parse2(module_tokens).expect("Failed to parse enum module");
        let info = extract_component_info(&module).expect("Failed to extract component info");

        let local_status = info
            .enum_definitions
            .get("LocalStatus")
            .expect("Expected LocalStatus enum to be collected");
        let variant_names: Vec<String> = local_status
            .variants
            .iter()
            .map(|variant| variant.ident.to_string())
            .collect();
        assert_eq!(
            variant_names,
            vec!["Active".to_string(), "Frozen".to_string()]
        );
    }

    #[test]
    fn test_root_abi_generation() {
        let root_module = create_root_test_module();
        let info =
            extract_component_info(&root_module).expect("Failed to extract root component info");
        let abi = AbiGenerator::new(&info)
            .with_installation_context(InstallationContext {
                has_installation_request: true,
                ..Default::default()
            })
            .generate()
            .expect("Failed to generate ABI methods");
        let methods = abi.methods;

        assert_eq!(methods.len(), 5);

        let deploy_abi = methods
            .iter()
            .find(|m| m.name == "deploy")
            .expect("deploy ABI not found");
        assert_eq!(deploy_abi.access_modifier, AccessModifier::RuntimeOnly);
        assert_eq!(deploy_abi.params.len(), 2);
        assert_eq!(deploy_abi.params[0].name, "name");
        assert_method_type_string(&deploy_abi.params[0].r#type, "String");
        assert_eq!(deploy_abi.params[1].name, "initial_supply");
        assert_method_type_string(&deploy_abi.params[1].r#type, "u64");
        assert!(deploy_abi.is_async);

        let view_abi = methods
            .iter()
            .find(|m| m.name == "get_balance")
            .expect("get_balance ABI not found");
        assert_eq!(view_abi.access_modifier, AccessModifier::View);
        assert_eq!(view_abi.params.len(), 0);
        assert!(!view_abi.is_async);

        let public_abi = methods
            .iter()
            .find(|m| m.name == "generic_entry")
            .expect("generic_entry ABI not found");
        assert_eq!(public_abi.access_modifier, AccessModifier::Public);

        let private_methods_abi = methods
            .iter()
            .find(|m| m.name == "internal_call")
            .expect("internal_call ABI not found");
        assert_eq!(private_methods_abi.access_modifier, AccessModifier::Private);
        assert_eq!(private_methods_abi.params[0].name, "value");
        assert_method_type_string(&private_methods_abi.params[0].r#type, "u32");
        assert!(private_methods_abi.is_async);

        let installation_request_abi = methods
            .iter()
            .find(|m| m.name == "installation_request")
            .expect("installation_request ABI not found");
        assert_eq!(
            installation_request_abi.access_modifier,
            AccessModifier::RuntimeOnly
        );
        assert_method_type_string(
            &installation_request_abi.params[0].r#type,
            "ComponentTypeIndex",
        );
        assert!(installation_request_abi.is_async);
    }

    #[test]
    fn test_user_abi_generation() {
        let user_module = create_user_test_module();
        let info =
            extract_component_info(&user_module).expect("Failed to extract user component info");
        let abi = AbiGenerator::new(&info)
            .with_installation_context(InstallationContext {
                has_installation_request: false,
                contract_role_type: None,
                // Provide the installation_request return value type that the user component references
                root_installation_return_type: Some("()"),
            })
            .generate()
            .expect("Failed to generate ABI methods");
        let methods = abi.methods;

        assert_eq!(methods.len(), 4);

        let install_abi = methods
            .iter()
            .find(|m| m.name == "install")
            .expect("install ABI not found");
        assert_eq!(install_abi.access_modifier, AccessModifier::RuntimeOnly);
        // First param is the installation_request return value (required for all install functions)
        assert_eq!(install_abi.params[0].name, "_installation_return_value");
        assert!(install_abi.is_async);

        let view_abi = methods
            .iter()
            .find(|m| m.name == "get_info")
            .expect("get_info ABI not found");
        assert_eq!(view_abi.access_modifier, AccessModifier::View);
        assert!(!view_abi.is_async);

        let owner_abi = methods
            .iter()
            .find(|m| m.name == "transfer")
            .expect("transfer ABI not found");
        assert_eq!(owner_abi.access_modifier, AccessModifier::Owner);
        assert_eq!(owner_abi.params.len(), 2);
        assert_eq!(owner_abi.params[0].name, "amount");
        assert_eq!(owner_abi.params[1].name, "recipient");
        assert!(!owner_abi.is_async);

        let public_abi = methods
            .iter()
            .find(|m| m.name == "public_action")
            .expect("public_action ABI not found");
        assert_eq!(public_abi.access_modifier, AccessModifier::Public);
        assert_eq!(public_abi.params[0].name, "data");
        assert_method_type_string(&public_abi.params[0].r#type, "Vec<u8>");
        assert!(public_abi.is_async);
    }

    #[test]
    fn test_user_abi_generation_with_bytes_param() {
        let user_module: ItemMod = parse_quote! {
            pub mod user {
                use bytes::Bytes;
                use genie::{install, public, view};
                use genie::Result;

                pub struct User;

                impl User {
                    #[install]
                    pub async fn install(
                        _installation_return_value: (),
                    ) -> Result<Self> {
                        Ok(Self)
                    }

                    #[view]
                    pub fn get_info() -> Result<String> {
                        Ok("info".to_string())
                    }

                    #[public]
                    pub async fn public_action(data: Bytes) -> Result<bool> {
                        Ok(true)
                    }
                }
            }
        };
        let info =
            extract_component_info(&user_module).expect("Failed to extract user component info");
        let abi = AbiGenerator::new(&info)
            .with_installation_context(InstallationContext {
                has_installation_request: false,
                contract_role_type: None,
                root_installation_return_type: Some("()"),
            })
            .generate()
            .expect("Failed to generate ABI methods");
        let methods = abi.methods;

        let public_abi = methods
            .iter()
            .find(|m| m.name == "public_action")
            .expect("public_action ABI not found");
        assert_eq!(public_abi.params[0].name, "data");
        assert_method_type_string(&public_abi.params[0].r#type, "Vec<u8>");
        assert!(public_abi.is_async);
    }

    #[test]
    fn test_abi_generation_with_nested_generics() {
        let module_with_nested_generics: ItemMod = parse_quote! {
            pub mod nested_test {
                use genie::{entry, view};
                use genie::Result;

                pub struct NestedTest;

                impl NestedTest {
                    #[view]
                    pub fn simple_option(data: Option<String>) -> Result<()> {
                        Ok(())
                    }

                    #[view]
                    pub fn vec_of_options(items: Vec<Option<u64>>) -> Result<()> {
                        Ok(())
                    }

                    #[view]
                    pub fn vec_of_tuples(pairs: Vec<(u32, u32)>) -> Result<()> {
                        Ok(())
                    }

                    #[public]
                    pub fn deeply_nested(
                        complex: Result<Vec<Option<String>>, String>
                    ) -> Result<()> {
                        Ok(())
                    }

                    #[public]
                    pub fn multiple_nested(
                        map_data: Vec<(String, Option<u64>)>,
                        result_data: Result<Option<Vec<String>>, String>
                    ) -> Result<()> {
                        Ok(())
                    }
                }
            }
        };

        let info = extract_component_info(&module_with_nested_generics)
            .expect("Failed to extract component info");
        let abi = AbiGenerator::new(&info)
            .generate()
            .expect("Failed to generate ABI methods");
        let methods = abi.methods;

        assert_eq!(methods.len(), 5);

        let simple_option = methods
            .iter()
            .find(|m| m.name == "simple_option")
            .expect("simple_option not found");
        assert_method_type_string(&simple_option.params[0].r#type, "Option<String>");

        let vec_of_options = methods
            .iter()
            .find(|m| m.name == "vec_of_options")
            .expect("vec_of_options not found");
        assert_method_type_string(&vec_of_options.params[0].r#type, "Vec<Option<u64>>");

        let vec_of_tuples = methods
            .iter()
            .find(|m| m.name == "vec_of_tuples")
            .expect("vec_of_tuples not found");
        assert_method_type_string(&vec_of_tuples.params[0].r#type, "Vec<(u32, u32)>");

        let deeply_nested = methods
            .iter()
            .find(|m| m.name == "deeply_nested")
            .expect("deeply_nested not found");
        assert_method_type_string(
            &deeply_nested.params[0].r#type,
            "genie::GenieResult<Vec<Option<String>>, String>",
        );

        let multiple_nested = methods
            .iter()
            .find(|m| m.name == "multiple_nested")
            .expect("multiple_nested not found");
        assert_eq!(multiple_nested.params.len(), 2);
        assert_method_type_string(
            &multiple_nested.params[0].r#type,
            "Vec<(String, Option<u64>)>",
        );
        assert_method_type_string(
            &multiple_nested.params[1].r#type,
            "genie::GenieResult<Option<Vec<String>>, String>",
        );
    }

    #[test]
    fn test_abi_generation_with_callback_result() {
        let module_with_callback_result: ItemMod = parse_quote! {
            pub mod callback_result_test {
                use genie::{private, view};
                use genie::{CallbackResult, Result};

                pub struct CallbackResultTest;

                impl CallbackResultTest {
                    #[private]
                    pub fn on_bool_callback(result: CallbackResult<bool>) -> Result<()> {
                        Ok(())
                    }

                    #[private]
                    pub fn on_string_callback(
                        result: CallbackResult<String>,
                        extra: u32,
                    ) -> Result<()> {
                        Ok(())
                    }

                    #[private]
                    pub fn on_nested_callback(
                        result: CallbackResult<Vec<Option<u64>>>,
                    ) -> Result<()> {
                        Ok(())
                    }

                    #[view]
                    pub fn view_with_result_param(
                        data: Result<String, String>,
                    ) -> Result<()> {
                        Ok(())
                    }
                }
            }
        };

        let info = extract_component_info(&module_with_callback_result)
            .expect("Failed to extract component info");
        let abi = AbiGenerator::new(&info)
            .generate()
            .expect("Failed to generate ABI methods");
        let methods = abi.methods;

        assert_eq!(methods.len(), 4);

        let on_bool = methods
            .iter()
            .find(|m| m.name == "on_bool_callback")
            .expect("on_bool_callback not found");
        assert_eq!(on_bool.params.len(), 1);
        assert_method_type_string(&on_bool.params[0].r#type, "genie::CallbackResult<bool>");

        let on_string = methods
            .iter()
            .find(|m| m.name == "on_string_callback")
            .expect("on_string_callback not found");
        assert_eq!(on_string.params.len(), 2);
        assert_method_type_string(&on_string.params[0].r#type, "genie::CallbackResult<String>");
        assert_method_type_string(&on_string.params[1].r#type, "u32");

        let on_nested = methods
            .iter()
            .find(|m| m.name == "on_nested_callback")
            .expect("on_nested_callback not found");
        assert_eq!(on_nested.params.len(), 1);
        assert_method_type_string(
            &on_nested.params[0].r#type,
            "genie::CallbackResult<Vec<Option<u64>>>",
        );

        let view_with_result = methods
            .iter()
            .find(|m| m.name == "view_with_result_param")
            .expect("view_with_result_param not found");
        assert_eq!(view_with_result.params.len(), 1);
        assert_method_type_string(
            &view_with_result.params[0].r#type,
            "genie::GenieResult<String, String>",
        );
    }

    #[test]
    fn test_components_enum_type_is_exported() {
        let module_with_components_enum: ItemMod = parse_quote! {
            pub mod components_enum_test {
                use genie::Result;
                use genie::view;

                pub struct ComponentsEnumTest;

                impl ComponentsEnumTest {
                    #[view]
                    pub fn accept_role(role: ExampleComponents) -> Result<()> {
                        Ok(())
                    }
                }
            }
        };

        let info = extract_component_info(&module_with_components_enum)
            .expect("Failed to extract component info");
        let metadata = ComponentsEnumMetadata {
            name: "ExampleComponents".to_string(),
            variants: vec![
                ComponentsEnumVariant {
                    name: "Alpha".to_string(),
                },
                ComponentsEnumVariant {
                    name: "Beta".to_string(),
                },
            ],
        };

        let abi = AbiGenerator::new(&info)
            .with_contract_components_enum(metadata)
            .generate()
            .expect("Failed to generate ABI methods");

        let method = abi
            .methods
            .iter()
            .find(|m| m.name == "accept_role")
            .expect("accept_role ABI not found");
        assert_eq!(method.params.len(), 1);
        assert_method_type_string(&method.params[0].r#type, "ExampleComponents");

        let enum_definition = abi
            .types
            .iter()
            .find(|def| def.name == "ExampleComponents")
            .expect("Enum type not exported");
        match &enum_definition.def {
            AbiValueType::Enum(enum_def) => {
                assert_eq!(enum_def.variants.len(), 2);
                // Wire format discriminant is the variant's position (0, 1, 2...),
                // regardless of explicit Rust discriminant values
                assert_eq!(enum_def.variants[0].name, "Alpha");
                assert!(enum_def.variants[0].fields.is_none());
                assert_eq!(enum_def.variants[1].name, "Beta");
                assert!(enum_def.variants[1].fields.is_none());
            }
            other => panic!("Expected enum definition, got {other:?}"),
        }
    }

    #[test]
    fn test_abi_generation_with_lifetime_generics_produces_error() {
        use crate::abi::ast_utils::type_to_string;
        use syn::Type;

        let lifetime_generic: Type = parse_quote! { Foo<'a> };
        let result = type_to_string(&lifetime_generic);
        assert!(result.is_err());
        assert!(
            result
                .expect_err("Expected error for lifetime-only generic")
                .to_string()
                .contains("Lifetimes and const generics are not supported")
        );

        let lifetime_with_type: Type = parse_quote! { Bar<'a, String> };
        let result_mixed = type_to_string(&lifetime_with_type);
        assert!(result_mixed.is_err());
        assert!(
            result_mixed
                .expect_err("Expected error for mixed lifetime and type generic")
                .to_string()
                .contains("Lifetimes and const generics are not supported")
        );
    }

    #[test]
    fn test_abi_generation_with_tuple_returns() {
        let module_with_tuples: ItemMod = parse_quote! {
            pub mod tuple_test {
                use genie::{view, entry};
                use genie::Result;

                pub struct TupleTest;

                impl TupleTest {
                    #[view]
                    pub fn get_pair() -> Result<(u64, u64)> {
                        Ok((1, 2))
                    }

                    #[view]
                    pub fn get_triple() -> Result<(String, u32, bool)> {
                        Ok(("test".to_string(), 42, true))
                    }

                    #[public]
                    pub fn single_value() -> Result<String> {
                        Ok("single".to_string())
                    }

                    #[view]
                    pub fn unit_return() -> Result<()> {
                        Ok(())
                    }
                }
            }
        };

        let info =
            extract_component_info(&module_with_tuples).expect("Failed to extract component info");
        let abi = AbiGenerator::new(&info)
            .generate()
            .expect("Failed to generate ABI methods");
        let methods = abi.methods;

        assert_eq!(methods.len(), 4);

        // Test tuple return (u64, u64) - should be array with two elements
        let get_pair = methods
            .iter()
            .find(|m| m.name == "get_pair")
            .expect("get_pair not found");
        assert_eq!(return_type_strings(&get_pair.returns), vec!["u64", "u64"]);

        // Test tuple return (String, u32, bool) - should be array with three elements
        let get_triple = methods
            .iter()
            .find(|m| m.name == "get_triple")
            .expect("get_triple not found");
        assert_eq!(
            return_type_strings(&get_triple.returns),
            vec!["String", "u32", "bool"]
        );

        // Test single value return - should be array with one element
        let single_value = methods
            .iter()
            .find(|m| m.name == "single_value")
            .expect("single_value not found");
        assert_eq!(return_type_strings(&single_value.returns), vec!["String"]);

        // Test unit return - should be empty array
        let unit_return = methods
            .iter()
            .find(|m| m.name == "unit_return")
            .expect("unit_return not found");
        assert!(return_type_strings(&unit_return.returns).is_empty());
    }

    #[test]
    fn test_root_associated_types_extraction() {
        let root_module_with_types: ItemMod = parse_quote! {
            pub mod root {
                use genie::{deploy, installation_request, view};
                use genie::Result;

                pub struct RootContract;

                /// Components provided to the root install routine.
                pub struct ContractComponents {
                    /// Unique identifier for the root component.
                    pub root_id: u32,
                    /// Human readable name for logging.
                    pub display_name: String,
                }

                pub struct Metadata {
                    pub name: String,
                    pub version: String,
                }

                impl RootContract {
                    #[installation_request]
                    pub async fn installation_request(
                        &mut self,
                        _component_type: ContractComponents,
                    ) -> Result<Metadata> {
                        Ok(Metadata {
                            name: "test".to_string(),
                            version: "1.0".to_string(),
                        })
                    }

                    #[deploy]
                    pub async fn deploy(name: String) -> Result<Self> {
                        Ok(Self)
                    }

                    #[view]
                    pub fn get_info() -> Result<String> {
                        Ok("info".to_string())
                    }
                }
            }
        };

        let info = extract_component_info(&root_module_with_types)
            .expect("Failed to extract component info with types");

        // Verify associated types were extracted
        assert_eq!(info.root_role_type, Some("ContractComponents".to_string()));
        assert_eq!(
            info.root_installation_return_type,
            Some("Metadata".to_string())
        );

        // Generate ABI and verify installation_request uses extracted types
        let abi = AbiGenerator::new(&info)
            .with_installation_context(InstallationContext {
                has_installation_request: true,
                contract_role_type: info.root_role_type.as_deref(),
                root_installation_return_type: info.root_installation_return_type.as_deref(),
            })
            .generate()
            .expect("Failed to generate ABI methods");
        let methods = abi.methods;

        let installation_request = methods
            .iter()
            .find(|m| m.name == "installation_request")
            .expect("installation_request method not found");

        // Verify the parameter type uses the extracted ComponentType
        assert_eq!(installation_request.params[0].name, "role");
        assert_method_type_string(&installation_request.params[0].r#type, "ContractComponents");

        // Verify the return type uses the extracted installation_request return value type
        // Note: Result wrapper is removed in ABI generation, returns is an array
        assert_eq!(
            return_type_strings(&installation_request.returns),
            vec!["Metadata"]
        );

        let contract_components_def = abi
            .types
            .iter()
            .find(|def| def.name == "ContractComponents")
            .expect("ContractComponents definition missing");
        assert_eq!(
            contract_components_def.docs,
            vec!["Components provided to the root install routine.".to_string()]
        );
        match &contract_components_def.def {
            AbiValueType::Struct(def) => {
                assert_eq!(def.fields.len(), 2);
                assert_eq!(
                    def.fields[0].docs,
                    vec!["Unique identifier for the root component.".to_string()]
                );
                assert_eq!(
                    def.fields[1].docs,
                    vec!["Human readable name for logging.".to_string()]
                );
            }
            other => panic!("expected struct definition, got {other:?}"),
        }
    }

    fn find_child_module(parent: &ItemMod, name: &str) -> ItemMod {
        let Some((_, items)) = &parent.content else {
            panic!("expected inline module");
        };
        for item in items {
            if let Item::Mod(module) = item
                && module.ident == name
            {
                return module.clone();
            }
        }
        panic!("missing expected submodule: {name}");
    }

    #[test]
    fn generate_abi_includes_installation_return_type_when_discoverable_via_sibling_import() {
        // A minimal "contract-like" module that contains both a root component and a holder-like
        // component. The holder-like component imports `TokenStore` from a sibling module that also
        // defines `Metadata` (see `tests/fixtures/token_store.rs`).
        //
        // This matches the real-world pattern:
        // - root decides installation_request returns Metadata
        // - holder-like does not import `Metadata` directly
        // - holder-like imports `TokenStore` from the same module, making `Metadata` discoverable as
        //   a sibling definition in that imported module.
        let contract_like: ItemMod = parse_quote! {
            pub mod contract_like {
                pub mod root {
                    use genie::{installation_request, Result};
                    pub use crate::tests::fixtures::token_store::Metadata;

                    pub struct DummyRoot;

                    pub enum ContractLikeComponents {
                        Root,
                    }

                    impl DummyRoot {
                        #[installation_request]
                        pub async fn installation_request(
                            &mut self,
                            _component_type: ContractLikeComponents,
                        ) -> Result<Metadata> {
                            Ok(Metadata {
                                name: "test".to_string(),
                                value: 0,
                            })
                        }
                    }
                }

                pub mod holder_like {
                    use genie::{install, view, Result};
                    use crate::tests::fixtures::token_store::TokenStore;

                    pub struct HolderLike;

                    impl HolderLike {
                        #[view]
                        pub fn get_store() -> Result<TokenStore> {
                            unimplemented!()
                        }

                        #[install]
                        pub async fn install(
                            _metadata: super::root::Metadata,
                        ) -> Result<Self> {
                            Ok(Self)
                        }
                    }
                }
            }
        };

        let root_module = find_child_module(&contract_like, "root");
        let holder_module = find_child_module(&contract_like, "holder_like");

        let root_component_info =
            extract_component_info(&root_module).expect("Failed to extract root info");
        let info =
            extract_component_info(&holder_module).expect("Failed to extract component info");
        let abi = AbiGenerator::new(&info)
            .with_installation_context(InstallationContext {
                has_installation_request: false,
                contract_role_type: None,
                root_installation_return_type: root_component_info
                    .root_installation_return_type
                    .as_deref(),
            })
            .generate()
            .expect("ABI generation should succeed");

        assert!(
            abi.types.iter().any(|def| def.name == "TokenStore"),
            "TokenStore should be present (imported via use statement)"
        );
        assert!(
            abi.types.iter().any(|def| def.name == "Metadata"),
            "Metadata should be present (discovered as a sibling struct in the imported module)"
        );
    }

    #[test]
    fn unresolved_installation_return_type_produces_named_placeholder() {
        let contract_like: ItemMod = parse_quote! {
            pub mod contract_like {
                pub mod token_store {
                    pub struct Metadata;
                }

                pub mod root {
                    use genie::{installation_request, Result};

                    pub struct DummyRoot;

                    pub enum ContractLikeComponents {
                        Root,
                    }

                    impl DummyRoot {
                        #[installation_request]
                        pub async fn installation_request(
                            &mut self,
                            _component_type: ContractLikeComponents,
                        ) -> Result<super::token_store::Metadata> {
                            Ok(super::token_store::Metadata)
                        }
                    }
                    pub use super::token_store::Metadata;
                }

                pub mod issuer_like {
                    use genie::{install, Result};

                    pub struct IssuerLike;

                    impl IssuerLike {
                        #[install]
                        pub async fn install(
                        _metadata: super::root::Metadata,
                        ) -> Result<Self> {
                            Ok(Self)
                        }
                    }
                }
            }
        };

        let root_module = find_child_module(&contract_like, "root");
        let issuer_module = find_child_module(&contract_like, "issuer_like");

        let root_component_info =
            extract_component_info(&root_module).expect("Failed to extract root info");
        let info =
            extract_component_info(&issuer_module).expect("Failed to extract component info");

        // Unresolved types are now tolerated as Named placeholders.
        let output = AbiGenerator::new(&info)
            .with_installation_context(InstallationContext {
                has_installation_request: false,
                contract_role_type: None,
                root_installation_return_type: root_component_info
                    .root_installation_return_type
                    .as_deref(),
            })
            .generate()
            .expect("Unresolved types should produce Named placeholders");

        let install_method = output
            .methods
            .iter()
            .find(|m| m.name.as_ref() == "install")
            .expect("install method should exist");
        assert!(
            matches!(&install_method.params[0].r#type, AbiMethodValueType::Named(n) if n.as_ref() == "Metadata"),
            "Metadata type should appear as Named placeholder"
        );
    }

    #[test]
    fn contract_with_lifetime_generic_fails() {
        let module_with_lifetime: ItemMod = parse_quote! {
            pub mod lifetime_test {
                use genie::{view};
                use genie::Result;

                pub struct LifetimeTest;

                impl LifetimeTest {
                    #[view]
                    pub fn bad_method(data: Foo<'a>) -> Result<()> {
                        Ok(())
                    }
                }
            }
        };

        let info = extract_component_info(&module_with_lifetime)
            .expect("Failed to extract component info with lifetime");
        let result = AbiGenerator::new(&info).generate();

        assert!(result.is_err());
        let error = result.expect_err("Expected error for lifetime-only generic in contract");
        assert!(
            error
                .to_string()
                .contains("Lifetimes and const generics are not supported")
        );
    }

    #[test]
    fn test_abi_generation_result_unwrapping() {
        use crate::abi_generation::{TypeCollector, extract_return_type};
        use syn::ReturnType;

        let struct_map: HashMap<String, syn::ItemStruct> = HashMap::new();
        let enum_map: HashMap<String, syn::ItemEnum> = HashMap::new();
        let component_types = HashSet::new();

        // Test that Result<T> is correctly unwrapped to T
        let result_type: ReturnType = parse_quote! { -> Result<String> };
        let mut collector = TypeCollector::new(&struct_map, &enum_map, &[], &component_types, None)
            .expect("empty imports");
        let extracted_ty =
            extract_return_type(&result_type, "test_fn", Span::call_site(), &mut collector)
                .expect("Failed to extract Result<String>");
        assert_eq!(return_type_strings(&extracted_ty), vec!["String"]);

        // Test that Result<()> is correctly unwrapped to unit (empty vector)
        let result_unit_type: ReturnType = parse_quote! { -> Result<()> };
        let mut collector2 =
            TypeCollector::new(&struct_map, &enum_map, &[], &component_types, None)
                .expect("empty imports");
        let ty = extract_return_type(
            &result_unit_type,
            "test_fn",
            Span::call_site(),
            &mut collector2,
        )
        .expect("Failed to extract Result<()> (unit)");
        assert!(return_type_strings(&ty).is_empty());

        // Test that Result<T, E> is correctly unwrapped to T (ignoring E)
        let result_with_error: ReturnType = parse_quote! { -> Result<u64, String> };
        let mut collector3 =
            TypeCollector::new(&struct_map, &enum_map, &[], &component_types, None)
                .expect("empty imports");
        let ty2 = extract_return_type(
            &result_with_error,
            "test_fn",
            Span::call_site(),
            &mut collector3,
        )
        .expect("Failed to extract Result<u64, String>");
        assert_eq!(return_type_strings(&ty2), vec!["u64"]);

        // Test that non-Result types produce an error
        let non_result: ReturnType = parse_quote! { -> String };
        let mut collector4 =
            TypeCollector::new(&struct_map, &enum_map, &[], &component_types, None)
                .expect("empty imports");
        let non_result_extract =
            extract_return_type(&non_result, "test_fn", Span::call_site(), &mut collector4);
        assert!(non_result_extract.is_err());
        assert!(
            non_result_extract
                .expect_err("Expected error for non-Result type")
                .to_string()
                .contains("Contract methods must return Result<T>")
        );

        // Test that bare unit type produces an error
        let unit_type: ReturnType = parse_quote! { -> () };
        let mut collector5 =
            TypeCollector::new(&struct_map, &enum_map, &[], &component_types, None)
                .expect("empty imports");
        let unit_result =
            extract_return_type(&unit_type, "test_fn", Span::call_site(), &mut collector5);
        assert!(unit_result.is_err());
        assert!(
            unit_result
                .expect_err("Expected error for bare () type")
                .to_string()
                .contains("Contract methods must return Result<T>")
        );

        // Test that Result<()> is valid and returns empty array
        let result_unit: ReturnType = parse_quote! { -> Result<()> };
        let mut collector6 =
            TypeCollector::new(&struct_map, &enum_map, &[], &component_types, None)
                .expect("empty imports");
        let ty3 = extract_return_type(&result_unit, "test_fn", Span::call_site(), &mut collector6)
            .expect("Failed to extract Result<()> (duplicate)");
        assert!(return_type_strings(&ty3).is_empty());

        // Test that Result with tuple is correctly unwrapped
        let result_tuple: ReturnType = parse_quote! { -> Result<(u32, String, bool)> };
        let mut collector7 =
            TypeCollector::new(&struct_map, &enum_map, &[], &component_types, None)
                .expect("empty imports");
        let ty4 = extract_return_type(&result_tuple, "test_fn", Span::call_site(), &mut collector7)
            .expect("Failed to extract Result<(u32, String, bool)>");
        assert_eq!(return_type_strings(&ty4), vec!["u32", "String", "bool"]);

        // Test that methods with no return type (default) produce an error
        let default_return: ReturnType = ReturnType::Default;
        let mut collector8 =
            TypeCollector::new(&struct_map, &enum_map, &[], &component_types, None)
                .expect("empty imports");
        let default_result = extract_return_type(
            &default_return,
            "test_fn",
            Span::call_site(),
            &mut collector8,
        );
        assert!(default_result.is_err());
        assert!(
            default_result
                .expect_err("Expected error for default return type")
                .to_string()
                .contains("Contract methods must have an explicit return type")
        );
    }

    #[test]
    fn test_random_contract_abi_generation() {
        use rand::SeedableRng;
        use rand::rngs::StdRng;

        let seed = std::env::var("TEST_SEED")
            .ok()
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or_else(|| {
                use std::time::{SystemTime, UNIX_EPOCH};
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .expect("Failed to get system time")
                    .as_secs()
            });

        println!("=== TEST SEED: {seed} ===");
        let mut rng = StdRng::seed_from_u64(seed);

        let (contract_code, expected_methods) = generate_random_contract(&mut rng);

        let module: ItemMod = syn::parse_str(&contract_code).unwrap_or_else(|e| {
            panic!("SEED: {seed}\nFailed to parse generated contract: {e}\n\n=== GENERATED CONTRACT ===\n{contract_code}")
        });

        let info = extract_component_info(&module).unwrap_or_else(|e| {
            panic!(
                "SEED: {seed}\nFailed to extract component info:\n{e}\nContract:\n{contract_code}"
            )
        });

        let abi = AbiGenerator::new(&info)
            .with_installation_context(InstallationContext {
                has_installation_request: true,
                contract_role_type: Some("ComponentTypeIndex"),
                root_installation_return_type: Some("InstallationData"),
            })
            .generate()
            .unwrap_or_else(|e| {
                panic!(
                    "SEED: {seed}\nFailed to generate ABI methods:\n{e}\nContract:\n{contract_code}"
                )
            });
        let methods = abi.methods;

        assert_eq!(
            methods.len(),
            expected_methods.len(),
            "SEED: {}\nExpected {} methods, got {}. Contract:\n{}",
            seed,
            expected_methods.len(),
            methods.len(),
            contract_code
        );

        for expected in &expected_methods {
            let abi_method = methods
                .iter()
                .find(|m| m.name == expected.name.as_str())
                .unwrap_or_else(|| {
                    panic!(
                        "SEED: {}\nMethod '{}' not found in ABI. Contract:\n{}",
                        seed, expected.name, contract_code
                    )
                });

            assert!(
                abi_method.access_modifier == expected.access_modifier,
                "SEED: {}\nMethod '{}': expected access_modifier '{:?}', got '{:?}'. Contract:\n{}",
                seed,
                expected.name,
                expected.access_modifier,
                abi_method.access_modifier,
                contract_code
            );

            assert_eq!(
                abi_method.is_async, expected.is_async,
                "SEED: {}\nMethod '{}': expected is_async={}, got {}. Contract:\n{}",
                seed, expected.name, expected.is_async, abi_method.is_async, contract_code
            );

            assert_eq!(
                abi_method.params.len(),
                expected.params.len(),
                "SEED: {}\nMethod '{}': expected {} params, got {}. Contract:\n{}",
                seed,
                expected.name,
                expected.params.len(),
                abi_method.params.len(),
                contract_code
            );

            for (i, (expected_param, abi_param)) in expected
                .params
                .iter()
                .zip(abi_method.params.iter())
                .enumerate()
            {
                assert!(
                    abi_param.name == expected_param.name.as_str(),
                    "SEED: {}\nMethod '{}' param {}: expected name '{}', got '{:?}'. Contract:\n{}",
                    seed,
                    expected.name,
                    i,
                    expected_param.name,
                    abi_param.name,
                    contract_code
                );
                let actual_type = abi_method_type_to_string(&abi_param.r#type);
                assert_eq!(
                    actual_type, expected_param.r#type,
                    "SEED: {}\nMethod '{}' param '{}': expected type '{}', got '{actual_type}'. Contract:\n{}",
                    seed, expected.name, expected_param.name, expected_param.r#type, contract_code
                );
            }

            let actual_returns = return_type_strings(&abi_method.returns);
            assert_eq!(
                actual_returns, expected.returns,
                "SEED: {}\nMethod '{}': expected return types {:?}, got {:?}. Contract:\n{}",
                seed, expected.name, expected.returns, actual_returns, contract_code
            );
        }

        println!("=== TEST PASSED WITH SEED: {seed} ===");
    }

    #[derive(Debug, Clone)]
    struct ExpectedMethod {
        name: String,
        access_modifier: AccessModifier,
        is_async: bool,
        params: Vec<ExpectedParam>,
        returns: Vec<String>,
    }

    #[derive(Debug, Clone)]
    struct ExpectedParam {
        name: String,
        r#type: String,
    }

    fn generate_random_contract(rng: &mut impl Rng) -> (String, Vec<ExpectedMethod>) {
        let method_count = rng.random_range(RANDOM_TEST_MIN_METHODS..=RANDOM_TEST_MAX_METHODS);
        let mut expected_methods = Vec::new();
        let mut struct_names = Vec::new();
        let mut method_impls = Vec::new();
        let mut used_method_names = HashSet::new();

        let installation_request_method = ExpectedMethod {
            name: "installation_request".to_string(),
            access_modifier: AccessModifier::RuntimeOnly,
            is_async: true,
            params: vec![ExpectedParam {
                name: "role".to_string(),
                r#type: "ComponentTypeIndex".to_string(),
            }],
            returns: vec!["InstallationData".to_string()],
        };
        used_method_names.insert(installation_request_method.name.clone());
        expected_methods.push(installation_request_method);

        let deploy_method = generate_deploy_method(rng, &mut struct_names);
        used_method_names.insert(deploy_method.0.name.clone());
        expected_methods.push(deploy_method.0);
        method_impls.push(deploy_method.1);

        for _ in 0..method_count {
            let (expected, method_code) =
                generate_random_method(rng, &mut struct_names, &mut used_method_names);
            used_method_names.insert(expected.name.clone());
            expected_methods.push(expected);
            method_impls.push(method_code);
        }

        let struct_definitions: String =
            struct_names.iter().fold(String::new(), |mut acc, name| {
                use std::fmt::Write as _;
                let _ = writeln!(acc, "        pub struct {name} {{}}");
                acc
            });

        let contract = format!(
            r#"pub mod random_contract {{
    use genie::{{deploy, installation_request, owner, private, public, view}};
    use genie::Result;

    pub struct RandomContract;

{}
    pub enum ComponentTypeIndex {{
        Root,
    }}
    pub struct InstallationData {{}}

    impl RandomContract {{
        #[installation_request]
        pub async fn installation_request(
            &mut self,
            _component_type: ComponentTypeIndex,
        ) -> Result<InstallationData> {{
            Ok(InstallationData {{}})
        }}

{}
    }}
}}"#,
            struct_definitions,
            method_impls.join("\n")
        );

        (contract, expected_methods)
    }

    fn generate_deploy_method(
        rng: &mut impl Rng,
        struct_names: &mut Vec<String>,
    ) -> (ExpectedMethod, String) {
        let param_count =
            rng.random_range(RANDOM_TEST_MIN_DEPLOY_PARAMS..=RANDOM_TEST_MAX_DEPLOY_PARAMS);
        let mut params = Vec::new();
        let mut param_defs = Vec::new();

        for i in 0..param_count {
            let param_name = format!("param_{i}");
            let param_type = generate_random_type(rng, struct_names);
            params.push(ExpectedParam {
                name: param_name.clone(),
                r#type: param_type.clone(),
            });
            param_defs.push(format!("{param_name}: {param_type}"));
        }

        let is_async = rng.random_bool(RANDOM_TEST_ASYNC_PROBABILITY);
        let async_keyword = if is_async { "async " } else { "" };

        let method_code = format!(
            "        #[deploy]\n        pub {}fn deploy({}) -> Result<Self> {{\n            Ok(Self)\n        }}",
            async_keyword,
            param_defs.join(", ")
        );

        let expected = ExpectedMethod {
            name: "deploy".to_string(),
            access_modifier: AccessModifier::RuntimeOnly,
            is_async,
            params,
            returns: vec![],
        };

        (expected, method_code)
    }

    fn generate_random_method(
        rng: &mut impl Rng,
        struct_names: &mut Vec<String>,
        used_method_names: &mut HashSet<String>,
    ) -> (ExpectedMethod, String) {
        let visibilities = ["view", "private", "public", "owner"];
        let visibility = visibilities[rng.random_range(0..visibilities.len())];

        let method_name = loop {
            let name = format!(
                "method_{}",
                rng.random_range(0..RANDOM_TEST_METHOD_NAME_RANGE)
            );
            if !used_method_names.contains(&name) {
                break name;
            }
        };

        let param_count =
            rng.random_range(RANDOM_TEST_MIN_METHOD_PARAMS..=RANDOM_TEST_MAX_METHOD_PARAMS);
        let mut params = Vec::new();
        let mut param_defs = Vec::new();

        for i in 0..param_count {
            let param_name = format!("arg_{i}");
            let param_type = generate_random_type(rng, struct_names);
            params.push(ExpectedParam {
                name: param_name.clone(),
                r#type: param_type.clone(),
            });
            param_defs.push(format!("{param_name}: {param_type}"));
        }

        let return_count =
            rng.random_range(RANDOM_TEST_MIN_RETURN_COUNT..=RANDOM_TEST_MAX_RETURN_COUNT);
        let mut return_types = Vec::new();

        for _ in 0..return_count {
            return_types.push(generate_random_type(rng, struct_names));
        }

        let return_type_str = if return_types.is_empty() {
            "()".to_string()
        } else if return_types.len() == 1 {
            return_types[0].clone()
        } else {
            format!("({})", return_types.join(", "))
        };

        let is_async = rng.random_bool(RANDOM_TEST_ASYNC_PROBABILITY);
        let async_keyword = if is_async { "async " } else { "" };

        let method_code = format!(
            "        #[{}]\n        pub {}fn {}({}) -> Result<{}> {{\n            Ok({})\n        }}",
            visibility,
            async_keyword,
            method_name,
            param_defs.join(", "),
            return_type_str,
            if return_types.is_empty() {
                "()".to_string()
            } else if return_types.len() == 1 {
                "Default::default()".to_string()
            } else {
                format!(
                    "({})",
                    vec!["Default::default()"; return_types.len()].join(", ")
                )
            }
        );

        let access_modifier = match visibility {
            "view" => AccessModifier::View,
            "private" => AccessModifier::Private,
            "public" => AccessModifier::Public,
            "owner" => AccessModifier::Owner,
            _ => panic!("Unsupported visibility: {visibility}"),
        };

        let expected = ExpectedMethod {
            name: method_name,
            access_modifier,
            is_async,
            params,
            returns: return_types,
        };

        (expected, method_code)
    }

    fn generate_random_type(rng: &mut impl Rng, struct_names: &mut Vec<String>) -> String {
        let primitives = [
            "u8", "u16", "u32", "u64", "u128", "i8", "i16", "i32", "i64", "i128", "bool", "String",
        ];

        let wrapper_depth =
            rng.random_range(RANDOM_TEST_MIN_WRAPPER_DEPTH..=RANDOM_TEST_MAX_WRAPPER_DEPTH);

        let base_type = if rng.random_bool(RANDOM_TEST_PRIMITIVE_TYPE_PROBABILITY) {
            primitives[rng.random_range(0..primitives.len())].to_string()
        } else {
            let struct_name = format!(
                "RandomStruct{}",
                rng.random_range(0..RANDOM_TEST_STRUCT_NAME_RANGE)
            );
            if !struct_names.contains(&struct_name) {
                struct_names.push(struct_name.clone());
            }
            struct_name
        };

        let mut result = base_type;

        for _ in 0..wrapper_depth {
            match rng.random_range(0..RANDOM_TEST_WRAPPER_TYPE_COUNT) {
                0 => result = format!("Vec<{result}>"),
                1 => result = format!("Option<{result}>"),
                _ => {
                    let inner2 = if rng.random_bool(RANDOM_TEST_TUPLE_PRIMITIVE_PROBABILITY) {
                        primitives[rng.random_range(0..primitives.len())].to_string()
                    } else {
                        "u64".to_string()
                    };
                    result = format!("Vec<({result}, {inner2})>");
                }
            }
        }

        result
    }

    /// Test ABI generation with gas configuration - min only
    #[test]
    fn test_abi_gas_config_min_only() {
        let module: ItemMod = parse_quote! {
            pub mod gas_test {
                use genie::{view, Result};

                pub struct GasTest;

                impl GasTest {
                    #[view(min_gas=100)]
                    pub fn method_with_min_gas() -> Result<String> {
                        Ok("test".to_string())
                    }
                }
            }
        };

        let info = extract_component_info(&module).expect("Failed to extract component info");
        let abi = AbiGenerator::new(&info)
            .generate()
            .expect("Failed to generate ABI methods");
        let methods = abi.methods;

        match methods.as_slice() {
            [method] => {
                assert_eq!(method.name, "method_with_min_gas");
                assert_eq!(method.min_gas.map(|g| g.get()), Some(100));
                assert_eq!(method.max_gas, None);
            }
            other => panic!("Expected exactly one ABI method, got {other:?}"),
        }
    }

    /// Test ABI generation with gas configuration - max only
    #[test]
    fn test_abi_gas_config_max_only() {
        let module: ItemMod = parse_quote! {
            pub mod gas_test {
                use genie::{view, Result};

                pub struct GasTest;

                impl GasTest {
                    #[view(max_gas=1000)]
                    pub fn method_with_max_gas() -> Result<String> {
                        Ok("test".to_string())
                    }
                }
            }
        };

        let info = extract_component_info(&module).expect("Failed to extract component info");
        let abi = AbiGenerator::new(&info)
            .generate()
            .expect("Failed to generate ABI methods");
        let methods = abi.methods;

        match methods.as_slice() {
            [method] => {
                assert_eq!(method.name, "method_with_max_gas");
                assert_eq!(method.min_gas, None);
                assert_eq!(method.max_gas.map(|g| g.get()), Some(1000));
            }
            other => panic!("Expected exactly one ABI method, got {other:?}"),
        }
    }

    /// Test ABI generation with gas configuration - both min and max
    #[test]
    fn test_abi_gas_config_both() {
        let module: ItemMod = parse_quote! {
            pub mod gas_test {
                use genie::{view, Result};

                pub struct GasTest;

                impl GasTest {
                    #[view(min_gas=100, max_gas=1000)]
                    pub fn method_with_gas_range() -> Result<String> {
                        Ok("test".to_string())
                    }
                }
            }
        };

        let info = extract_component_info(&module).expect("Failed to extract component info");
        let abi = AbiGenerator::new(&info)
            .generate()
            .expect("Failed to generate ABI methods");
        let methods = abi.methods;

        assert_eq!(methods.len(), 1);
        let method = &methods[0];
        assert_eq!(method.name, "method_with_gas_range");
        assert_eq!(method.min_gas.map(|g| g.get()), Some(100));
        assert_eq!(method.max_gas.map(|g| g.get()), Some(1000));
    }

    /// Test ABI generation with no gas configuration
    #[test]
    fn test_abi_gas_config_none() {
        let module: ItemMod = parse_quote! {
            pub mod gas_test {
                use genie::{view, Result};

                pub struct GasTest;

                impl GasTest {
                    #[view]
                    pub fn method_without_gas() -> Result<String> {
                        Ok("test".to_string())
                    }
                }
            }
        };

        let info = extract_component_info(&module).expect("Failed to extract component info");
        let abi = AbiGenerator::new(&info)
            .generate()
            .expect("Failed to generate ABI methods");
        let methods = abi.methods;

        assert_eq!(methods.len(), 1);
        let method = &methods[0];
        assert_eq!(method.name, "method_without_gas");
        assert_eq!(method.min_gas, None);
        assert_eq!(method.max_gas, None);
    }

    /// Test installation_request has None for gas config
    #[test]
    fn test_installation_request_gas_none() {
        let module: ItemMod = parse_quote! {
            pub mod root {
                use genie::{deploy, Result};

                pub struct MyRoot;

                impl MyRoot {
                    #[deploy]
                    pub async fn deploy() -> Result<Self> {
                        Ok(Self)
                    }
                }
            }
        };

        let info = extract_component_info(&module).expect("Failed to extract component info");
        let abi = AbiGenerator::new(&info)
            .with_installation_context(InstallationContext {
                has_installation_request: true,
                ..Default::default()
            })
            .generate()
            .expect("Failed to generate ABI methods");
        let methods = abi.methods;

        let installation_request = methods
            .iter()
            .find(|m| m.name == "installation_request")
            .expect("installation_request not found");

        assert_eq!(installation_request.min_gas, None);
        assert_eq!(installation_request.max_gas, None);
    }

    /// Test JSON serialization includes gas fields
    #[test]
    fn test_abi_json_serialization_with_gas() {
        use gen_contract_metadata::abi::abi_v1::AbiContract;

        let module: ItemMod = parse_quote! {
            pub mod gas_test {
                use genie::{view, public, Result};

                pub struct GasTest;

                impl GasTest {
                    #[view(min_gas=100, max_gas=1000)]
                    pub fn method_with_gas() -> Result<String> {
                        Ok("test".to_string())
                    }

                    #[public]
                    pub fn method_without_gas() -> Result<u64> {
                        Ok(42)
                    }
                }
            }
        };

        let info = extract_component_info(&module).expect("Failed to extract component info");
        let abi = AbiGenerator::new(&info)
            .generate()
            .expect("Failed to generate ABI methods");

        let contract = AbiContract::builder()
            .contract_name("test_contract".into())
            .encoding(gen_contract_metadata::abi::abi_v1::AbiEncoding::Borsh)
            .module_name("gas_test".into())
            .component_type_index(1.into())
            .methods(abi.methods)
            .types(abi.types)
            .build();

        let json = serde_json::to_string(&contract).expect("Failed to serialize to JSON");

        assert!(json.contains("method_with_gas"));
        assert!(json.contains("method_without_gas"));
        // Gas values should be serialized as strings (to support u128 in JSON)
        assert!(json.contains("\"min_gas\":\"100\""));
        assert!(json.contains("\"max_gas\":\"1000\""));
    }

    #[test]
    fn generate_abi_collects_type_definitions() {
        let module: ItemMod = parse_quote! {
            pub mod type_test {
                use genie::{public, Result};

                /// Stored player data
                pub struct Player {
                    /// Unique identifier
                    id: u64,
                    tag: Item,
                }

                pub struct Item(u8);

                pub struct TypeComponent;

                impl TypeComponent {
                    #[public]
                    pub fn register(player: Player) -> Result<()> {
                        let _ = player.id;
                        Ok(())
                    }
                }
            }
        };

        let info = extract_component_info(&module).expect("Failed to extract component info");

        let abi = AbiGenerator::new(&info)
            .generate()
            .expect("Failed to generate ABI methods");

        assert_eq!(abi.types.len(), 2);
        let player = abi
            .types
            .iter()
            .find(|def| def.name == "Player")
            .expect("Player definition missing");
        match &player.def {
            AbiValueType::Struct(def) => {
                assert_eq!(def.fields.len(), 2);
                assert_eq!(def.fields[0].docs, vec!["Unique identifier".to_string()]);
            }
            other => panic!("expected struct definition, got {other:?}"),
        }
        assert!(
            abi.types
                .iter()
                .any(|def| matches!(def.def, AbiValueType::Tuple(_)) && def.name == "Item"),
            "Item tuple struct definition missing"
        );
    }

    #[test]
    fn generate_abi_collects_system_imports() {
        let module: ItemMod = parse_quote! {
            pub mod system_type_test {
                use genie::{public, Result};
                use genie::GvmComponentId;

                pub struct Payload {
                    target: GvmComponentId,
                }

                pub struct TypeComponent;

                impl TypeComponent {
                    #[public]
                    pub fn invoke(payload: Payload) -> Result<()> {
                        let _ = payload.target;
                        Ok(())
                    }
                }
            }
        };

        let info = extract_component_info(&module).expect("Failed to extract component info");
        let abi = AbiGenerator::new(&info)
            .generate()
            .expect("Failed to generate ABI methods");

        assert_eq!(abi.types.len(), 2);
        let payload_def = abi
            .types
            .iter()
            .find(|def| def.name == "Payload")
            .expect("payload type missing");
        match &payload_def.def {
            AbiValueType::Struct(struct_def) => {
                assert_type_definition_string(&struct_def.fields[0].r#type, "GvmComponentId");
            }
            other => panic!("expected struct definition, got {other:?}"),
        }

        let import_def = abi
            .types
            .iter()
            .find(|def| def.name == "GvmComponentId")
            .expect("system import missing");
        match &import_def.def {
            AbiValueType::Imported(imported) => {
                assert_eq!(imported.path, "genie::GvmComponentId");
            }
            other => panic!("expected imported definition, got {other:?}"),
        }
    }

    #[test]
    fn system_type_matching_accepts_fully_qualified_paths() {
        let module: ItemMod = parse_quote! {
            pub mod fq_system_type_test {
                use genie::{public, Result};

                pub struct Payload {
                    target: genie::GvmComponentId,
                }

                pub struct TypeComponent;

                impl TypeComponent {
                    #[public]
                    pub fn invoke(payload: Payload) -> Result<()> {
                        let _ = payload.target;
                        Ok(())
                    }
                }
            }
        };

        let info = extract_component_info(&module).expect("Failed to extract component info");
        let abi = AbiGenerator::new(&info)
            .generate()
            .expect("Failed to generate ABI methods");

        let import_def = abi
            .types
            .iter()
            .find(|def| def.name == "GvmComponentId")
            .expect("system import missing");
        match &import_def.def {
            AbiValueType::Imported(imported) => {
                assert_eq!(imported.path, "genie::GvmComponentId");
            }
            other => panic!("expected imported definition, got {other:?}"),
        }
    }

    #[test]
    fn system_type_names_can_be_locally_shadowed() {
        let module: ItemMod = parse_quote! {
            pub mod shadowing_system_type_test {
                use genie::{public, Result};

                mod local_types {
                    pub struct CallerIdentity {
                        pub data: u64,
                    }
                }

                use local_types::CallerIdentity;

                pub struct Payload {
                    local: CallerIdentity,
                }

                pub struct TypeComponent;

                impl TypeComponent {
                    #[public]
                    pub fn invoke(payload: Payload) -> Result<()> {
                        let _ = payload.local.data;
                        Ok(())
                    }
                }
            }
        };

        let info = extract_component_info(&module).expect("Failed to extract component info");

        // CallerIdentity is a local type that shadows a system type. It is not
        // defined directly in the component module, so it cannot be resolved locally.
        // The ABI generator tolerates this as a Named placeholder.
        let output = AbiGenerator::new(&info)
            .generate()
            .expect("local type shadowing system name should produce Named placeholder");

        let payload_def = output
            .types
            .iter()
            .find(|t| t.name.as_ref() == "Payload")
            .expect("Payload type should be in ABI");
        if let AbiValueType::Struct(s) = &payload_def.def {
            assert!(
                matches!(&s.fields[0].r#type, AbiValueType::Named(n) if n.as_ref() == "CallerIdentity"),
                "CallerIdentity should appear as Named placeholder, not system type"
            );
        } else {
            panic!("Payload should be a struct");
        }
    }

    #[test]
    fn test_abi_json_serialization_includes_types() {
        use gen_contract_metadata::abi::abi_v1::AbiContract;

        let module: ItemMod = parse_quote! {
            pub mod type_json {
                use genie::{public, Result};

                pub struct Payload {
                    data: String,
                }

                pub struct Wrapper;

                impl Wrapper {
                    #[public]
                    pub fn submit(payload: Payload) -> Result<()> {
                        let _ = payload.data;
                        Ok(())
                    }
                }
            }
        };

        let info = extract_component_info(&module).expect("Failed to extract component info");
        let abi = AbiGenerator::new(&info)
            .generate()
            .expect("Failed to generate ABI methods");

        let contract = AbiContract::builder()
            .contract_name("test".into())
            .encoding(gen_contract_metadata::abi::abi_v1::AbiEncoding::Borsh)
            .module_name("type_json".into())
            .component_type_index(0.into())
            .methods(abi.methods)
            .types(abi.types)
            .build();

        let json = serde_json::to_value(contract).expect("Failed to serialize to JSON");
        let types = json
            .get("types")
            .and_then(|v| v.as_array())
            .expect("types array should exist");
        match types.as_slice() {
            [ty] => {
                assert_eq!(
                    ty.get("name"),
                    Some(&serde_json::Value::String("Payload".into()))
                );
            }
            other => panic!("Expected exactly one serialized type, got {other:?}"),
        }
    }

    #[test]
    fn test_abi_json_serialization_skips_empty_types() {
        use gen_contract_metadata::abi::abi_v1::AbiContract;

        let module: ItemMod = parse_quote! {
            pub mod empty_types {
                use genie::{public, Result};

                pub struct EmptyComponent;

                impl EmptyComponent {
                    #[public]
                    pub fn ping(value: u64) -> Result<()> {
                        let _ = value;
                        Ok(())
                    }
                }
            }
        };

        let info = extract_component_info(&module).expect("Failed to extract component info");
        let abi = AbiGenerator::new(&info)
            .generate()
            .expect("Failed to generate ABI methods");

        assert!(abi.types.is_empty(), "no custom types expected");

        let contract = AbiContract::builder()
            .contract_name("test".into())
            .encoding(gen_contract_metadata::abi::abi_v1::AbiEncoding::Borsh)
            .module_name("empty_types".into())
            .component_type_index(0.into())
            .methods(abi.methods)
            .types(abi.types)
            .build();

        let json = serde_json::to_value(contract).expect("Failed to serialize contract");
        assert_eq!(
            json.get("types"),
            Some(&serde_json::json!([])),
            "types key should serialize as an empty array when there are no custom types"
        );
    }

    #[test]
    fn struct_with_generics_used_in_entry_is_rejected() {
        let module: ItemMod = parse_quote! {
            pub mod generic_usage {
                use genie::{public, Result};

                pub struct Wrapper<T> {
                    inner: T,
                }

                pub struct GenericComponent;

                impl GenericComponent {
                    #[public]
                    pub fn process(wrapper: Wrapper<u64>) -> Result<()> {
                        let _ = wrapper.inner;
                        Ok(())
                    }
                }
            }
        };

        let info = extract_component_info(&module).expect("Failed to extract component info");

        let abi = AbiGenerator::new(&info)
            .generate()
            .expect_err("structs with generics used in entry points should be rejected");

        let err_msg = abi.to_string();
        assert!(
            err_msg.contains("Wrapper"),
            "error should mention the offending struct, got: {err_msg}"
        );
        assert!(
            err_msg.contains("process"),
            "error should mention the exposed function using the type, got: {err_msg}"
        );
    }

    #[test]
    fn struct_with_generics_not_exposed_is_allowed() {
        let module: ItemMod = parse_quote! {
            pub mod generic_usage_ok {
                use genie::{public, Result};

                pub struct Wrapper<T> {
                    inner: T,
                }

                pub struct GenericComponent;

                impl GenericComponent {
                    fn helper(wrapper: Wrapper<u64>) -> Result<()> {
                        let _ = wrapper.inner;
                        Ok(())
                    }

                    #[public]
                    pub fn process(value: u64) -> Result<()> {
                        let wrapper = Wrapper { inner: value };
                        Self::helper(wrapper)
                    }
                }
            }
        };

        let info = extract_component_info(&module).expect("Failed to extract component info");

        let abi = AbiGenerator::new(&info)
            .generate()
            .expect("Struct with generics unused in ABI should be allowed");

        match abi.methods.as_slice() {
            [method] => assert_eq!(method.name, "process"),
            other => panic!("Expected exactly one ABI method, got {other:?}"),
        }
    }

    #[test]
    fn importing_types_outside_component_module_produces_named_placeholder() {
        let module: ItemMod = parse_quote! {
            pub mod import_rejection {
                use genie::{public, Result};

                mod helpers {
                    pub struct External {
                        pub value: u64,
                    }
                }

                use helpers::External;

                pub struct ImportComponent;

                impl ImportComponent {
                    #[public]
                    pub fn take_external(external: External) -> Result<()> {
                        let _ = external.value;
                        Ok(())
                    }
                }
            }
        };

        let info = extract_component_info(&module).expect("Failed to extract component info");

        // External types that cannot be resolved locally are tolerated as
        // Named placeholders. Proper resolution via DescribeAbi is a follow-up.
        let output = AbiGenerator::new(&info)
            .generate()
            .expect("External types should produce Named placeholders");

        let take_external = output
            .methods
            .iter()
            .find(|m| m.name.as_ref() == "take_external")
            .expect("method should exist");
        assert!(
            matches!(&take_external.params[0].r#type, AbiMethodValueType::Named(n) if n.as_ref() == "External"),
            "External type should appear as Named placeholder"
        );
    }

    #[test]
    fn collection_wrapper_types_are_collected() {
        let module: ItemMod = parse_quote! {
            pub mod collection_usage {
                use genie::{public, Result};

                pub struct Player {
                    pub id: u64,
                }

                pub struct CollectionComponent;

                impl CollectionComponent {
                    #[public]
                    pub fn register(players: Vec<Player>, optional: Option<Vec<Player>>) -> Result<()> {
                        let _ = (players, optional);
                        Ok(())
                    }
                }
            }
        };

        let info = extract_component_info(&module).expect("Failed to extract component info");
        let abi = AbiGenerator::new(&info)
            .generate()
            .expect("Collection wrappers should be processed");

        let mut type_kinds = HashMap::new();
        for def in &abi.types {
            type_kinds.insert(def.name.to_string(), def.def.clone());
        }

        assert!(
            matches!(type_kinds.get("Player"), Some(AbiValueType::Struct(_))),
            "Player struct definition should be captured"
        );

        // Vec and Option types are handled inline; they should not be registered as type definitions
        assert!(
            !type_kinds.contains_key("Vec<Player>"),
            "Vec<Player> should not produce a standalone type definition"
        );
        assert!(
            !type_kinds.contains_key("Option<Vec<Player>>"),
            "Option<Vec<Player>> should not produce a standalone type definition"
        );

        let register = abi
            .methods
            .iter()
            .find(|method| method.name == "register")
            .expect("register method should exist");
        assert_method_type_string(&register.params[0].r#type, "Vec<Player>");
        assert_method_type_string(&register.params[1].r#type, "Option<Vec<Player>>");
    }

    #[test]
    fn primitive_types_and_tuples_remain_inline() {
        let module: ItemMod = parse_quote! {
            pub mod primitive_only {
                use genie::{public, Result};

                pub struct PrimitiveComponent;

                impl PrimitiveComponent {
                    #[public]
                    pub fn operate(values: Vec<u64>, tuple: (bool, u32)) -> Result<()> {
                        let _ = (values, tuple);
                        Ok(())
                    }
                }
            }
        };

        let info = extract_component_info(&module).expect("Failed to extract component info");
        let abi = AbiGenerator::new(&info)
            .generate()
            .expect("Primitive-only types should be allowed");

        assert!(
            abi.types.is_empty(),
            "Primitive-only wrappers should not emit additional type definitions"
        );
    }
}
