//! Tests for contract reference type generation.
//!
//! These tests verify that the `#[contract]` macro correctly generates
//! instance and implementation wrapper types from Cargo.toml metadata.

use std::collections::BTreeMap;
use std::str::FromStr;

use vm_primitives::gvm::GvmPushIndex;
use vm_primitives::{EntityId, VmComponentIndex};

use crate::contract_macro::generation::contract_refs::{
    OuterScopeReexportContext, SelfRefComponentInfo, generate_implementation_type,
    generate_instance_types, generate_outer_scope_reexports, generate_provider_component_refs,
    generate_self_ref_types,
};
use crate::contract_macro::metadata::{GenieMetadata, ImplementationConfig, InstanceConfig};
use crate::contract_macro::types::{FunctionInfo, SelfKind};
use syn::{FnArg, ReturnType, parse_quote};

/// Test entity ID (full 64 hex chars).
const TEST_ENTITY_HEX: &str = "0x0000000000000000000000000000000000000000000000000000000000abc123";
/// Another test entity ID.
const TEST_PUSHER_HEX: &str = "0x0000000000000000000000000000000000000000000000000000000000def456";

// =============================================================================
// Helper functions for creating test configs
// =============================================================================

/// Create an InstanceConfig using compact syntax.
fn instance_compact(contract: &str) -> InstanceConfig {
    InstanceConfig {
        contract: Some(contract.to_string()),
        ..Default::default()
    }
}

/// Create an InstanceConfig using explicit syntax.
fn instance_explicit(deployer_entity: &str, component_index: u64) -> InstanceConfig {
    InstanceConfig {
        deployer_entity: Some(deployer_entity.to_string()),
        component_index: Some(component_index),
        ..Default::default()
    }
}

/// Create an ImplementationConfig using compact syntax.
fn impl_compact(code_id: &str) -> ImplementationConfig {
    ImplementationConfig {
        code_id: Some(code_id.to_string()),
        ..Default::default()
    }
}

/// Create an ImplementationConfig using explicit syntax.
fn impl_explicit(pusher_entity: &str, push_index: u64) -> ImplementationConfig {
    ImplementationConfig {
        pusher_entity: Some(pusher_entity.to_string()),
        push_index: Some(push_index),
        ..Default::default()
    }
}

// =============================================================================
// Parsing tests - compact syntax with :: separator
// =============================================================================

#[test]
fn parse_contract_address_double_colon() {
    let config = instance_compact(&format!("{TEST_ENTITY_HEX}::5"));
    let parsed = config.parse_contract().expect("should parse");
    let expected_entity = EntityId::from_str(TEST_ENTITY_HEX).expect("valid hex");
    assert_eq!(parsed.deployer_entity, expected_entity);
    assert_eq!(parsed.component_index, VmComponentIndex::new(5));
}

#[test]
fn parse_contract_address_with_0x_prefix_double_colon() {
    let config = instance_compact(&format!("{TEST_ENTITY_HEX}::10"));
    let parsed = config.parse_contract().expect("should parse");
    let expected_entity = EntityId::from_str(TEST_ENTITY_HEX).expect("valid hex");
    assert_eq!(parsed.deployer_entity, expected_entity);
    assert_eq!(parsed.component_index, VmComponentIndex::new(10));
}

#[test]
fn parse_code_id_double_colon() {
    let config = impl_compact(&format!("{TEST_PUSHER_HEX}::3"));
    let parsed = config.parse_code_id().expect("should parse");
    let expected_entity = EntityId::from_str(TEST_PUSHER_HEX).expect("valid hex");
    assert_eq!(parsed.pusher_entity, expected_entity);
    assert_eq!(parsed.push_index, GvmPushIndex::new(3));
}

// =============================================================================
// Parsing tests - explicit syntax
// =============================================================================

#[test]
fn parse_explicit_instance() {
    let config = instance_explicit(TEST_ENTITY_HEX, 5);
    let parsed = config.parse_contract().expect("should parse");
    let expected_entity = EntityId::from_str(TEST_ENTITY_HEX).expect("valid hex");
    assert_eq!(parsed.deployer_entity, expected_entity);
    assert_eq!(parsed.component_index, VmComponentIndex::new(5));
}

#[test]
fn parse_explicit_implementation() {
    let config = impl_explicit(TEST_PUSHER_HEX, 3);
    let parsed = config.parse_code_id().expect("should parse");
    let expected_entity = EntityId::from_str(TEST_PUSHER_HEX).expect("valid hex");
    assert_eq!(parsed.pusher_entity, expected_entity);
    assert_eq!(parsed.push_index, GvmPushIndex::new(3));
}

#[test]
fn parse_invalid_format() {
    let config = instance_compact("invalid");
    assert!(config.parse_contract().is_none());
}

// =============================================================================
// Generation tests
// =============================================================================

#[test]
fn generate_instance_types_empty() {
    let metadata = GenieMetadata::default();
    let tokens = generate_instance_types(&metadata);
    assert!(
        tokens.is_empty(),
        "Should generate no types for empty metadata"
    );
}

#[test]
fn generate_instance_types_single() {
    let mut instances = BTreeMap::new();
    instances.insert(
        "usdc".to_string(),
        instance_compact("0000000000000000000000000000000000000000000000000000000000001234::1"),
    );
    let metadata = GenieMetadata {
        implementation: None,
        instances,
    };
    let tokens = generate_instance_types(&metadata);
    let code = tokens.to_string();

    // Verify the generated code contains expected elements
    // Instance types are now generated directly at contract level (no nested module)
    assert!(
        !code.contains("pub mod instances"),
        "Should NOT generate instances module (types are at contract level)"
    );
    assert!(
        code.contains("pub struct Usdc"),
        "Should generate Usdc struct"
    );
    assert!(
        code.contains("fn expected_contract"),
        "Should generate expected_contract method"
    );
    assert!(code.contains("fn new"), "Should generate new method");
    assert!(
        code.contains("BorshSerialize"),
        "Should impl BorshSerialize"
    );
    assert!(
        code.contains("BorshDeserialize"),
        "Should impl BorshDeserialize"
    );
}

#[test]
fn generate_instance_types_multiple() {
    let mut instances = BTreeMap::new();
    instances.insert(
        "alpha".to_string(),
        instance_compact("0000000000000000000000000000000000000000000000000000000000000aaa::1"),
    );
    instances.insert(
        "beta".to_string(),
        instance_compact("0000000000000000000000000000000000000000000000000000000000000bbb::2"),
    );
    let metadata = GenieMetadata {
        implementation: None,
        instances,
    };
    let tokens = generate_instance_types(&metadata);
    let code = tokens.to_string();

    assert!(
        code.contains("pub struct Alpha"),
        "Should generate Alpha struct"
    );
    assert!(
        code.contains("pub struct Beta"),
        "Should generate Beta struct"
    );
}

#[test]
fn generate_instance_types_explicit_syntax() {
    let mut instances = BTreeMap::new();
    instances.insert(
        "gamma".to_string(),
        instance_explicit(
            "0000000000000000000000000000000000000000000000000000000000000ccc",
            3,
        ),
    );
    let metadata = GenieMetadata {
        implementation: None,
        instances,
    };
    let tokens = generate_instance_types(&metadata);
    let code = tokens.to_string();

    assert!(
        code.contains("pub struct Gamma"),
        "Should generate Gamma struct from explicit syntax"
    );
}

#[test]
fn generate_implementation_type_none() {
    let metadata = GenieMetadata::default();
    let tokens = generate_implementation_type("test_contract", &metadata);
    assert!(
        tokens.is_empty(),
        "Should generate nothing without implementation config"
    );
}

#[test]
fn generate_implementation_type_with_config() {
    let metadata = GenieMetadata {
        implementation: Some(impl_compact(
            "0000000000000000000000000000000000000000000000000000000000001234::5",
        )),
        instances: BTreeMap::new(),
    };
    let tokens = generate_implementation_type("test_contract", &metadata);
    let code = tokens.to_string();

    // Implementation type is now named just "Implementation" (not "<ContractName>Impl")
    assert!(
        code.contains("pub struct Implementation"),
        "Should generate Implementation struct"
    );
    assert!(
        code.contains("fn expected_code_id"),
        "Should generate expected_code_id method"
    );
    assert!(code.contains("fn new"), "Should generate new method");
    assert!(
        code.contains("ImplementationMismatch"),
        "Should check for ImplementationMismatch"
    );
}

#[test]
fn generate_implementation_type_explicit_syntax() {
    let metadata = GenieMetadata {
        implementation: Some(impl_explicit(
            "0000000000000000000000000000000000000000000000000000000000001234",
            5,
        )),
        instances: BTreeMap::new(),
    };
    let tokens = generate_implementation_type("test_contract", &metadata);
    let code = tokens.to_string();

    assert!(
        code.contains("pub struct Implementation"),
        "Should generate Implementation struct from explicit syntax"
    );
    assert!(code.contains("5u32"), "Should embed push index 5");
}

#[test]
fn instance_type_validates_contract() {
    // This test verifies the generated code structure contains validation logic
    let mut instances = BTreeMap::new();
    instances.insert(
        "test_token".to_string(),
        instance_compact("1234567890abcdef1234567890abcdef1234567890abcdef1234567890abcdef::1"),
    );
    let metadata = GenieMetadata {
        implementation: None,
        instances,
    };
    let tokens = generate_instance_types(&metadata);
    let code = tokens.to_string();

    // Verify validation code is present
    assert!(
        code.contains("InstanceMismatch"),
        "Should return InstanceMismatch error on validation failure"
    );
    assert!(
        code.contains("if actual_contract != expected_contract"),
        "Should compare actual vs expected contract"
    );
}

#[test]
fn different_instances_have_different_expected_contracts() {
    // Alpha and Beta should have different expected_contract values
    // This ensures you can't fool the system by passing Alpha where Beta is expected
    let mut instances = BTreeMap::new();
    instances.insert(
        "alpha".to_string(),
        instance_compact("0000000000000000000000000000000000000000000000000000000000000aaa::1"),
    );
    instances.insert(
        "beta".to_string(),
        instance_compact("0000000000000000000000000000000000000000000000000000000000000bbb::1"),
    );
    let metadata = GenieMetadata {
        implementation: None,
        instances,
    };
    let tokens = generate_instance_types(&metadata);
    let code = tokens.to_string();

    // Both Alpha and Beta should have their own expected_contract function
    // with different embedded entity bytes
    assert!(code.contains("pub struct Alpha"), "Should generate Alpha");
    assert!(code.contains("pub struct Beta"), "Should generate Beta");

    // The generated code should contain different byte arrays for each
    // (0xaaa vs 0xbbb right-aligned in 32 bytes)
    assert!(code.contains("10u8"), "Should contain byte from 0x0a (10)");
    assert!(
        code.contains("170u8"),
        "Should contain byte from 0xaa (170)"
    );
    assert!(
        code.contains("187u8"),
        "Should contain byte from 0xbb (187)"
    );
}

#[test]
fn generated_code_prevents_type_confusion() {
    // Verify that each instance type:
    // 1. Has its own struct (can't accidentally use Alpha as Beta at compile time)
    // 2. Has its own validation logic (can't fool at runtime)
    let mut instances = BTreeMap::new();
    instances.insert(
        "usdc".to_string(),
        instance_compact("0000000000000000000000000000000000000000000000000000000000001111::1"),
    );
    instances.insert(
        "gen".to_string(),
        instance_compact("0000000000000000000000000000000000000000000000000000000000002222::1"),
    );
    let metadata = GenieMetadata {
        implementation: None,
        instances,
    };
    let tokens = generate_instance_types(&metadata);
    let code = tokens.to_string();

    // Count occurrences - should have 2 separate struct definitions
    let struct_count = code.matches("pub struct").count();
    assert_eq!(struct_count, 2, "Should generate 2 separate struct types");

    // Count occurrences of new() function - each type gets its own
    let new_count = code.matches("pub fn new").count();
    assert_eq!(new_count, 2, "Should generate 2 separate new() functions");

    // Count occurrences of expected_contract - each type embeds its own
    let expected_count = code.matches("fn expected_contract").count();
    assert_eq!(
        expected_count, 2,
        "Should generate 2 separate expected_contract functions"
    );
}

#[test]
fn implementation_validation_structure() {
    // Verify implementation validation uses code ID comparison
    let metadata = GenieMetadata {
        implementation: Some(impl_compact(
            "0000000000000000000000000000000000000000000000000000000000005678::3",
        )),
        instances: BTreeMap::new(),
    };
    let tokens = generate_implementation_type("token_mock", &metadata);
    let code = tokens.to_string();

    // Should compare code IDs, not contract addresses
    assert!(
        code.contains("expected_code_id"),
        "Should use code ID for implementation validation"
    );
    assert!(
        code.contains("component_code_id"),
        "Should access component_code_id from header"
    );
    assert!(
        code.contains("ImplementationMismatch"),
        "Should return ImplementationMismatch on failure"
    );

    // Verify push index is embedded (3 in this case, as u32)
    assert!(code.contains("3u32"), "Should embed the push index");
}

#[test]
fn borsh_deserialize_includes_validation() {
    // Verify that BorshDeserialize impl calls validation
    // This ensures invalid data fails during deserialization, not later
    let mut instances = BTreeMap::new();
    instances.insert(
        "token".to_string(),
        instance_compact("0000000000000000000000000000000000000000000000000000000000001234::1"),
    );
    let metadata = GenieMetadata {
        implementation: None,
        instances,
    };
    let tokens = generate_instance_types(&metadata);
    let code = tokens.to_string();

    // BorshDeserialize should call Self::new() which validates
    // Uses fully-qualified path ::borsh:: to prevent caller shadowing
    assert!(
        code.contains("impl :: borsh :: BorshDeserialize for Token"),
        "Should impl BorshDeserialize"
    );
    assert!(
        code.contains("Self :: new (id)"),
        "BorshDeserialize should call new() for validation"
    );
    assert!(
        code.contains("validation failed"),
        "Should have error message for deserialization failure"
    );
}

fn create_entry_function(
    name: &str,
    is_async: bool,
    inputs: Vec<FnArg>,
    output: ReturnType,
    self_kind: SelfKind,
) -> FunctionInfo {
    FunctionInfo::builder()
        .name(syn::Ident::new(name, proc_macro2::Span::call_site()))
        .inputs(inputs)
        .output(output)
        .is_async(is_async)
        .attribute_kind("owner".to_string())
        .self_kind(self_kind)
        .build()
}

fn create_install_function(inputs: Vec<FnArg>) -> FunctionInfo {
    FunctionInfo::builder()
        .name(syn::Ident::new("install", proc_macro2::Span::call_site()))
        .inputs(inputs)
        .output(parse_quote!(-> genie::Result<Self>))
        .is_async(true)
        .attribute_kind("install".to_string())
        .self_kind(SelfKind::None)
        .build()
}

#[test]
fn self_refs_module_is_crate_visible() {
    let components = vec![
        SelfRefComponentInfo::builder()
            .name("root".to_string())
            .component_type_index(0)
            .has_routers(false)
            .entry_functions(Vec::new())
            .install_functions(Vec::new())
            .local_type_names(Vec::new())
            .imported_type_paths(BTreeMap::new())
            .build(),
    ];
    let tokens = generate_self_ref_types(&components);
    let code = tokens.to_string();
    assert!(
        code.contains("pub (crate) mod self_refs"),
        "self_refs module must be crate-visible only"
    );
}

#[test]
fn outer_scope_self_refs_reexport_is_crate_visible() {
    let ctx = OuterScopeReexportContext::builder()
        .module_ident(parse_quote!(token_mock))
        .instance_names(Vec::new())
        .has_implementation(false)
        .component_names(Vec::new())
        .build();
    let tokens = generate_outer_scope_reexports(&ctx);
    let code = tokens.to_string();
    assert!(
        code.contains("pub (crate) use token_mock :: self_refs"),
        "self_refs re-export must be crate-visible only"
    );
    assert!(
        !code.contains("pub use token_mock :: self_refs"),
        "self_refs must not be publicly re-exported"
    );
}

#[test]
fn outer_scope_reexports_do_not_publish_installer_wrapper_types() {
    let ctx = OuterScopeReexportContext::builder()
        .module_ident(parse_quote!(token_mock))
        .instance_names(vec!["alpha".to_string()])
        .has_implementation(true)
        .component_names(vec!["root".to_string()])
        .build();
    let tokens = generate_outer_scope_reexports(&ctx);
    let code = tokens.to_string();

    assert!(
        !code.contains("pub use super :: token_mock :: component_refs :: AlphaInstaller"),
        "instance installer wrapper should not be publicly re-exported"
    );
    assert!(
        !code.contains("pub use super :: token_mock :: component_refs :: ImplementationInstaller"),
        "implementation installer wrapper should not be publicly re-exported"
    );
}

#[test]
fn provider_component_refs_generate_adapter_routers_with_mapped_self_ref_types() {
    let root_mint = create_entry_function(
        "root_mint",
        true,
        vec![
            parse_quote!(&mut self),
            parse_quote!(amount: genie::AmountInSubunits),
            parse_quote!(destination: Holder),
        ],
        parse_quote!(-> genie::Result<()>),
        SelfKind::RefMut,
    );
    let transfer = create_entry_function(
        "transfer",
        true,
        vec![
            parse_quote!(&mut self),
            parse_quote!(amount: genie::AmountInSubunits),
            parse_quote!(destination: Holder),
            parse_quote!(wait_for_confirmation: bool),
        ],
        parse_quote!(-> genie::Result<()>),
        SelfKind::RefMut,
    );

    let components = vec![
        SelfRefComponentInfo::builder()
            .name("root".to_string())
            .component_type_index(0)
            .has_routers(true)
            .entry_functions(vec![root_mint])
            .install_functions(Vec::new())
            .local_type_names(Vec::new())
            .imported_type_paths(BTreeMap::new())
            .build(),
        SelfRefComponentInfo::builder()
            .name("holder".to_string())
            .component_type_index(1)
            .has_routers(true)
            .entry_functions(vec![transfer])
            .install_functions(Vec::new())
            .local_type_names(Vec::new())
            .imported_type_paths(BTreeMap::new())
            .build(),
    ];

    let parsed_code_id = crate::contract_macro::metadata::ParsedCodeId {
        pusher_entity: EntityId::from_str(TEST_ENTITY_HEX).expect("valid pusher"),
        push_index: GvmPushIndex::new(1),
    };
    let mut instances = BTreeMap::new();
    instances.insert(
        "alpha".to_string(),
        instance_compact(&format!("{TEST_ENTITY_HEX}::7")),
    );

    let tokens = generate_provider_component_refs(&components, Some(&parsed_code_id), &instances);
    let code = tokens.to_string();

    assert!(
        code.contains("RootContractRefRemoteRouter"),
        "root component should generate adapter remote router"
    );
    assert!(
        code.contains("HolderContractRefRemoteRouter"),
        "holder component should generate adapter remote router"
    );
    assert!(
        code.contains("HolderContractRefRemoteRouterConfigured"),
        "holder component should generate configured adapter remote router"
    );
    assert!(
        code.contains("with_delegated_owner"),
        "adapter routers should expose delegated access builder helpers"
    );
    assert!(
        code.contains("destination : super :: Holder"),
        "self-ref Holder parameters must map to sibling contract-ref Holder type"
    );
    assert!(
        !code.contains("HolderEntryRemoteRouter"),
        "provider component_refs should not reuse source self_ref router types"
    );
}

#[test]
fn provider_component_refs_do_not_rewrite_foreign_self_refs_to_local_types() {
    let root_call_foreign = create_entry_function(
        "call_foreign",
        true,
        vec![
            parse_quote!(&mut self),
            parse_quote!(destination: foreign_contract::self_refs::Holder),
        ],
        parse_quote!(-> genie::Result<()>),
        SelfKind::RefMut,
    );

    let components = vec![
        SelfRefComponentInfo::builder()
            .name("root".to_string())
            .component_type_index(0)
            .has_routers(true)
            .entry_functions(vec![root_call_foreign])
            .install_functions(Vec::new())
            .local_type_names(Vec::new())
            .imported_type_paths(BTreeMap::new())
            .build(),
        SelfRefComponentInfo::builder()
            .name("holder".to_string())
            .component_type_index(1)
            .has_routers(false)
            .entry_functions(Vec::new())
            .install_functions(Vec::new())
            .local_type_names(Vec::new())
            .imported_type_paths(BTreeMap::new())
            .build(),
    ];

    let parsed_code_id = crate::contract_macro::metadata::ParsedCodeId {
        pusher_entity: EntityId::from_str(TEST_ENTITY_HEX).expect("valid pusher"),
        push_index: GvmPushIndex::new(1),
    };
    let mut instances = BTreeMap::new();
    instances.insert(
        "alpha".to_string(),
        instance_compact(&format!("{TEST_ENTITY_HEX}::7")),
    );

    let tokens = generate_provider_component_refs(&components, Some(&parsed_code_id), &instances);
    let code = tokens.to_string();

    assert!(
        code.contains("destination : foreign_contract :: self_refs :: Holder"),
        "foreign self_refs path should remain unchanged in generated router signatures"
    );
    assert!(
        !code.contains("destination : super :: Holder"),
        "foreign self_refs path must not be rewritten to local self-ref type"
    );
}

#[test]
fn provider_component_refs_rewrite_local_self_ref_alias_to_local_type() {
    let root_call_local_alias = create_entry_function(
        "call_local_alias",
        true,
        vec![
            parse_quote!(&mut self),
            parse_quote!(destination: self_ref::Holder),
        ],
        parse_quote!(-> genie::Result<()>),
        SelfKind::RefMut,
    );

    let mut local_alias_imports = BTreeMap::new();
    local_alias_imports.insert("self_ref".to_string(), "super::self_refs".to_string());
    let components = vec![
        SelfRefComponentInfo::builder()
            .name("root".to_string())
            .component_type_index(0)
            .has_routers(true)
            .entry_functions(vec![root_call_local_alias])
            .install_functions(Vec::new())
            .local_type_names(Vec::new())
            .imported_type_paths(local_alias_imports)
            .build(),
        SelfRefComponentInfo::builder()
            .name("holder".to_string())
            .component_type_index(1)
            .has_routers(false)
            .entry_functions(Vec::new())
            .install_functions(Vec::new())
            .local_type_names(Vec::new())
            .imported_type_paths(BTreeMap::new())
            .build(),
    ];

    let parsed_code_id = crate::contract_macro::metadata::ParsedCodeId {
        pusher_entity: EntityId::from_str(TEST_ENTITY_HEX).expect("valid pusher"),
        push_index: GvmPushIndex::new(1),
    };
    let mut instances = BTreeMap::new();
    instances.insert(
        "alpha".to_string(),
        instance_compact(&format!("{TEST_ENTITY_HEX}::7")),
    );

    let tokens = generate_provider_component_refs(&components, Some(&parsed_code_id), &instances);
    let code = tokens.to_string();

    assert!(
        code.contains("destination : super :: Holder"),
        "local self_ref alias should map to sibling local contract-ref type"
    );
}

#[test]
fn provider_component_refs_do_not_rewrite_foreign_self_ref_alias_to_local_type() {
    let root_call_foreign_alias = create_entry_function(
        "call_foreign_alias",
        true,
        vec![
            parse_quote!(&mut self),
            parse_quote!(destination: self_ref::Holder),
        ],
        parse_quote!(-> genie::Result<()>),
        SelfKind::RefMut,
    );

    let mut foreign_alias_imports = BTreeMap::new();
    foreign_alias_imports.insert(
        "self_ref".to_string(),
        "foreign_contract::self_refs".to_string(),
    );
    let components = vec![
        SelfRefComponentInfo::builder()
            .name("root".to_string())
            .component_type_index(0)
            .has_routers(true)
            .entry_functions(vec![root_call_foreign_alias])
            .install_functions(Vec::new())
            .local_type_names(Vec::new())
            .imported_type_paths(foreign_alias_imports)
            .build(),
        SelfRefComponentInfo::builder()
            .name("holder".to_string())
            .component_type_index(1)
            .has_routers(false)
            .entry_functions(Vec::new())
            .install_functions(Vec::new())
            .local_type_names(Vec::new())
            .imported_type_paths(BTreeMap::new())
            .build(),
    ];

    let parsed_code_id = crate::contract_macro::metadata::ParsedCodeId {
        pusher_entity: EntityId::from_str(TEST_ENTITY_HEX).expect("valid pusher"),
        push_index: GvmPushIndex::new(1),
    };
    let mut instances = BTreeMap::new();
    instances.insert(
        "alpha".to_string(),
        instance_compact(&format!("{TEST_ENTITY_HEX}::7")),
    );

    let tokens = generate_provider_component_refs(&components, Some(&parsed_code_id), &instances);
    let code = tokens.to_string();

    assert!(
        code.contains("destination : foreign_contract :: self_refs :: Holder"),
        "foreign self_ref alias should remain external after import expansion"
    );
    assert!(
        !code.contains("destination : super :: Holder"),
        "foreign self_ref alias must not map to local self-ref type"
    );
}

#[test]
fn provider_component_refs_generate_installer_helpers() {
    let install_function = create_install_function(vec![
        parse_quote!(holder_system: genie::GvmContract),
        parse_quote!(allowlist_enabled: bool),
    ]);

    let components = vec![
        SelfRefComponentInfo::builder()
            .name("root".to_string())
            .component_type_index(0)
            .has_routers(false)
            .entry_functions(Vec::new())
            .install_functions(Vec::new())
            .local_type_names(Vec::new())
            .imported_type_paths(BTreeMap::new())
            .build(),
        SelfRefComponentInfo::builder()
            .name("holder".to_string())
            .component_type_index(1)
            .has_routers(false)
            .entry_functions(Vec::new())
            .install_functions(vec![install_function])
            .local_type_names(Vec::new())
            .imported_type_paths(BTreeMap::new())
            .build(),
    ];

    let parsed_code_id = crate::contract_macro::metadata::ParsedCodeId {
        pusher_entity: EntityId::from_str(TEST_ENTITY_HEX).expect("valid pusher"),
        push_index: GvmPushIndex::new(1),
    };
    let mut instances = BTreeMap::new();
    instances.insert(
        "gen_token".to_string(),
        instance_compact(&format!("{TEST_ENTITY_HEX}::7")),
    );

    let tokens = generate_provider_component_refs(&components, Some(&parsed_code_id), &instances);
    let code = tokens.to_string();

    assert!(
        code.contains("pub fn installer () -> GenTokenInstaller"),
        "instance refs should expose installer()"
    );
    assert!(
        code.contains(
            "pub fn installer (gvm_contract : :: genie :: GvmContract) -> ImplementationInstaller"
        ),
        "implementation refs should expose installer(gvm_contract)"
    );
    assert!(
        code.contains(
            "pub async fn install (allowlist_enabled : bool) -> :: genie :: Result < Holder >"
        ),
        "component refs should expose direct install()"
    );
    assert!(
        code.contains("pub async fn install_with_options (installed_on_entity : :: genie :: EntityId , owner : :: genie :: GvmComponentId , allowlist_enabled : bool)"),
        "instance component refs should expose install_with_options without gvm_contract"
    );
    assert!(
        code.contains("pub async fn install_with_options (gvm_contract : :: genie :: GvmContract , installed_on_entity : :: genie :: EntityId , owner : :: genie :: GvmComponentId , allowlist_enabled : bool)"),
        "implementation component refs should expose explicit-contract install_with_options"
    );
    assert!(
        !code.contains("with_default_route"),
        "installer helpers should not expose with_default_route()"
    );
}
