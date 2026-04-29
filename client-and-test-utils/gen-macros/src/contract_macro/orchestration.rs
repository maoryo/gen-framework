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

use std::collections::BTreeMap;

use proc_macro2::Span;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::{Error, ItemMod, ItemUse, UseTree, parse2};

use super::generation::{
    OuterScopeReexportContext, SelfRefComponentInfo, build_role_map_and_components_metadata,
    generate_all_components, generate_component_traits, generate_component_type_names,
    generate_contract_infrastructure, generate_outer_scope_reexports,
    generate_provider_component_refs, generate_self_ref_types,
};
use super::metadata::read_genie_metadata;
use super::parsing::parse_contract_module;
use super::types::{ComponentInfo, ParsedContract};
use super::validation::validate_contract;

// =============================================================================
// Helpers
// =============================================================================

fn collect_local_type_names(info: &ComponentInfo) -> Vec<String> {
    let mut local_type_names: Vec<String> = info
        .struct_definitions
        .keys()
        .chain(info.enum_definitions.keys())
        .chain(info.type_alias_definitions.keys())
        .cloned()
        .collect();
    local_type_names.sort();
    local_type_names.dedup();
    local_type_names
}

fn collect_use_tree_paths(
    tree: &UseTree,
    prefix: &str,
    imported_type_paths: &mut BTreeMap<String, String>,
) {
    match tree {
        UseTree::Path(path) => {
            let next_prefix = if prefix.is_empty() {
                path.ident.to_string()
            } else {
                format!("{prefix}::{}", path.ident)
            };
            collect_use_tree_paths(&path.tree, &next_prefix, imported_type_paths);
        }
        UseTree::Name(name) => {
            let full_path = if prefix.is_empty() {
                name.ident.to_string()
            } else {
                format!("{prefix}::{}", name.ident)
            };
            imported_type_paths.insert(name.ident.to_string(), full_path);
        }
        UseTree::Rename(rename) => {
            let full_path = if prefix.is_empty() {
                rename.ident.to_string()
            } else {
                format!("{prefix}::{}", rename.ident)
            };
            imported_type_paths.insert(rename.rename.to_string(), full_path);
        }
        UseTree::Group(group) => {
            for item in &group.items {
                collect_use_tree_paths(item, prefix, imported_type_paths);
            }
        }
        UseTree::Glob(_) => {}
    }
}

fn collect_imported_type_paths(imports: &[ItemUse]) -> BTreeMap<String, String> {
    let mut imported_type_paths = BTreeMap::new();
    for import in imports {
        collect_use_tree_paths(&import.tree, "", &mut imported_type_paths);
    }
    imported_type_paths
}

/// Propagates the root component's installation_request return type import path
/// to non-root components so that generated contract ref router code can
/// resolve the type by its fully qualified path.
///
/// Without this, types like `Metadata` that are only imported into non-root
/// modules via the macro-generated `use super::root::Metadata;` statement
/// would remain unresolvable in the contract ref module scope.
fn propagate_installation_return_type_import(
    component_infos: &[ComponentInfo],
    self_ref_infos: &mut [SelfRefComponentInfo],
) {
    let root = component_infos.iter().find(|c| c.is_root);
    let return_type_name = root.and_then(|r| r.root_installation_return_type.as_deref());

    let Some(type_name) = return_type_name else {
        return;
    };
    if type_name == "()" {
        return;
    }

    let root_imports = root.map(|r| collect_imported_type_paths(&r.imports));
    let full_path = root_imports
        .as_ref()
        .and_then(|imports| imports.get(type_name))
        .cloned()
        .unwrap_or_else(|| type_name.to_string());

    for info in self_ref_infos.iter_mut() {
        if info.component_type_index() != 0 {
            info.add_imported_type_path(type_name.to_string(), full_path.clone());
        }
    }
}

/// Build a `SelfRefComponentInfo` from a `ComponentInfo` and role map.
fn build_self_ref_component_info(
    info: &ComponentInfo,
    role_map: &std::collections::HashMap<String, u32>,
) -> Option<SelfRefComponentInfo> {
    role_map.get(&info.name).map(|&idx| {
        let has_routers = !info.entry_functions.is_empty() || !info.private_functions.is_empty();
        let local_type_names = collect_local_type_names(info);
        let imported_type_paths = collect_imported_type_paths(&info.imports);
        SelfRefComponentInfo::builder()
            .name(info.name.clone())
            .component_type_index(idx)
            .has_routers(has_routers)
            .entry_functions(info.entry_functions.clone())
            .install_functions(info.install_functions.clone())
            .local_type_names(local_type_names)
            .imported_type_paths(imported_type_paths)
            .build()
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
            "#[contract] does not accept any attributes. Error types are auto-discovered by genie.",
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

    // Generate all components with their infrastructure
    let processed_components = generate_all_components(
        &parsed.original_module,
        component_infos,
        contract_name,
        &component_type_names,
        &parsed.error_types,
        &parsed.event_types,
    )?;

    // Generate component traits for dynamic creation
    let component_names: Vec<String> = component_infos
        .iter()
        .filter(|info| !info.is_root)
        .map(|info| info.name.clone())
        .collect();
    let component_traits = generate_component_traits(&contract_name.to_string(), &component_names);

    // Generate contract-level infrastructure
    let contract_infra = generate_contract_infrastructure(contract_name, component_infos);

    // Generate contract reference types from Cargo.toml metadata (if present)
    let metadata = read_genie_metadata().unwrap_or_default();

    // Generate self-reference types for components within this contract
    // These allow type-safe references to components of the same contract instance
    // Components with entry points or private functions get embedded routers for convenience
    // Use role_map to get canonical component type indices (root is always 0)
    let role_map = build_role_map_and_components_metadata(contract_name, component_infos)
        .map_err(|err| Error::new(Span::call_site(), err.to_string()))?
        .role_map;
    let mut self_ref_component_infos: Vec<SelfRefComponentInfo> = component_infos
        .iter()
        .filter_map(|info| build_self_ref_component_info(info, &role_map))
        .collect();

    propagate_installation_return_type_import(component_infos, &mut self_ref_component_infos);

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

    // Generate outer-scope re-exports for consumer ergonomics
    let outer_scope_reexports = generate_outer_scope_reexports(
        &OuterScopeReexportContext::builder()
            .module_ident(module_ident.clone())
            .instance_names(metadata.instances.keys().cloned().collect())
            .has_implementation(metadata.implementation.is_some())
            .component_names(
                self_ref_component_infos
                    .iter()
                    .map(|c| c.name().to_string())
                    .collect(),
            )
            .build(),
    );

    Ok(quote! {
        #(#module_attrs)*
        #module_vis mod #module_ident {
            #![allow(clippy::unused_async)]

            extern crate alloc;

            // User-defined items (types, helpers, non-component modules, etc.)
            #(#passthrough_items)*

            #(#processed_components)*

            #component_traits

            #contract_infra

            // Self-reference types for components within this contract
            #self_ref_types

            #provider_component_refs
        }

        #outer_scope_reexports
    })
}

#[cfg(test)]
mod tests {
    use super::{collect_imported_type_paths, contract_macro_impl};
    use proc_macro2::TokenStream as TokenStream2;
    use quote::quote;
    use syn::parse_quote;

    #[test]
    fn collect_imported_type_paths_keeps_crate_super_and_self_prefixes() {
        let imports = vec![
            parse_quote!(
                use crate::foo::Bar;
            ),
            parse_quote!(
                use super::baz::Qux;
            ),
            parse_quote!(
                use self::quux::Quux;
            ),
            parse_quote!(
                use external_contract::types::Alpha;
            ),
        ];

        let imported_paths = collect_imported_type_paths(&imports);
        assert_eq!(
            imported_paths.get("Bar"),
            Some(&"crate::foo::Bar".to_string())
        );
        assert_eq!(
            imported_paths.get("Qux"),
            Some(&"super::baz::Qux".to_string())
        );
        assert_eq!(
            imported_paths.get("Quux"),
            Some(&"self::quux::Quux".to_string())
        );
        assert_eq!(
            imported_paths.get("Alpha"),
            Some(&"external_contract::types::Alpha".to_string())
        );
    }

    #[test]
    fn contract_macro_adds_unused_async_allow_to_generated_module() {
        let contract_module: syn::ItemMod = parse_quote! {
            pub mod lint_test {
                pub mod root {
                    use genie::{deploy, Result};

                    pub struct Root;

                    impl Root {
                        #[deploy]
                        pub async fn deploy() -> Result<Self> {
                            Ok(Self)
                        }
                    }
                }
            }
        };

        let result = contract_macro_impl(TokenStream2::new(), quote! { #contract_module });
        let output = result.to_string();

        assert!(
            syn::parse2::<syn::File>(result.clone()).is_ok(),
            "generated tokens should parse as valid Rust"
        );
        assert!(output.contains("pub mod lint_test"));
        assert!(output.contains("# ! [allow (clippy :: unused_async)]"));
    }
}
