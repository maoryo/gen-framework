use super::generator::{self, ModuleConfig};
use super::type_conversion::{
    ContractRefRegistry, IMPORTED_TYPE_PATH_PREFIX, SelfRefRegistry, generate_type_definitions,
    value_type_to_tokens, value_type_to_tokens_with_local_prefix,
};
use gen_system_types::SystemType;
use std::{collections::HashSet, env, fs, path::PathBuf};
use strum::VariantArray;

use gen_contract_metadata::abi::abi_v1::{
    AbiContract, AbiContractRefDef, AbiEncoding, AbiImportedDef, AbiMethod, AbiMethodValueType,
    AbiParam, AbiStructDef, AbiStructField, AbiTypeDefinition, AbiValueType, ComponentTypeIndex,
    PrimitiveType,
};
use gen_contract_metadata::access_modifiers::AccessModifier;
use insta::Settings;
use proc_macro2::{Span, TokenStream as TokenStream2};
use quote::{format_ident, quote};
use syn::{LitStr, Result, Type};
use trybuild::TestCases;

fn macros_crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn render_module_from_fixture(fixture_name: &str, module_name: &str) -> Result<String> {
    let abi_path = LitStr::new(
        &format!("tests/fixtures/{fixture_name}.abi.json"),
        Span::call_site(),
    );
    let module_ident = format_ident!("{module_name}");
    let module = module_config(quote!(pub mod #module_ident {}));
    let tokens =
        generator::expand_generate_component_client(abi_path, module, &macros_crate_dir())?;
    Ok(generator::render_tokens(&tokens))
}

fn render_protocol_from_manifest_fixture(fixture_name: &str, module_name: &str) -> Result<String> {
    let manifest_path = LitStr::new(
        &format!("tests/fixtures/{fixture_name}.json"),
        Span::call_site(),
    );
    let module_ident = format_ident!("{module_name}");
    let module = module_config(quote!(pub mod #module_ident {}));
    let tokens =
        generator::expand_generate_contract_client(manifest_path, module, &macros_crate_dir())?;
    Ok(generator::render_tokens(&tokens))
}

fn snapshot_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("snapshots")
}

fn with_snapshot_settings<F: FnOnce()>(f: F) {
    let mut settings = Settings::new();
    settings.set_snapshot_path(snapshot_dir());
    settings.set_prepend_module_to_snapshot(false);
    settings.bind(f);
}

fn assert_client_snapshot(name: &str, pretty: &str) {
    with_snapshot_settings(|| {
        insta::assert_snapshot!(name, pretty.trim());
    });
}

fn module_config(tokens: TokenStream2) -> ModuleConfig {
    syn::parse2::<ModuleConfig>(tokens).expect("failed to parse module config")
}

fn assert_type_tokens(tokens: TokenStream2, expected: &str) {
    let parsed_tokens: Type =
        syn::parse2(tokens).expect("failed to parse generated tokens as syn::Type");
    let parsed_expected: Type =
        syn::parse_str(expected).expect("failed to parse expected type string into syn::Type");
    assert_eq!(
        parsed_tokens, parsed_expected,
        "generated type did not match expected `{expected}`"
    );
}

#[test]
fn supports_empty_inline_module() {
    let abi_path = LitStr::new("tests/fixtures/counter.abi.json", Span::call_site());
    let module = module_config(quote!(
        pub mod counter {}
    ));
    let tokens = generator::expand_generate_component_client(abi_path, module, &macros_crate_dir())
        .expect("inline module should work");
    let pretty = generator::render_tokens(&tokens);
    assert!(pretty.contains("pub struct Counter"));
}

#[test]
fn errors_on_inline_module_with_body() {
    let abi_path = LitStr::new("tests/fixtures/counter.abi.json", Span::call_site());
    let module = module_config(quote!(
        pub mod counter {
            fn existing() {}
        }
    ));
    let err = generator::expand_generate_component_client(abi_path, module, &macros_crate_dir())
        .unwrap_err();
    assert!(err.to_string().contains("must have an empty body"));
}

#[test]
fn errors_on_non_inline_module() {
    let abi_path = LitStr::new("tests/fixtures/counter.abi.json", Span::call_site());
    let module = module_config(quote!(
        pub mod counter;
    ));
    let err = generator::expand_generate_component_client(abi_path, module, &macros_crate_dir())
        .unwrap_err();
    assert!(err.to_string().contains("requires an inline module"));
    assert!(err.to_string().contains("E0658"));
    assert!(err.to_string().contains("rust-lang/rust#54727"));
}

#[test]
fn errors_on_missing_file() {
    let abi_path = LitStr::new("does/not/exist.json", Span::call_site());
    let module = module_config(quote!(
        mod sample {}
    ));
    let err = generator::expand_generate_component_client(abi_path, module, &macros_crate_dir())
        .unwrap_err();
    assert!(err.to_string().contains("failed to read ABI file"));
}

#[test]
fn allows_lifecycle_install_with_no_params_in_abi() {
    // When installation_request returns nothing useful (Result<()>), the install method
    // has no parameters. This is valid and should succeed.
    let install_method = AbiMethod::builder()
        .name("install".into())
        .access_modifier(AccessModifier::RuntimeOnly)
        .params(Vec::new())
        .returns(Vec::new())
        .is_async(true)
        .maybe_min_gas(None)
        .maybe_max_gas(None)
        .build()
        .expect("AbiMethod::builder().build");

    let abi = AbiContract::builder()
        .contract_name("zero_param_install".into())
        .encoding(AbiEncoding::Borsh)
        .module_name("remote_component".into())
        .component_type_index(ComponentTypeIndex::new(1))
        .methods(vec![install_method])
        .types(Vec::new())
        .errors(Vec::new())
        .build();

    let contract_ref_registry = ContractRefRegistry::default();
    let self_ref_registry = SelfRefRegistry::default();
    let result = generator::generate_payload_functions(
        &abi,
        Span::call_site(),
        &contract_ref_registry,
        &self_ref_registry,
    );
    assert!(
        result.is_ok(),
        "install with no params should succeed: {result:?}"
    );
}

#[derive(Clone, Copy, Debug)]
struct FixtureCase {
    fixture_name: &'static str,
    module_name: &'static str,
    snapshot_name: &'static str,
}

const FIXTURE_CASES: [FixtureCase; 16] = [
    FixtureCase {
        fixture_name: "multi_return",
        module_name: "multi_return",
        snapshot_name: "client__multi_return",
    },
    FixtureCase {
        fixture_name: "collection_types",
        module_name: "collection_types",
        snapshot_name: "client__collection_types",
    },
    FixtureCase {
        fixture_name: "multi_param",
        module_name: "multi_param",
        snapshot_name: "client__multi_param",
    },
    FixtureCase {
        fixture_name: "complex_types",
        module_name: "complex_types",
        snapshot_name: "client__complex_types",
    },
    FixtureCase {
        fixture_name: "empty_contract_name",
        module_name: "my_module",
        snapshot_name: "client__empty_contract_name",
    },
    FixtureCase {
        fixture_name: "method_collisions",
        module_name: "collisions",
        snapshot_name: "client__method_collisions",
    },
    FixtureCase {
        fixture_name: "empty_methods",
        module_name: "empty_methods",
        snapshot_name: "client__empty_methods",
    },
    FixtureCase {
        fixture_name: "different_kinds",
        module_name: "different_kinds",
        snapshot_name: "client__different_kinds",
    },
    FixtureCase {
        fixture_name: "counter",
        module_name: "counter",
        snapshot_name: "client__counter",
    },
    FixtureCase {
        fixture_name: "user_types",
        module_name: "user_types",
        snapshot_name: "client__user_types",
    },
    FixtureCase {
        fixture_name: "imported_types",
        module_name: "imported_types",
        snapshot_name: "client__imported_types",
    },
    FixtureCase {
        fixture_name: "tuple_structs",
        module_name: "tuple_structs",
        snapshot_name: "client__tuple_structs",
    },
    FixtureCase {
        fixture_name: "tuple_structs_empty",
        module_name: "tuple_structs_empty",
        snapshot_name: "client__tuple_structs_empty",
    },
    FixtureCase {
        fixture_name: "tuple_structs_single",
        module_name: "tuple_structs_single",
        snapshot_name: "client__tuple_structs_single",
    },
    FixtureCase {
        fixture_name: "tuple_structs_triple",
        module_name: "tuple_structs_triple",
        snapshot_name: "client__tuple_structs_triple",
    },
    FixtureCase {
        fixture_name: "runtime_types",
        module_name: "runtime_types",
        snapshot_name: "client__runtime_types",
    },
];

const SNAPSHOT_EXCLUSIONS: &[&str] = &["invalid_json", "too_many_args"];

#[test]
fn generated_functions_with_many_args_allow_clippy_too_many_arguments() {
    let pretty = render_module_from_fixture("too_many_args", "too_many_args")
        .expect("fixture should render");
    assert!(
        pretty.contains("#[expect(") && pretty.contains("clippy::too_many_arguments,"),
        "expected generated module to contain a targeted expect for clippy::too_many_arguments, got:\n{pretty}"
    );
}

#[test]
fn fixture_snapshots() {
    for case in FIXTURE_CASES {
        let pretty = render_module_from_fixture(case.fixture_name, case.module_name)
            .unwrap_or_else(|err| {
                panic!(
                    "failed to render fixture `{}` with module `{}`: {err}",
                    case.fixture_name, case.module_name
                )
            });
        assert_client_snapshot(case.snapshot_name, &pretty);
    }
}

#[test]
fn manifest_fixture_snapshot_counter() {
    let pretty = render_protocol_from_manifest_fixture("protocol_counter_modules", "counter")
        .expect("manifest fixture should render");
    assert_client_snapshot("protocol__counter", &pretty);
}

#[test]
fn manifest_fixture_rejects_duplicate_component_type_indices() {
    let err = render_protocol_from_manifest_fixture(
        "protocol_duplicate_component_type_index_modules",
        "counter",
    )
    .expect_err("duplicate component_type_index values should fail");
    assert!(
        err.to_string()
            .contains("duplicate component_type_index values"),
        "unexpected error: {err}"
    );
}

#[test]
#[expect(clippy::disallowed_methods)] // Blocking operation is only used when running tests
fn all_fixtures_have_snapshot_tests() {
    let fixtures_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let abi_fixtures: HashSet<String> = fs::read_dir(&fixtures_dir)
        .expect("failed to read fixtures directory")
        .filter_map(|dir_entry| {
            let entry = dir_entry.ok()?;
            let path = entry.path();
            if !path.is_file() {
                return None;
            }
            let file_name = entry.file_name();
            let file_name_str = file_name.to_string_lossy();
            file_name_str
                .strip_suffix(".abi.json")
                .map(|stem| stem.to_string())
        })
        .collect();
    let filtered_abi_fixtures: HashSet<String> = abi_fixtures
        .into_iter()
        .filter(|name| !SNAPSHOT_EXCLUSIONS.contains(&name.as_str()))
        .collect();

    let tested_fixtures: HashSet<String> = FIXTURE_CASES
        .iter()
        .map(|case| case.fixture_name.to_string())
        .collect();

    let missing: Vec<String> = filtered_abi_fixtures
        .difference(&tested_fixtures)
        .cloned()
        .collect();
    assert!(
        missing.is_empty(),
        "Add test_fixture_snapshots coverage for fixtures: {missing:?}"
    );

    let extraneous: Vec<String> = tested_fixtures
        .difference(&filtered_abi_fixtures)
        .cloned()
        .collect();
    assert!(
        extraneous.is_empty(),
        "Remove stale test_fixture_snapshots cases referencing missing fixtures: {extraneous:?}"
    );
}

#[test]
fn preserves_module_attributes() {
    let abi_path = LitStr::new("tests/fixtures/counter.abi.json", Span::call_site());
    let module = module_config(quote!(
        #[cfg(feature = "test")]
        #[doc = "Test module"]
        pub mod counter {}
    ));
    let tokens = generator::expand_generate_component_client(abi_path, module, &macros_crate_dir())
        .expect("failed to expand generate client");
    let pretty = generator::render_tokens(&tokens);
    assert_client_snapshot("client__counter_with_attrs", &pretty);
}

#[test]
fn preserves_module_visibility() {
    let base = macros_crate_dir();
    // Test pub
    let abi_path = LitStr::new("tests/fixtures/counter.abi.json", Span::call_site());
    let module_pub = module_config(quote!(
        pub mod counter {}
    ));
    let tokens_pub =
        generator::expand_generate_component_client(abi_path.clone(), module_pub, &base)
            .expect("failed to expand generate client");
    let pretty_pub = generator::render_tokens(&tokens_pub);
    assert_client_snapshot("client__counter__pub", &pretty_pub);

    // Test pub(crate)
    let module_pub_crate = module_config(quote!(
        pub(crate) mod counter {}
    ));
    let tokens_pub_crate =
        generator::expand_generate_component_client(abi_path.clone(), module_pub_crate, &base)
            .expect("failed to expand generate client");
    let pretty_pub_crate = generator::render_tokens(&tokens_pub_crate);
    assert_client_snapshot("client__counter__pub_crate", &pretty_pub_crate);

    // Test private (no pub)
    let module_private = module_config(quote!(
        mod counter {}
    ));
    let tokens_private =
        generator::expand_generate_component_client(abi_path, module_private, &base)
            .expect("failed to expand generate client");
    let pretty_private = generator::render_tokens(&tokens_private);
    assert_client_snapshot("client__counter__private", &pretty_private);
}

#[test]
fn errors_on_invalid_json() {
    let abi_path = LitStr::new("tests/fixtures/invalid_json.abi.json", Span::call_site());
    let module = module_config(quote!(
        mod invalid {}
    ));
    let err = generator::expand_generate_component_client(abi_path, module, &macros_crate_dir())
        .expect_err("should error on invalid JSON");
    assert!(err.to_string().contains("failed to parse ABI JSON"));
}

#[test]
fn errors_on_whitespace_only_name() {
    let mut used = HashSet::new();
    let contract_ref_registry = ContractRefRegistry::default();
    let self_ref_registry = SelfRefRegistry::default();
    let mut method = sample_method();
    method.name = "   ".into();
    let err = generator::generate_payload_function(
        &method,
        &mut used,
        Span::call_site(),
        &contract_ref_registry,
        &self_ref_registry,
    )
    .expect_err("should error on whitespace-only name");
    assert!(err.to_string().contains("missing a name"));
}

#[test]
fn errors_on_leading_whitespace_in_method_name() {
    let mut used = HashSet::new();
    let contract_ref_registry = ContractRefRegistry::default();
    let self_ref_registry = SelfRefRegistry::default();
    let mut method = sample_method();
    method.name = " get".into();
    let err = generator::generate_payload_function(
        &method,
        &mut used,
        Span::call_site(),
        &contract_ref_registry,
        &self_ref_registry,
    )
    .expect_err("should error on leading whitespace in method name");
    assert!(
        err.to_string().contains("leading") || err.to_string().contains("whitespace"),
        "unexpected error message: {err}"
    );
}

#[test]
fn errors_on_trailing_whitespace_in_method_name() {
    let mut used = HashSet::new();
    let contract_ref_registry = ContractRefRegistry::default();
    let self_ref_registry = SelfRefRegistry::default();
    let mut method = sample_method();
    method.name = "get ".into();
    let err = generator::generate_payload_function(
        &method,
        &mut used,
        Span::call_site(),
        &contract_ref_registry,
        &self_ref_registry,
    )
    .expect_err("should error on trailing whitespace in method name");
    assert!(
        err.to_string().contains("trailing") || err.to_string().contains("whitespace"),
        "unexpected error message: {err}"
    );
}

#[test]
fn errors_on_control_characters_in_method_name() {
    let mut used = HashSet::new();
    let contract_ref_registry = ContractRefRegistry::default();
    let self_ref_registry = SelfRefRegistry::default();
    let mut method = sample_method();
    // Embedded tab is a control character; trim does not remove it because it is not leading/trailing.
    method.name = "ge\tt".into();
    let err = generator::generate_payload_function(
        &method,
        &mut used,
        Span::call_site(),
        &contract_ref_registry,
        &self_ref_registry,
    )
    .expect_err("should error on control characters in method name");
    assert!(
        err.to_string().contains("control") || err.to_string().contains("character"),
        "unexpected error message: {err}"
    );
}

#[test]
fn errors_on_nul_byte_in_method_name() {
    let mut used = HashSet::new();
    let contract_ref_registry = ContractRefRegistry::default();
    let self_ref_registry = SelfRefRegistry::default();
    let mut method = sample_method();
    method.name = "get\0x".into();
    let err = generator::generate_payload_function(
        &method,
        &mut used,
        Span::call_site(),
        &contract_ref_registry,
        &self_ref_registry,
    )
    .expect_err("should error on NUL byte in method name");
    assert!(
        err.to_string().contains("NUL") || err.to_string().contains("null"),
        "unexpected error message: {err}"
    );
}

#[test]
fn generate_function_uses_registry_aware_return_types() {
    let mut used = HashSet::new();
    let mut contract_ref_registry = ContractRefRegistry::default();
    contract_ref_registry.register(
        "Alpha",
        &AbiContractRefDef::implementation("token-mock", Some("0x01::2".to_string())),
    );
    let self_ref_registry = SelfRefRegistry::default();
    let method = AbiMethod::builder()
        .name("alpha".into())
        .access_modifier(AccessModifier::Public)
        .params(vec![])
        .returns(vec![AbiParam::new(
            "result",
            AbiMethodValueType::named("Alpha"),
        )])
        .is_async(false)
        .build()
        .expect("valid method");

    let tokens = generator::generate_payload_function(
        &method,
        &mut used,
        Span::call_site(),
        &contract_ref_registry,
        &self_ref_registry,
    )
    .expect("function should render");
    let pretty = generator::render_tokens(&tokens);

    assert!(
        pretty.contains("TypedActivationPayload<token_mock::Alpha>"),
        "expected registry-aware return type, got:\n{pretty}"
    );
}

fn sanitized(name: &str) -> String {
    let mut taken = HashSet::new();
    generator::sanitize_ident(name, "fallback", &mut taken)
}

fn sanitized_with_taken(name: &str, taken: &mut HashSet<String>) -> String {
    generator::sanitize_ident(name, "fallback", taken)
}

fn sample_method() -> AbiMethod {
    AbiMethod::builder()
        .name("foo".into())
        .access_modifier(AccessModifier::View)
        .params(vec![])
        .returns(vec![])
        .is_async(false)
        .build()
        .expect("valid method")
}

#[test]
fn is_view_method() {
    // View method
    let method_view = AbiMethod::builder()
        .name("get".into())
        .access_modifier(AccessModifier::View)
        .params(vec![])
        .returns(vec![])
        .is_async(false)
        .build()
        .expect("valid method");
    assert!(generator::is_view_method(&method_view));

    // Public method (not view)
    let method_public = AbiMethod::builder()
        .name("set".into())
        .access_modifier(AccessModifier::Public)
        .params(vec![])
        .returns(vec![])
        .is_async(false)
        .build()
        .expect("valid method");
    assert!(!generator::is_view_method(&method_public));

    // Owner method (not view)
    let method_owner = AbiMethod::builder()
        .name("admin".into())
        .access_modifier(AccessModifier::Owner)
        .params(vec![])
        .returns(vec![])
        .is_async(false)
        .build()
        .expect("valid method");
    assert!(!generator::is_view_method(&method_owner));
}

#[test]
fn derive_struct_name() {
    let module_ident = format_ident!("my_module");

    // module_name present: prefer module_name (contract hierarchy comes from the module nesting)
    let abi_root = AbiContract::builder()
        .contract_name("fungible_token".into())
        .encoding(AbiEncoding::Borsh)
        .module_name("root".into())
        .component_type_index(ComponentTypeIndex::new(0))
        .methods(vec![])
        .types(vec![])
        .build();
    assert_eq!(
        generator::derive_struct_name(&abi_root, &module_ident),
        "Root"
    );

    // module_name present: prefer module_name (issuer)
    let abi_issuer = AbiContract::builder()
        .contract_name("fungible_token".into())
        .encoding(AbiEncoding::Borsh)
        .module_name("issuer".into())
        .component_type_index(ComponentTypeIndex::new(0))
        .methods(vec![])
        .types(vec![])
        .build();
    assert_eq!(
        generator::derive_struct_name(&abi_issuer, &module_ident),
        "Issuer"
    );

    // module_name present: prefer module_name (holder)
    let abi_holder = AbiContract::builder()
        .contract_name("fungible_token".into())
        .encoding(AbiEncoding::Borsh)
        .module_name("holder".into())
        .component_type_index(ComponentTypeIndex::new(0))
        .methods(vec![])
        .types(vec![])
        .build();
    assert_eq!(
        generator::derive_struct_name(&abi_holder, &module_ident),
        "Holder"
    );

    // Only contract_name non-empty: use contract_name
    let abi_counter = AbiContract::builder()
        .contract_name("Counter".into())
        .encoding(AbiEncoding::Borsh)
        .module_name("".into())
        .component_type_index(ComponentTypeIndex::new(0))
        .methods(vec![])
        .types(vec![])
        .build();
    assert_eq!(
        generator::derive_struct_name(&abi_counter, &module_ident),
        "Counter"
    );

    // Only module_name non-empty: use module_name
    let abi_issuer_only = AbiContract::builder()
        .contract_name("".into())
        .encoding(AbiEncoding::Borsh)
        .module_name("issuer".into())
        .component_type_index(ComponentTypeIndex::new(0))
        .methods(vec![])
        .types(vec![])
        .build();
    assert_eq!(
        generator::derive_struct_name(&abi_issuer_only, &module_ident),
        "Issuer"
    );

    // Whitespace-only contract_name with non-empty module_name: use module_name
    let abi_holder_ws = AbiContract::builder()
        .contract_name("   ".into())
        .encoding(AbiEncoding::Borsh)
        .module_name("holder".into())
        .component_type_index(ComponentTypeIndex::new(0))
        .methods(vec![])
        .types(vec![])
        .build();
    assert_eq!(
        generator::derive_struct_name(&abi_holder_ws, &module_ident),
        "Holder"
    );

    // Both empty: fallback to module_ident
    let abi_both_empty = AbiContract::builder()
        .contract_name("".into())
        .encoding(AbiEncoding::Borsh)
        .module_name("".into())
        .component_type_index(ComponentTypeIndex::new(0))
        .methods(vec![])
        .types(vec![])
        .build();
    assert_eq!(
        generator::derive_struct_name(&abi_both_empty, &module_ident),
        "MyModule"
    );

    // Both whitespace-only: fallback to module_ident
    let abi_both_ws = AbiContract::builder()
        .contract_name("   ".into())
        .encoding(AbiEncoding::Borsh)
        .module_name("   ".into())
        .component_type_index(ComponentTypeIndex::new(0))
        .methods(vec![])
        .types(vec![])
        .build();
    assert_eq!(
        generator::derive_struct_name(&abi_both_ws, &module_ident),
        "MyModule"
    );

    // Result should be UpperCamelCase (module_name preferred when present)
    let abi_some_module = AbiContract::builder()
        .contract_name("my_contract".into())
        .encoding(AbiEncoding::Borsh)
        .module_name("some_module".into())
        .component_type_index(ComponentTypeIndex::new(0))
        .methods(vec![])
        .types(vec![])
        .build();
    assert_eq!(
        generator::derive_struct_name(&abi_some_module, &module_ident),
        "SomeModule"
    );
}

#[test]
fn make_tuple() {
    // Zero items
    let empty: Vec<proc_macro2::TokenStream> = vec![];
    let result_empty = generator::make_tuple(&empty);
    assert_eq!(result_empty.to_string(), "()");

    // One item
    let one = vec![quote!(u64)];
    let result_one = generator::make_tuple(&one);
    assert_eq!(result_one.to_string(), "(u64 ,)");

    // Two items
    let two = vec![quote!(u64), quote!(bool)];
    let result_two = generator::make_tuple(&two);
    assert_eq!(result_two.to_string(), "(u64 , bool)");

    // Three items
    let three = vec![quote!(u64), quote!(bool), quote!(String)];
    let result_three = generator::make_tuple(&three);
    assert_eq!(result_three.to_string(), "(u64 , bool , String)");
}

#[test]
fn generate_return_type() {
    let span = Span::call_site();
    let method_name = "test_method";

    // Zero return values
    let returns_empty: Vec<AbiParam> = vec![];
    let result_empty = generator::generate_return_type(&returns_empty, span, method_name)
        .expect("should generate return type");
    assert_eq!(result_empty.to_string(), "()");

    // One return value
    let returns_one = vec![AbiParam::new(
        "return_0",
        AbiMethodValueType::primitive(PrimitiveType::U64),
    )];
    let result_one = generator::generate_return_type(&returns_one, span, method_name)
        .expect("should generate return type");
    assert_eq!(result_one.to_string(), "u64");

    // Multiple return values
    let returns_two = vec![
        AbiParam::new(
            "return_0",
            AbiMethodValueType::primitive(PrimitiveType::U64),
        ),
        AbiParam::new(
            "return_1",
            AbiMethodValueType::primitive(PrimitiveType::Bool),
        ),
    ];
    let result_two = generator::generate_return_type(&returns_two, span, method_name)
        .expect("should generate return type");
    assert_eq!(result_two.to_string(), "(u64 , bool)");

    // Three return values
    let returns_three = vec![
        AbiParam::new(
            "return_0",
            AbiMethodValueType::primitive(PrimitiveType::U64),
        ),
        AbiParam::new(
            "return_1",
            AbiMethodValueType::primitive(PrimitiveType::Bool),
        ),
        AbiParam::new(
            "return_2",
            AbiMethodValueType::primitive(PrimitiveType::String),
        ),
    ];
    let result_three = generator::generate_return_type(&returns_three, span, method_name)
        .expect("should generate return type");
    assert_eq!(result_three.to_string(), "(u64 , bool , String)");
}

#[test]
fn generate_arguments() {
    let span = Span::call_site();
    let method_name = "test_method";

    // Empty params
    let params_empty: Vec<AbiParam> = vec![];
    let args_empty = generator::generate_arguments(&params_empty, span, method_name)
        .expect("should generate arguments");
    assert_eq!(args_empty.len(), 0);

    // Single param
    let params_single = vec![AbiParam::new(
        "value",
        AbiMethodValueType::primitive(PrimitiveType::U64),
    )];
    let args_single = generator::generate_arguments(&params_single, span, method_name)
        .expect("should generate arguments");
    match args_single.as_slice() {
        [arg] => {
            assert_eq!(arg.ident.to_string(), "value");
            assert_eq!(arg.ty.to_string(), "u64");
        }
        other => panic!(
            "Expected exactly one generated argument, got {} args",
            other.len()
        ),
    }

    // Multiple params
    let params_multi = vec![
        AbiParam::new("to", AbiMethodValueType::primitive(PrimitiveType::String)),
        AbiParam::new("amount", AbiMethodValueType::primitive(PrimitiveType::U64)),
        AbiParam::new("memo", AbiMethodValueType::primitive(PrimitiveType::String)),
    ];
    let args_multi = generator::generate_arguments(&params_multi, span, method_name)
        .expect("should generate arguments");
    assert_eq!(args_multi.len(), 3);
    assert_eq!(args_multi[0].ident.to_string(), "to");
    assert_eq!(args_multi[1].ident.to_string(), "amount");
    assert_eq!(args_multi[2].ident.to_string(), "memo");

    // Params with name collisions
    let params_collision = vec![
        AbiParam::new("value", AbiMethodValueType::primitive(PrimitiveType::U64)),
        AbiParam::new("value", AbiMethodValueType::primitive(PrimitiveType::U64)),
    ];
    let args_collision = generator::generate_arguments(&params_collision, span, method_name)
        .expect("should generate arguments");
    assert_eq!(args_collision.len(), 2);
    assert_eq!(args_collision[0].ident.to_string(), "value");
    assert_eq!(args_collision[1].ident.to_string(), "value_1");

    // Params without names (should use arg_0, arg_1, etc.)
    let params_unnamed = vec![
        AbiParam::new("", AbiMethodValueType::primitive(PrimitiveType::U64)),
        AbiParam::new("", AbiMethodValueType::primitive(PrimitiveType::Bool)),
    ];
    let args_unnamed = generator::generate_arguments(&params_unnamed, span, method_name)
        .expect("should generate arguments");
    assert_eq!(args_unnamed.len(), 2);
    assert_eq!(args_unnamed[0].ident.to_string(), "arg_0");
    assert_eq!(args_unnamed[1].ident.to_string(), "arg_1");
}

#[test]
fn sanitize_ident() {
    // Empty names should use fallback
    assert_eq!(sanitized(""), "fallback");
    assert_eq!(sanitized("   "), "fallback");
    assert_eq!(sanitized("\t\n"), "fallback");

    // Invalid characters should be replaced with underscores
    assert_eq!(sanitized("my-method"), "my_method");
    assert_eq!(sanitized("my method"), "my_method");
    assert_eq!(sanitized("my.method"), "my_method");
    assert_eq!(sanitized("my@method"), "my_method");
    assert_eq!(sanitized("my#method"), "my_method");
    assert_eq!(sanitized("my$method"), "my_method");
    assert_eq!(sanitized("my+method"), "my_method");
    assert_eq!(sanitized("my/method"), "my_method");

    // Multiple consecutive invalid characters become multiple underscores
    assert_eq!(sanitized("my---method"), "my___method");
    assert_eq!(sanitized("my   method"), "my___method");

    // Names starting with digits should be prefixed with underscore
    assert_eq!(sanitized("123value"), "_123value");
    assert_eq!(sanitized("0abc"), "_0abc");
    assert_eq!(sanitized("9test"), "_9test");

    // Rust keywords should be suffixed with underscores via syn parsing
    assert_eq!(sanitized("self"), "self_");
    assert_eq!(sanitized("Self"), "Self_");
    assert_eq!(sanitized("crate"), "crate_");
    assert_eq!(sanitized("super"), "super_");
    assert_eq!(sanitized("type"), "type_");
    assert_eq!(sanitized("async"), "async_");

    // Valid identifiers should pass through unchanged
    assert_eq!(sanitized("valid_name"), "valid_name");
    assert_eq!(sanitized("ValidName"), "ValidName");
    assert_eq!(sanitized("valid123"), "valid123");
    assert_eq!(sanitized("_valid"), "_valid");
    assert_eq!(sanitized("valid_name_123"), "valid_name_123");

    // Edge cases: combination of issues
    assert_eq!(sanitized("self-value"), "self_value");
    assert_eq!(sanitized("123-self"), "_123_self");
    assert_eq!(sanitized("my method-name"), "my_method_name");
    assert_eq!(sanitized("self"), "self_");
    assert_eq!(sanitized("self-"), "self_");

    // Deduplicate collisions
    let mut taken = HashSet::new();
    assert_eq!(sanitized_with_taken("value", &mut taken), "value");
    assert_eq!(sanitized_with_taken("value", &mut taken), "value_1");
    assert_eq!(sanitized_with_taken("value", &mut taken), "value_2");
}

#[test]
fn generate_payload_function_errors_on_missing_name() {
    let mut used = HashSet::new();
    let contract_ref_registry = ContractRefRegistry::default();
    let self_ref_registry = SelfRefRegistry::default();
    let mut method = sample_method();
    method.name = "".into();
    let err = generator::generate_payload_function(
        &method,
        &mut used,
        Span::call_site(),
        &contract_ref_registry,
        &self_ref_registry,
    )
    .unwrap_err();
    assert!(err.to_string().contains("missing a name"));
}

#[test]
fn ui() {
    let t = TestCases::new();
    t.compile_fail("tests/ui/*.rs");
}

// =============================================================================
// Type Conversion Tests
// =============================================================================

#[test]
fn value_type_to_tokens_primitives() {
    let span = Span::call_site();

    // Test all primitive types
    let cases = [
        (PrimitiveType::Bool, "bool"),
        (PrimitiveType::String, "String"),
        (PrimitiveType::U8, "u8"),
        (PrimitiveType::U16, "u16"),
        (PrimitiveType::U32, "u32"),
        (PrimitiveType::U64, "u64"),
        (PrimitiveType::U128, "u128"),
        (PrimitiveType::I8, "i8"),
        (PrimitiveType::I16, "i16"),
        (PrimitiveType::I32, "i32"),
        (PrimitiveType::I64, "i64"),
        (PrimitiveType::I128, "i128"),
    ];

    for (primitive, expected) in cases {
        let ty = AbiMethodValueType::primitive(primitive);
        let tokens = value_type_to_tokens(&ty, span).expect("should convert primitive");
        assert_type_tokens(tokens, expected);
    }
}

#[test]
fn value_type_to_tokens_named() {
    let span = Span::call_site();

    let ty = AbiMethodValueType::Named("MyCustomType".into());
    let tokens = value_type_to_tokens(&ty, span).expect("should convert named type");
    assert_type_tokens(tokens, "MyCustomType");
}

#[test]
fn value_type_to_tokens_with_local_prefix_named() {
    let span = Span::call_site();
    let module_prefix = format_ident!("root");
    let local_type_names = HashSet::from(["Decimals".to_string(), "IssuerConfig".to_string()]);

    // Local types get qualified.
    let ty_local = AbiMethodValueType::Named("Decimals".into());
    let tokens_local =
        value_type_to_tokens_with_local_prefix(&ty_local, &local_type_names, &module_prefix, span)
            .expect("should convert named type with local prefix");
    assert_type_tokens(tokens_local, "root :: Decimals");

    // Non-local types remain unqualified.
    let ty_non_local = AbiMethodValueType::Named("NotLocal".into());
    let tokens_non_local = value_type_to_tokens_with_local_prefix(
        &ty_non_local,
        &local_type_names,
        &module_prefix,
        span,
    )
    .expect("should convert named type with local prefix");
    assert_type_tokens(tokens_non_local, "NotLocal");
}

#[test]
fn value_type_to_tokens_with_local_prefix_nested_qualifies_named() {
    let span = Span::call_site();
    let module_prefix = format_ident!("issuer");
    let local_type_names = HashSet::from(["IssuerConfig".to_string()]);

    // Vec<Option<IssuerConfig>> becomes Vec<Option<issuer::IssuerConfig>>
    let ty = AbiMethodValueType::Vector(Box::new(AbiMethodValueType::Option(Box::new(
        AbiMethodValueType::Named("IssuerConfig".into()),
    ))));
    let tokens =
        value_type_to_tokens_with_local_prefix(&ty, &local_type_names, &module_prefix, span)
            .expect("should convert nested type with local prefix");
    assert_type_tokens(tokens, "Vec < Option < issuer :: IssuerConfig > >");
}

#[test]
fn value_type_to_tokens_array() {
    let span = Span::call_site();

    let ty = AbiMethodValueType::Array {
        inner: Box::new(AbiMethodValueType::primitive(PrimitiveType::U8)),
        length: 32,
    };
    let tokens = value_type_to_tokens(&ty, span).expect("should convert array");
    assert_type_tokens(tokens, "[u8 ; 32usize]");
}

#[test]
fn value_type_to_tokens_vector() {
    let span = Span::call_site();

    let ty =
        AbiMethodValueType::Vector(Box::new(AbiMethodValueType::primitive(PrimitiveType::U64)));
    let tokens = value_type_to_tokens(&ty, span).expect("should convert vector");
    assert_type_tokens(tokens, "Vec < u64 >");
}

#[test]
fn value_type_to_tokens_option() {
    let span = Span::call_site();

    let ty = AbiMethodValueType::Option(Box::new(AbiMethodValueType::primitive(
        PrimitiveType::String,
    )));
    let tokens = value_type_to_tokens(&ty, span).expect("should convert option");
    assert_type_tokens(tokens, "Option < String >");
}

#[test]
fn value_type_to_tokens_tuple() {
    let span = Span::call_site();

    // Empty tuple
    let ty_empty = AbiMethodValueType::Tuple(vec![]);
    let tokens_empty = value_type_to_tokens(&ty_empty, span).expect("should convert empty tuple");
    assert_type_tokens(tokens_empty, "()");

    // Single element tuple (1-tuple needs trailing comma)
    let ty_one = AbiMethodValueType::Tuple(vec![AbiMethodValueType::primitive(PrimitiveType::U64)]);
    let tokens_one = value_type_to_tokens(&ty_one, span).expect("should convert 1-tuple");
    assert_type_tokens(tokens_one, "(u64 ,)");

    // Two element tuple
    let ty_two = AbiMethodValueType::Tuple(vec![
        AbiMethodValueType::primitive(PrimitiveType::U64),
        AbiMethodValueType::primitive(PrimitiveType::Bool),
    ]);
    let tokens_two = value_type_to_tokens(&ty_two, span).expect("should convert 2-tuple");
    assert_type_tokens(tokens_two, "(u64 , bool)");

    // Three element tuple
    let ty_three = AbiMethodValueType::Tuple(vec![
        AbiMethodValueType::primitive(PrimitiveType::U64),
        AbiMethodValueType::primitive(PrimitiveType::Bool),
        AbiMethodValueType::primitive(PrimitiveType::String),
    ]);
    let tokens_three = value_type_to_tokens(&ty_three, span).expect("should convert 3-tuple");
    assert_type_tokens(tokens_three, "(u64 , bool , String)");
}

#[test]
fn value_type_to_tokens_nested() {
    let span = Span::call_site();

    // Vec<Option<u64>>
    let ty_vec_opt = AbiMethodValueType::Vector(Box::new(AbiMethodValueType::Option(Box::new(
        AbiMethodValueType::primitive(PrimitiveType::U64),
    ))));
    let tokens_vec_opt =
        value_type_to_tokens(&ty_vec_opt, span).expect("should convert nested type");
    assert_type_tokens(tokens_vec_opt, "Vec < Option < u64 > >");

    // Option<Vec<String>>
    let ty_opt_vec = AbiMethodValueType::Option(Box::new(AbiMethodValueType::Vector(Box::new(
        AbiMethodValueType::primitive(PrimitiveType::String),
    ))));
    let tokens_opt_vec =
        value_type_to_tokens(&ty_opt_vec, span).expect("should convert nested type");
    assert_type_tokens(tokens_opt_vec, "Option < Vec < String > >");
}

#[test]
fn value_type_to_tokens_map() {
    let span = Span::call_site();

    // Map<String, u64>
    let ty = AbiMethodValueType::map(
        AbiMethodValueType::primitive(PrimitiveType::String),
        AbiMethodValueType::primitive(PrimitiveType::U64),
    );
    let tokens = value_type_to_tokens(&ty, span).expect("should convert map");
    assert_type_tokens(
        tokens,
        ":: client_sdk :: types :: IndexMap < String , u64 >",
    );
}

#[test]
fn value_type_to_tokens_set() {
    let span = Span::call_site();

    // Set<String>
    let ty = AbiMethodValueType::set(AbiMethodValueType::primitive(PrimitiveType::String));
    let tokens = value_type_to_tokens(&ty, span).expect("should convert set");
    assert_type_tokens(tokens, ":: client_sdk :: types :: IndexSet < String >");
}

#[test]
fn value_type_to_tokens_nested_collections() {
    let span = Span::call_site();

    // Map<String, Vec<u64>>
    let ty_nested_map = AbiMethodValueType::map(
        AbiMethodValueType::primitive(PrimitiveType::String),
        AbiMethodValueType::vector(AbiMethodValueType::primitive(PrimitiveType::U64)),
    );
    let tokens_nested_map =
        value_type_to_tokens(&ty_nested_map, span).expect("should convert nested map");
    assert_type_tokens(
        tokens_nested_map,
        ":: client_sdk :: types :: IndexMap < String , Vec < u64 > >",
    );

    // Set<Option<String>>
    let ty_nested_set = AbiMethodValueType::set(AbiMethodValueType::option(
        AbiMethodValueType::primitive(PrimitiveType::String),
    ));
    let tokens_nested_set =
        value_type_to_tokens(&ty_nested_set, span).expect("should convert nested set");
    assert_type_tokens(
        tokens_nested_set,
        ":: client_sdk :: types :: IndexSet < Option < String > >",
    );

    // Vec<Map<String, u64>>
    let ty_vec_maps = AbiMethodValueType::vector(AbiMethodValueType::map(
        AbiMethodValueType::primitive(PrimitiveType::String),
        AbiMethodValueType::primitive(PrimitiveType::U64),
    ));
    let tokens_vec_maps =
        value_type_to_tokens(&ty_vec_maps, span).expect("should convert vec of maps");
    assert_type_tokens(
        tokens_vec_maps,
        "Vec < :: client_sdk :: types :: IndexMap < String , u64 > >",
    );
}

#[test]
fn value_type_to_tokens_imported_known_system_types() {
    let span = Span::call_site();

    for system_type in SystemType::VARIANTS {
        let type_name = system_type.name();
        let ty = AbiMethodValueType::Imported(
            AbiImportedDef::builder()
                .path(format!("{IMPORTED_TYPE_PATH_PREFIX}{type_name}").into())
                .layout(Box::new(AbiValueType::Primitive(PrimitiveType::U64)))
                .build(),
        );
        let tokens = value_type_to_tokens(&ty, span).expect("should convert imported system type");
        assert_type_tokens(tokens, &format!(":: client_sdk :: types :: {type_name}"));
    }
}

#[test]
fn value_type_to_tokens_imported_wrong_path_prefix_errors() {
    let span = Span::call_site();

    // Even if the type name is valid, wrong path prefix should fail
    let ty = AbiMethodValueType::Imported(
        AbiImportedDef::builder()
            .path("wrong::path::GvmComponentId".into())
            .layout(Box::new(AbiValueType::Primitive(PrimitiveType::U64)))
            .build(),
    );
    let err = value_type_to_tokens(&ty, span).expect_err("should error on wrong path prefix");
    assert!(err.to_string().contains("must start with"));
    assert!(err.to_string().contains(IMPORTED_TYPE_PATH_PREFIX));
}

#[test]
fn value_type_to_tokens_imported_unknown_type_works() {
    let span = Span::call_site();

    // Unknown types are allowed - they're assumed to be builtin component types
    // exported from client_sdk::types
    let ty = AbiMethodValueType::Imported(
        AbiImportedDef::builder()
            .path(format!("{IMPORTED_TYPE_PATH_PREFIX}SomeNativeType").into())
            .layout(Box::new(AbiValueType::Primitive(PrimitiveType::U64)))
            .build(),
    );
    let tokens = value_type_to_tokens(&ty, span).expect("should accept unknown native types");
    assert_type_tokens(tokens, ":: client_sdk :: types :: SomeNativeType");
}

#[test]
fn value_type_to_tokens_imported_empty_path_errors() {
    let span = Span::call_site();

    let ty = AbiMethodValueType::Imported(
        AbiImportedDef::builder()
            .path("".into())
            .layout(Box::new(AbiValueType::Primitive(PrimitiveType::U64)))
            .build(),
    );
    let err = value_type_to_tokens(&ty, span).expect_err("should error on empty path");
    assert!(err.to_string().contains("must start with"));
}

#[test]
fn value_type_to_tokens_imported_prefix_only_errors() {
    let span = Span::call_site();

    // Path is exactly "genie::" with no type name - should error with empty type name
    let ty = AbiMethodValueType::Imported(
        AbiImportedDef::builder()
            .path(IMPORTED_TYPE_PATH_PREFIX.into())
            .layout(Box::new(AbiValueType::Primitive(PrimitiveType::U64)))
            .build(),
    );
    let err = value_type_to_tokens(&ty, span).expect_err("should error on prefix-only path");
    assert!(err.to_string().contains("empty type name"));
}

#[test]
fn value_type_to_tokens_imported_simple_path_works() {
    let span = Span::call_site();

    // Simple paths like "genie::CallerIdentity" should work
    let ty = AbiMethodValueType::Imported(
        AbiImportedDef::builder()
            .path(format!("{IMPORTED_TYPE_PATH_PREFIX}CallerIdentity").into())
            .layout(Box::new(AbiValueType::Primitive(PrimitiveType::U64)))
            .build(),
    );
    let tokens =
        value_type_to_tokens(&ty, span).expect("should convert simple path with valid type");
    assert_type_tokens(tokens, ":: client_sdk :: types :: CallerIdentity");
}

#[test]
fn value_type_to_tokens_imported_with_type_args() {
    let span = Span::call_site();

    let ty = AbiMethodValueType::Imported(
        AbiImportedDef::builder()
            .path(format!("{IMPORTED_TYPE_PATH_PREFIX}CallbackResult").into())
            .layout(Box::new(AbiValueType::Primitive(PrimitiveType::U64)))
            .type_args(vec![AbiMethodValueType::Primitive(PrimitiveType::Bool)])
            .build(),
    );
    let tokens = value_type_to_tokens(&ty, span).expect("should convert generic imported type");
    assert_type_tokens(tokens, ":: client_sdk :: types :: CallbackResult < bool >");
}

#[test]
fn value_type_to_tokens_imported_with_multiple_type_args() {
    let span = Span::call_site();

    let ty = AbiMethodValueType::Imported(
        AbiImportedDef::builder()
            .path(format!("{IMPORTED_TYPE_PATH_PREFIX}GenieResult").into())
            .layout(Box::new(AbiValueType::Primitive(PrimitiveType::U64)))
            .type_args(vec![
                AbiMethodValueType::Primitive(PrimitiveType::U32),
                AbiMethodValueType::Named("GenieError".into()),
            ])
            .build(),
    );
    let tokens =
        value_type_to_tokens(&ty, span).expect("should convert multi-arg generic imported type");
    assert_type_tokens(
        tokens,
        ":: client_sdk :: types :: GenieResult < u32 , GenieError >",
    );
}

// =============================================================================
// Type Definition Validation Tests
// =============================================================================

fn make_struct_type_def(name: &str) -> AbiTypeDefinition {
    AbiTypeDefinition {
        name: name.into(),
        docs: vec![],
        def: AbiValueType::Struct(AbiStructDef {
            fields: vec![AbiStructField {
                name: "field".into(),
                r#type: AbiValueType::Primitive(PrimitiveType::U64),
                docs: vec![],
            }],
        }),
    }
}

#[test]
fn type_definition_empty_name_errors() {
    let span = Span::call_site();
    let types = vec![make_struct_type_def("")];
    let err = generate_type_definitions(&types, span).expect_err("should error on empty name");
    assert!(err.to_string().contains("Type name cannot be empty"));
}

#[test]
fn type_definition_reserved_keyword_errors() {
    let span = Span::call_site();

    // Minimal set of Rust keywords reserved for type names in generated code.
    // Keep in sync with the validation logic in `type_conversion.rs`.
    const RUST_KEYWORDS: &[&str] = &[
        "as", "break", "const", "continue", "crate", "else", "enum", "extern", "false", "fn",
        "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref",
        "return", "Self", "self", "static", "struct", "super", "trait", "true", "type", "unsafe",
        "use", "where", "while", "async", "await", "dyn",
    ];

    for keyword in RUST_KEYWORDS {
        let types = vec![make_struct_type_def(keyword)];
        let err = generate_type_definitions(&types, span)
            .expect_err(&format!("should error on reserved keyword: {keyword}"));
        assert!(
            err.to_string().contains("valid Rust identifier"),
            "Expected error for keyword `{keyword}`, got: {err}"
        );
    }
}

#[test]
fn type_definition_system_type_conflict_errors() {
    let span = Span::call_site();

    for system_type in SystemType::VARIANTS {
        let type_name = system_type.name();
        let types = vec![make_struct_type_def(type_name)];
        let err = generate_type_definitions(&types, span)
            .expect_err(&format!("should error on system type: {type_name}"));
        assert!(
            err.to_string().contains("conflicts with a system type"),
            "Expected conflict error for `{type_name}`, got: {err}"
        );
    }
}

#[test]
fn type_definition_duplicate_names_errors() {
    let span = Span::call_site();

    let types = vec![
        make_struct_type_def("Player"),
        make_struct_type_def("Item"),
        make_struct_type_def("Player"), // Duplicate
    ];
    let err = generate_type_definitions(&types, span).expect_err("should error on duplicate names");
    assert!(err.to_string().contains("Duplicate type name"));
    assert!(err.to_string().contains("Player"));
}

#[test]
fn type_definition_valid_names_succeed() {
    let span = Span::call_site();

    let types = vec![
        make_struct_type_def("Player"),
        make_struct_type_def("Item"),
        make_struct_type_def("GameState"),
    ];
    let result = generate_type_definitions(&types, span);
    assert!(result.is_ok(), "should succeed for valid type names");
    let (type_defs, _registry) = result.unwrap();
    assert_eq!(type_defs.len(), 3);
}
