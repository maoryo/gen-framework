//! Main orchestration for the contract macro.
//!
//! This module coordinates the three phases of contract processing:
//!
//! 1. **Parsing** (`parsing.rs`): Extract component information from the AST
//! 2. **Validation** (`validation.rs`): Validate contract structure and constraints
//! 3. **Generation** (`generation/`): Generate all infrastructure code
//!
//! # Entry Points
//!
//! | Function                | Purpose                                    |
//! |-------------------------|--------------------------------------------|
//! | `contract_macro_impl`   | Main macro entry point (from lib.rs)       |
//! | `process_contract_module` | Orchestrates parsing and generation      |
//!
//! # Pipeline Flow
//!
//! ```text
//! TokenStream (input)
//!       │
//!       ▼
//! ┌─────────────────────────────────────────────────────────────┐
//! │                    contract_macro_impl                      │
//! │  1. Validate no attributes                                  │
//! │  2. Parse as ItemMod                                        │
//! │  3. Delegate to process_contract_module                     │
//! └─────────────────────────────────────────────────────────────┘
//!       │
//!       ▼
//! ┌─────────────────────────────────────────────────────────────┐
//! │                  process_contract_module                    │
//! │  1. parse_contract_module → ParsedContract                  │
//! │  2. validate_contract (check root exists)                   │
//! │  3. generate_all_components                                 │
//! │  4. assemble_contract_output                                │
//! │  5. Assemble final module                                   │
//! └─────────────────────────────────────────────────────────────┘
//!       │
//!       ▼
//! TokenStream (output)
//! ```

use proc_macro2::Span;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::{Error, ItemMod, parse2};

use super::generation::{
    SelfRefComponentInfo, build_role_map_and_components_metadata, generate_all_components,
    generate_component_traits, generate_component_type_names, generate_consumer_ref_types,
    generate_contract_infrastructure, generate_implementation_type, generate_instance_types,
    generate_provider_component_refs, generate_self_ref_types,
};
use super::metadata::{read_contract_refs_metadata, read_genie_metadata};
use super::parsing::parse_contract_module;
use super::types::{ComponentInfo, ParsedContract};
use super::validation::validate_contract;

// =============================================================================
// Helpers
// =============================================================================

/// Build a `SelfRefComponentInfo` from a `ComponentInfo` and role map.
fn build_self_ref_component_info(
    info: &ComponentInfo,
    role_map: &std::collections::HashMap<String, u32>,
) -> Option<SelfRefComponentInfo> {
    role_map.get(&info.name).map(|&idx| {
        let has_routers = !info.entry_functions.is_empty() || !info.private_functions.is_empty();
        SelfRefComponentInfo::new(info.name.clone(), idx, has_routers)
    })
}

// =============================================================================
// Main Entry Point
// =============================================================================

/// Main entry point for the `#[contract]` macro.
///
/// This function is called by the proc macro infrastructure when `#[contract]`
/// is applied to a module. It validates the input and delegates to
/// `process_contract_module` for the actual work.
///
/// # Arguments
///
/// * `attr` - Attribute tokens (should be empty)
/// * `item` - The annotated module tokens
///
/// # Returns
///
/// The generated module with all infrastructure, or a compile error.
///
/// # Errors
///
/// Returns a compile error if:
/// - Attributes are passed to `#[contract]`
/// - The item is not a valid module
/// - Any validation or generation step fails
pub(crate) fn contract_macro_impl(attr: TokenStream2, item: TokenStream2) -> TokenStream2 {
    // Validate no attributes are passed
    if !attr.is_empty() {
        return Error::new(
            Span::call_site(),
            "#[contract] does not accept any attributes. Error types are auto-discovered by cargo-genie.",
        )
        .to_compile_error();
    }

    // Parse as module
    let module = match parse2::<ItemMod>(item.clone()) {
        Ok(module) => module,
        Err(e) => {
            return Error::new(
                Span::call_site(),
                format!("#[contract] can only be applied to a module. Parse error: {e}"),
            )
            .to_compile_error();
        }
    };

    // Process the module
    match process_contract_module(module) {
        Ok(tokens) => tokens,
        Err(e) => e.to_compile_error(),
    }
}

// =============================================================================
// Module Processing
// =============================================================================

/// Process contract module and generate all infrastructure.
///
/// This function orchestrates the entire contract processing pipeline:
///
/// 1. **Parse**: Extract component information from the module AST
/// 2. **Validate**: Ensure the contract has required structure (root component, etc.)
/// 3. **Generate**: Create all infrastructure (routers, clients, entry points, etc.)
/// 4. **Assemble**: Combine generated code with original module structure
///
/// # Arguments
///
/// * `module` - The original contract module AST
///
/// # Returns
///
/// Token stream containing the complete generated module.
///
/// # Errors
///
/// Returns a compile error if:
/// - No root component is defined
/// - Component parsing fails
/// - Code generation fails
fn process_contract_module(module: ItemMod) -> Result<TokenStream2, Error> {
    // Phase 1: Parse
    let parsed = parse_contract_module(module)?;

    // Phase 2: Validate
    validate_contract(&parsed)?;

    // Phase 3: Generate
    assemble_contract_output(parsed)
}

/// Generate all contract infrastructure from parsed contract.
///
/// This function coordinates all code generation:
///
/// 1. Generate component type names for ABI
/// 2. Preserve non-component items from the original module
/// 3. Generate all component modules with their infrastructure
/// 4. Generate component traits for dynamic creation
/// 5. Generate contract-level infrastructure (client, installer, enums)
/// 6. Generate contract reference types (instances, implementation) from Cargo.toml metadata
/// 7. Assemble the final module
fn assemble_contract_output(parsed: ParsedContract) -> Result<TokenStream2, Error> {
    let contract_name = &parsed.name;
    let component_infos = &parsed.components;

    // Generate all component type names for ABI generation
    let component_type_names = generate_component_type_names(contract_name, component_infos);

    // Preserve original non-component items from the user's module
    // (shared structs, constants, helper functions, non-component submodules)
    let passthrough_items: Vec<TokenStream2> =
        if let Some((_, items)) = &parsed.original_module.content {
            items
                .iter()
                .filter_map(|item| {
                    let is_component_mod = matches!(item, syn::Item::Mod(m)
                        if component_infos.iter().any(|c| m.ident == c.name));
                    if !is_component_mod {
                        Some(quote! { #item })
                    } else {
                        None
                    }
                })
                .collect()
        } else {
            Vec::new()
        };

    // Generate consumer-declared contract reference types
    // This must happen before component generation so we know what types to recognize in ABI
    let consumer_refs_metadata = read_contract_refs_metadata().unwrap_or_default();
    let consumer_refs_result = generate_consumer_ref_types(&consumer_refs_metadata);
    let consumer_ref_modules = consumer_refs_result.tokens;
    let contract_ref_types = consumer_refs_result.generated_refs;

    // Generate all components with their infrastructure
    let processed_components = generate_all_components(
        &parsed.original_module,
        component_infos,
        contract_name,
        &component_type_names,
        &parsed.error_types,
        &parsed.event_types,
        &contract_ref_types,
    )?;

    // Generate component traits for dynamic creation
    let component_names: Vec<String> = component_infos
        .iter()
        .filter(|info| !info.is_root)
        .map(|info| info.name.clone())
        .collect();
    let component_traits = generate_component_traits(&contract_name.to_string(), &component_names);

    // Generate contract-level infrastructure
    let contract_infra = generate_contract_infrastructure(contract_name, component_infos)?;

    // Generate contract reference types from Cargo.toml metadata (if present)
    let metadata = read_genie_metadata().unwrap_or_default();
    let instance_types = generate_instance_types(&metadata);
    let implementation_type = generate_implementation_type(contract_name, &metadata);

    // Generate self-reference types for components within this contract
    // These allow type-safe references to components of the same contract instance
    // Components with entry points or private functions get embedded routers for convenience
    // Use role_map to get canonical component type indices (root is always 0)
    let role_map = build_role_map_and_components_metadata(contract_name, component_infos)
        .map_err(|err| Error::new(Span::call_site(), err.to_string()))?
        .role_map;
    let self_ref_component_infos: Vec<SelfRefComponentInfo> = component_infos
        .iter()
        .filter_map(|info| build_self_ref_component_info(info, &role_map))
        .collect();
    let self_ref_types = generate_self_ref_types(&self_ref_component_infos);

    // Generate provider-side component reference types
    // These allow consumers to import validated component types from this contract
    let provider_code_id = metadata
        .implementation
        .as_ref()
        .and_then(|impl_config| impl_config.parse_code_id());
    let provider_component_refs = generate_provider_component_refs(
        &self_ref_component_infos,
        provider_code_id.as_ref(),
        &metadata.instances,
    );

    // Reconstruct the module
    let module_vis = &parsed.original_module.vis;
    let module_ident = &parsed.original_module.ident;
    let module_attrs = &parsed.original_module.attrs;

    Ok(quote! {
        #(#module_attrs)*
        #module_vis mod #module_ident {
            extern crate alloc;

            // User-defined items (types, helpers, non-component modules, etc.)
            #(#passthrough_items)*

            #(#processed_components)*

            #component_traits

            #contract_infra

            // Contract reference types (instances and implementation)
            #instance_types

            #implementation_type

            // Consumer-declared contract reference types (from contract-refs metadata)
            #consumer_ref_modules

            // Self-reference types for components within this contract
            #self_ref_types

            // Provider-side component reference types (importable by consumers)
            #provider_component_refs
        }
    })
}
