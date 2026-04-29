//! Component-level code generation for the contract macro.
//!
//! This module handles generation of component-specific infrastructure:
//! - Entry point FFI wrappers for each component function
//! - Component routers (local, remote, callbacks)
//! - Component-level helper methods (client, context, callbacks)
//! - Installation request entry point for root components

use bon::Builder;
use proc_macro2::{Span, TokenStream as TokenStream2};
use quote::{format_ident, quote};
use std::collections::{HashMap, HashSet};
use syn::spanned::Spanned;
use syn::{
    FnArg, Item, ItemEnum, ItemMod, ItemStruct, ItemType, ItemUse, PatType, PathArguments,
    ReturnType, Type, UseTree,
};

use crate::abi_generation::{
    AbiContract, FunctionLists, InstallationContext, TypeMetadata, generate_module_abi,
    write_abi_to_target,
};
use crate::attribute_names::{
    CLIENT_SUFFIX, ENTRY_CALLBACKS_ROUTER_SUFFIX, ENTRY_ROUTER_SUFFIX, INSTALLATION_REQUEST,
};
use crate::contract_entry_point::get_arg_deserialization_from_function_info;
use crate::contract_macro::types::{ComponentInfo, SelfKind, StructField};
use gen_contract_metadata::abi::abi_v1::AbiEncoding;
use heck::ToUpperCamelCase;
use quote::ToTokens;

use super::contract::{
    RoleAssignmentArtifacts, build_role_map_and_components_metadata,
    generate_component_interface_trait, generate_roles_enum, generate_root_deployer,
};
use super::entry_points::{
    generate_async_result_handling, generate_async_result_handling_with_self_save,
    generate_result_processing, generate_result_processing_with_self_save,
};
use super::helpers::{
    generate_empty_struct_instance, generate_entry_point_name_with_install_and_deploy,
    generate_missing_component_derives, generate_module_cfg_attribute, pascal_ident_with_suffix,
};
use super::installers::generate_component_installer;
use super::routers::{
    RouterMethodSets, generate_callback_field, generate_callback_field_init,
    generate_configured_local_router_method, generate_configured_private_local_router_method,
    generate_configured_private_remote_router_method, generate_configured_remote_router_method,
    generate_local_router_method, generate_private_local_router_method,
    generate_private_remote_router_method, generate_remote_router_method,
    generate_router_structure,
};

use crate::contract_macro::validation::ROLE_ASSIGNMENT_MISSING_MSG;

fn parse_installation_request_return_type_path(
    return_type: &str,
    span: Span,
) -> Result<Option<(String, syn::Path, bool)>, syn::Error> {
    let return_type_ast: Type = syn::parse_str(return_type).map_err(|err| {
        syn::Error::new(
            span,
            format!("Failed to parse installation_request return type '{return_type}': {err}"),
        )
    })?;
    let Type::Path(type_path) = return_type_ast else {
        return Ok(None);
    };
    let return_type_path = type_path.path;
    let return_type_name = return_type_path
        .segments
        .last()
        .map(|segment| segment.ident.to_string())
        .unwrap_or_else(|| return_type.to_string());
    let has_path_arguments = return_type_path
        .segments
        .iter()
        .any(|segment| !matches!(segment.arguments, PathArguments::None));
    Ok(Some((
        return_type_name,
        return_type_path,
        has_path_arguments,
    )))
}

fn installation_return_type_span(component_info: &ComponentInfo) -> Option<Span> {
    let func = component_info.installation_request_function.as_ref()?;
    match &func.output {
        ReturnType::Type(_, ty) => Some(ty.span()),
        ReturnType::Default => None,
    }
}

fn use_tree_contains_ident(tree: &UseTree, ident: &str) -> bool {
    match tree {
        UseTree::Name(name) => name.ident == ident,
        UseTree::Rename(rename) => rename.rename == ident,
        UseTree::Path(path) => use_tree_contains_ident(&path.tree, ident),
        UseTree::Group(group) => group
            .items
            .iter()
            .any(|item| use_tree_contains_ident(item, ident)),
        UseTree::Glob(_) => false,
    }
}

fn root_exports_type_name(root_component: &ComponentInfo, type_name: &str) -> bool {
    root_component.struct_definitions.contains_key(type_name)
        || root_component.enum_definitions.contains_key(type_name)
        || root_component
            .type_alias_definitions
            .contains_key(type_name)
        || root_component.imports.iter().any(|item_use| {
            matches!(item_use.vis, syn::Visibility::Public(_))
                && use_tree_contains_ident(&item_use.tree, type_name)
        })
}

// =============================================================================
// Component Generation
// =============================================================================

/// Generate all components with their infrastructure.
///
/// This function iterates through each component in the contract and generates
/// the complete infrastructure including entry points, routers, and installers.
///
/// # Arguments
///
/// * `original_module` - The original contract module AST
/// * `component_infos` - Information about each component
/// * `contract_name` - Name of the contract
/// * `component_type_names` - Set of component type names
/// * `error_type_names` - List of error type identifiers
/// * `event_type_names` - List of event type identifiers
///
/// # Returns
///
/// A vector of token streams, one for each generated component module.
pub(crate) fn generate_all_components(
    original_module: &ItemMod,
    component_infos: &[ComponentInfo],
    contract_name: &str,
    component_type_names: &HashSet<String>,
    error_type_names: &[syn::Ident],
    event_type_names: &[syn::Ident],
) -> Result<Vec<TokenStream2>, syn::Error> {
    let mut generated_components = Vec::new();

    if let Some((_, items)) = &original_module.content {
        for item in items {
            if let Item::Mod(sub_module) = item
                && let Some(component_info) = component_infos
                    .iter()
                    .find(|info| sub_module.ident == info.name)
            {
                let generated = generate_component_with_infrastructure(
                    sub_module,
                    component_info,
                    contract_name,
                    component_infos,
                    component_type_names,
                    error_type_names,
                    event_type_names,
                )?;
                generated_components.push(generated);
            }
        }
    }

    Ok(generated_components)
}

/// Generate a single component with all its infrastructure.
///
/// This is the main function for component-level code generation.
/// It generates:
/// - Entry point FFI wrappers for all component functions
/// - Component routers (local, remote, callbacks)
/// - Component installers or root deployer
/// - Interface traits
/// - Helper methods (client, context, callbacks)
/// - ABI files
///
/// # Arguments
///
/// * `component_module` - The component's module AST
/// * `component_info` - Extracted information about the component
/// * `contract_name` - Name of the parent contract
/// * `all_component_infos` - Information about all components (for cross-references)
/// * `component_type_names` - Set of all component type names
/// * `error_type_names` - List of error type identifiers
/// * `event_type_names` - List of event type identifiers
///
/// # Returns
///
/// Token stream containing the complete generated component module.
pub(crate) fn generate_component_with_infrastructure(
    component_module: &ItemMod,
    component_info: &ComponentInfo,
    contract_name: &str,
    all_component_infos: &[ComponentInfo],
    component_type_names: &HashSet<String>,
    error_type_names: &[syn::Ident],
    event_type_names: &[syn::Ident],
) -> Result<TokenStream2, syn::Error> {
    let module_vis = &component_module.vis;
    let module_ident = &component_module.ident;
    let module_attrs = &component_module.attrs;

    // Preserve ALL original items from the module, injecting Borsh derives on the component struct
    let mut original_items = Vec::new();
    if let Some((_, items)) = &component_module.content {
        for item in items {
            // Check if this is the component struct that needs required derives
            if let Item::Struct(item_struct) = item
                && item_struct.ident == component_info.struct_name
            {
                // Generate any missing derives (Clone, BorshSerialize, BorshDeserialize)
                let additional_derives = generate_missing_component_derives(&item_struct.attrs);

                // If no derives need to be added, just use the original struct
                if additional_derives.is_empty() {
                    original_items.push(quote! { #item });
                } else {
                    // Clone the struct and prepend the additional derives
                    let mut modified_struct = item_struct.clone();
                    // Parse the additional derives and prepend them to attrs
                    let derive_attr: syn::Attribute = syn::parse_quote!(#additional_derives);
                    modified_struct.attrs.insert(0, derive_attr);
                    original_items.push(quote! { #modified_struct });
                }
            } else {
                original_items.push(quote! { #item });
            }
        }
    }

    // Generate component infrastructure
    let routers = generate_component_routers(component_info);
    let installer = if !component_info.is_root {
        generate_component_installer(
            &component_info.name,
            component_info,
            contract_name,
            all_component_infos,
        )
    } else {
        // Generate root deployer inside the root module
        generate_root_deployer(contract_name, component_info)
    };

    // Add roles enum to root component
    let roles_enum = if component_info.is_root {
        generate_roles_enum(contract_name, all_component_infos)
    } else {
        quote! {}
    };

    // Generate interface trait for this component
    let interface_trait = generate_component_interface_trait(component_info);

    // Generate entry point wrappers (includes installation_request if it exists and there are non-root components)
    let has_non_root_components = all_component_infos.iter().any(|info| !info.is_root);
    let entry_point_wrappers =
        generate_entry_point_wrappers(component_info, contract_name, has_non_root_components)?;

    // Generate ABI
    generate_component_abi(
        component_info,
        all_component_infos,
        contract_name,
        component_type_names,
        error_type_names,
        event_type_names,
    )?;

    // Generate client methods for component struct
    let root_has_entry_points = all_component_infos
        .iter()
        .find(|info| info.is_root)
        .is_some_and(|root| !root.entry_functions.is_empty() || !root.private_functions.is_empty());
    let has_entry_or_private_functions =
        !component_info.entry_functions.is_empty() || !component_info.private_functions.is_empty();
    let client_method = generate_component_client_method(
        &component_info.struct_name,
        contract_name,
        &component_info.name,
        has_entry_or_private_functions,
        root_has_entry_points,
    );

    // Generate context() method for component struct
    let context_method = generate_component_context_method(&component_info.struct_name);

    // Generate callbacks() method for component struct
    let callbacks_method = generate_component_callbacks_method(
        &component_info.struct_name,
        &component_info.name,
        !component_info.private_functions.is_empty(),
    );

    // Generate pub use statement for installation_request return type in root component
    // This re-exports the type so it can be imported by non-root components.
    // Combined with the `use super::root::{TypeName};` in non-root components,
    // this allows install functions to use just the type name (e.g., `Metadata`) instead of the full path.
    // Only generate if the return type is a qualified path (contains "::")
    // Skip if the return type is () (unit type) - no need to re-export it
    // If it's already a simple identifier, it's likely already imported and we don't need to re-export
    let installation_request_return_type_pub_use = if component_info.is_root
        && component_info.installation_request_function.is_some()
        && let Some(return_type_full) = component_info.root_installation_return_type.as_deref()
        && return_type_full != "()"  // Skip unit type
        && return_type_full.contains("::")
    // Only generate if it's a qualified path
    {
        let return_type_span =
            installation_return_type_span(component_info).unwrap_or_else(Span::call_site);
        if let Some((return_type_name, return_type_path, has_path_arguments)) =
            parse_installation_request_return_type_path(return_type_full, return_type_span)?
        {
            if has_path_arguments {
                quote! {}
            } else {
                let return_type_name_ident = format_ident!("{}", return_type_name);
                quote! {
                    // Auto-generated pub use statement for installation_request return type
                    // Re-exports the type so non-root components can import it via `use super::root::#return_type_name_ident;`
                    pub use #return_type_path as #return_type_name_ident;
                }
            }
        } else {
            quote! {}
        }
    } else {
        quote! {}
    };

    // Generate use statement for installation_request return type in non-root components with install functions
    // Skip if the return type is () (unit type) - install functions can omit the first parameter or use () explicitly
    let installation_request_return_type_use = if !component_info.is_root
        && !component_info.install_functions.is_empty()
        && let Some(root_component) = all_component_infos.iter().find(|info| info.is_root)
        && let Some(return_type) = root_component.root_installation_return_type.as_deref()
        && return_type != "()"
    // Skip unit type
    {
        let return_type_span = all_component_infos
            .iter()
            .find(|info| info.is_root)
            .and_then(installation_return_type_span)
            .unwrap_or_else(Span::call_site);
        if let Some((return_type_name, return_type_path, has_path_arguments)) =
            parse_installation_request_return_type_path(return_type, return_type_span)?
        {
            if has_path_arguments {
                quote! {}
            } else {
                let is_qualified_path = return_type_path.segments.len() > 1;
                let root_defines_type = root_exports_type_name(root_component, &return_type_name);
                if is_qualified_path || root_defines_type {
                    let return_type_ident = format_ident!("{}", return_type_name);
                    quote! {
                        // Auto-generated use statement for installation_request return type
                        use super::root::#return_type_ident;
                    }
                } else {
                    quote! {}
                }
            }
        } else {
            quote! {}
        }
    } else {
        quote! {}
    };

    Ok(quote! {
        #(#module_attrs)*
        #[allow(unexpected_cfgs)]
        #module_vis mod #module_ident {
            // Add entry point wrappers at the top of the module
            #(#entry_point_wrappers)*

            // Auto-generated pub use statement for installation_request return type (root component only)
            #installation_request_return_type_pub_use

            // Auto-generated use statement for installation_request return type (non-root components only)
            #installation_request_return_type_use

            // Preserve original module content
            #(#original_items)*

            // Add generated infrastructure
            #routers
            #installer
            #roles_enum
            #interface_trait
            #client_method
            #context_method
            #callbacks_method
        }
    })
}

// =============================================================================
// Entry Point Wrapper Generation
// =============================================================================

/// Generate entry point wrappers for all component functions.
fn generate_entry_point_wrappers(
    component_info: &ComponentInfo,
    _contract_name: &str,
    has_non_root_components: bool,
) -> Result<Vec<TokenStream2>, syn::Error> {
    let module_ident = format_ident!("{}", component_info.name);
    let mut entry_point_wrappers = Vec::new();

    // Validate root/non-root constraints
    if component_info.is_root {
        if !component_info.install_functions.is_empty() {
            return Err(syn::Error::new(
                module_ident.span(),
                "Root component cannot define #[install] functions; use #[deploy] on root only",
            ));
        }
        if component_info.deploy_functions.len() != 1 {
            return Err(syn::Error::new(
                module_ident.span(),
                "Root component must define exactly one #[deploy] function named `deploy`",
            ));
        }
        // installation_request is optional for root components
        // Skip generating entry point if there are no non-root components
    } else {
        if component_info.install_functions.len() != 1 {
            return Err(syn::Error::new(
                module_ident.span(),
                "Non-root component must define exactly one #[install] function named `install`",
            ));
        }
        if component_info.installation_request_function.is_some() {
            return Err(syn::Error::new(
                module_ident.span(),
                "Non-root component cannot define #[installation_request] function; only root components can handle installation requests",
            ));
        }
    }

    // Collect all functions that need entry points
    // Skip installation_request entry point if there are no non-root components
    let mut all_functions: Vec<_> = component_info
        .entry_functions
        .iter()
        .chain(component_info.private_functions.iter())
        .chain(component_info.install_functions.iter())
        .chain(component_info.deploy_functions.iter())
        .collect();

    // Only include installation_request if there are non-root components
    if has_non_root_components
        && let Some(ref installation_request_func) = component_info.installation_request_function
    {
        all_functions.push(installation_request_func);
    }

    for func_info in all_functions {
        let wrapper = generate_entry_point_wrapper(func_info, component_info)?;
        entry_point_wrappers.push(wrapper);
    }

    Ok(entry_point_wrappers)
}

/// Generate a single entry point wrapper for a function.
fn generate_entry_point_wrapper(
    func_info: &crate::contract_macro::types::FunctionInfo,
    component_info: &ComponentInfo,
) -> Result<TokenStream2, syn::Error> {
    let fn_name = &func_info.name;
    let struct_name = format_ident!("{}", component_info.struct_name);

    // Determine if this is an install, deploy, or installation_request function
    let is_install = component_info
        .install_functions
        .iter()
        .any(|f| f.name == *fn_name);
    let is_deploy = component_info
        .deploy_functions
        .iter()
        .any(|f| f.name == *fn_name);
    let is_installation_request = component_info
        .installation_request_function
        .as_ref()
        .is_some_and(|f| f.name == *fn_name);
    let is_install_or_deploy = is_install || is_deploy;

    let entry_point_str = if is_installation_request {
        None
    } else {
        Some(generate_entry_point_name_with_install_and_deploy(
            &component_info.name,
            fn_name,
            is_install,
            is_deploy,
        )?)
    };
    let entry_point_name = if let Some(ep_str) = &entry_point_str {
        format_ident!("{}", ep_str)
    } else {
        format_ident!("{}", INSTALLATION_REQUEST)
    };
    let entry_point_name_str =
        syn::LitStr::new(&entry_point_name.to_string(), entry_point_name.span());
    let module_name_str = syn::LitStr::new(&component_info.name, entry_point_name.span());

    // Handle installation_request specially - it receives ComponentTypeIndex, not the component type enum
    let (arg_deserialization, param_names, function_call_prep) = if is_installation_request {
        // For installation_request, we need to:
        // 1. Deserialize ComponentTypeIndex
        // 2. Convert it to the component type enum
        // 3. Call the function with the component type enum

        // Create synthetic parameter for ComponentTypeIndex
        let role_type: Type = syn::parse_quote! { ::genie::ComponentTypeIndex };
        let role_pat: syn::Pat = syn::parse_quote! { component_type_index };
        let role_fn_arg = FnArg::Typed(PatType {
            attrs: vec![],
            pat: Box::new(role_pat),
            colon_token: Default::default(),
            ty: Box::new(role_type),
        });

        let arg_deserialization = get_arg_deserialization_from_function_info(
            &[role_fn_arg],
            &entry_point_name_str,
            &module_name_str,
        );

        // Convert ComponentTypeIndex to component type enum and prepare function call
        let component_type_str = component_info.root_role_type.as_deref().ok_or_else(|| {
            syn::Error::new(
                fn_name.span(),
                "ComponentType not found for installation_request function",
            )
        })?;
        let component_type_ident: Type = syn::parse_str(component_type_str).map_err(|e| {
            syn::Error::new(
                fn_name.span(),
                format!("Failed to parse ComponentType '{component_type_str}': {e}"),
            )
        })?;

        let function_call_prep = quote! {
            let component_type: #component_type_ident = match core::convert::TryInto::try_into(component_type_index) {
                Ok(component_type) => component_type,
                Err(()) => {
                    ::genie::ExecutionContext::debug_message(
                        &format!("> {}::{} invalid component_type_index", #module_name_str, #entry_point_name_str),
                    );
                    return 1;
                }
            };
        };

        let param_names = vec![quote! { component_type }];

        (arg_deserialization, param_names, function_call_prep)
    } else {
        // Normal function handling
        let arg_deserialization = get_arg_deserialization_from_function_info(
            &func_info.inputs,
            &entry_point_name_str,
            &module_name_str,
        );

        // For normal functions, only allow simple identifiers for call-site generation
        let mut param_names = Vec::new();
        for input in &func_info.inputs {
            if let FnArg::Typed(PatType { pat, .. }) = input {
                if let syn::Pat::Ident(pat_ident) = pat.as_ref() {
                    if pat_ident.by_ref.is_some() || pat_ident.mutability.is_some() {
                        return Err(syn::Error::new_spanned(
                            pat,
                            "Entry point parameters must be plain identifiers (no `ref` or `mut`)",
                        ));
                    }
                    let ident = &pat_ident.ident;
                    param_names.push(quote! { #ident });
                } else {
                    return Err(syn::Error::new_spanned(
                        pat,
                        "Entry point parameters must be simple identifiers (no destructuring or patterns)",
                    ));
                }
            }
        }

        (arg_deserialization, param_names, quote! {})
    };

    // Generate cfg attribute for conditional compilation
    let cfg_attr = generate_module_cfg_attribute(&component_info.name);

    // Determine storage management requirements
    let uses_self = func_info.self_kind != SelfKind::None;
    let has_storage_fields =
        !component_info.is_unit_struct && !component_info.struct_fields.is_empty();
    let needs_storage_management = uses_self && has_storage_fields;
    let needs_final_save = func_info.self_kind == SelfKind::RefMut && has_storage_fields;

    // Generate instance construction
    let instance_creation = generate_instance_creation(
        uses_self,
        has_storage_fields,
        &struct_name,
        &component_info.struct_fields,
        component_info.is_unit_struct,
        func_info.self_kind,
    );

    // Generate self pointer setup and callbacks
    let self_ptr_setup = generate_self_ptr_setup(
        needs_storage_management,
        needs_final_save,
        &struct_name,
        &component_info.struct_fields,
        func_info.self_kind,
    );

    // Generate cleanup code
    let self_ptr_cleanup = if needs_storage_management {
        quote! {
            ::genie::ExecutionContext::clear_self_ptr();
            ::genie::ExecutionContext::clear_callbacks();
        }
    } else {
        quote! {}
    };

    // Generate wrapper based on whether function is async
    let wrapper_generation_flags = WrapperGenerationFlags::builder()
        .uses_self(uses_self)
        .needs_storage_management(needs_storage_management)
        .needs_final_save(needs_final_save)
        .is_install_or_deploy(is_install_or_deploy)
        .build();

    if func_info.is_async {
        Ok(generate_async_entry_point_wrapper(
            &cfg_attr,
            &entry_point_name,
            &entry_point_name_str,
            &module_name_str,
            &arg_deserialization,
            &instance_creation,
            &self_ptr_setup,
            &self_ptr_cleanup,
            &struct_name,
            fn_name,
            &param_names,
            &function_call_prep,
            wrapper_generation_flags,
            component_info,
        ))
    } else {
        Ok(generate_sync_entry_point_wrapper(
            &cfg_attr,
            &entry_point_name,
            &entry_point_name_str,
            &module_name_str,
            &arg_deserialization,
            &instance_creation,
            &self_ptr_setup,
            &self_ptr_cleanup,
            &struct_name,
            fn_name,
            &param_names,
            &function_call_prep,
            wrapper_generation_flags,
            component_info,
        ))
    }
}

/// Generate instance creation code for entry point wrappers.
fn generate_instance_creation(
    uses_self: bool,
    has_storage_fields: bool,
    struct_name: &syn::Ident,
    struct_fields: &[StructField],
    is_unit_struct: bool,
    self_kind: SelfKind,
) -> TokenStream2 {
    if !uses_self {
        return quote! {};
    }

    if has_storage_fields {
        generate_instance_construction(
            struct_name,
            struct_fields,
            true, // Always mutable when we have storage management
            is_unit_struct,
        )
    } else {
        let needs_mut = self_kind == SelfKind::RefMut;
        generate_empty_struct_instance(struct_name, needs_mut, is_unit_struct)
    }
}

/// Generate self pointer setup code.
fn generate_self_ptr_setup(
    needs_storage_management: bool,
    _needs_final_save: bool,
    struct_name: &syn::Ident,
    struct_fields: &[StructField],
    self_kind: SelfKind,
) -> TokenStream2 {
    if !needs_storage_management {
        return quote! {};
    }

    let prologue = generate_prologue_callback(struct_name, struct_fields);
    let epilogue_setup = if self_kind == SelfKind::RefMut {
        let epilogue = generate_epilogue_callback(struct_name, struct_fields);
        quote! { #epilogue }
    } else {
        quote! {}
    };

    quote! {
        ::genie::ExecutionContext::set_self_ptr(&mut instance);
        #prologue
        #epilogue_setup
    }
}

#[derive(Builder, Clone, Copy)]
struct WrapperGenerationFlags {
    uses_self: bool,
    needs_storage_management: bool,
    needs_final_save: bool,
    is_install_or_deploy: bool,
}

/// Generate async entry point wrapper.
#[expect(clippy::too_many_arguments)]
fn generate_async_entry_point_wrapper(
    cfg_attr: &TokenStream2,
    entry_point_name: &syn::Ident,
    entry_point_name_str: &syn::LitStr,
    module_name_str: &syn::LitStr,
    arg_deserialization: &TokenStream2,
    instance_creation: &TokenStream2,
    self_ptr_setup: &TokenStream2,
    self_ptr_cleanup: &TokenStream2,
    struct_name: &syn::Ident,
    fn_name: &syn::Ident,
    param_names: &[proc_macro2::TokenStream],
    function_call_prep: &TokenStream2,
    wrapper_generation_flags: WrapperGenerationFlags,
    component_info: &ComponentInfo,
) -> TokenStream2 {
    let function_call = if wrapper_generation_flags.uses_self {
        quote! {
            let fut = instance.#fn_name(#(#param_names),*);
        }
    } else if param_names.is_empty() {
        quote! {
            let fut = #struct_name::#fn_name();
        }
    } else {
        quote! {
            let fut = #struct_name::#fn_name(#(#param_names),*);
        }
    };

    let final_storage_save_async = if wrapper_generation_flags.needs_final_save {
        generate_storage_saving_via_ptr(struct_name, &component_info.struct_fields)
    } else {
        quote! {}
    };

    let async_cleanup_and_save = if wrapper_generation_flags.needs_storage_management {
        if wrapper_generation_flags.needs_final_save {
            quote! {
                #final_storage_save_async
                #self_ptr_cleanup
            }
        } else {
            self_ptr_cleanup.clone()
        }
    } else {
        quote! {}
    };

    let async_result_handling = if wrapper_generation_flags.is_install_or_deploy {
        generate_async_result_handling_with_self_save(
            entry_point_name,
            &component_info.name,
            &component_info.struct_fields,
        )
    } else {
        generate_async_result_handling(
            entry_point_name,
            &component_info.name,
            async_cleanup_and_save,
        )
    };

    quote! {
        #cfg_attr
        #[unsafe(link_section = ".text.init")]
        #[unsafe(no_mangle)]
        #[allow(clippy::not_unsafe_ptr_arg_deref)]
        pub unsafe extern "C" fn #entry_point_name(arg_len: i32, arg_bytes: *const u8, const_execution_metadata_len: i32, const_execution_metadata_bytes: *const u8) -> u32 {
            use alloc::format;
            use core::future::Future;
            use core::task::{Context, Poll};
            use ::genie::futures_task::noop_waker_ref;
            use ::genie::pin_utils::pin_mut;

            let const_execution_metadata = unsafe {
                ::genie::c_arg_bytes_to_slice(const_execution_metadata_len, const_execution_metadata_bytes)
            };
            ::genie::init_execution_ctx(const_execution_metadata);
            ::genie::ExecutionContext::debug_message(
                &format!("> {}::{} set up execution context", #module_name_str, #entry_point_name_str),
            );

            #arg_deserialization
            #function_call_prep
            #instance_creation
            #self_ptr_setup
            #function_call
            #async_result_handling
        }
    }
}

/// Generate sync entry point wrapper.
#[expect(clippy::too_many_arguments)]
fn generate_sync_entry_point_wrapper(
    cfg_attr: &TokenStream2,
    entry_point_name: &syn::Ident,
    entry_point_name_str: &syn::LitStr,
    module_name_str: &syn::LitStr,
    arg_deserialization: &TokenStream2,
    instance_creation: &TokenStream2,
    self_ptr_setup: &TokenStream2,
    self_ptr_cleanup: &TokenStream2,
    struct_name: &syn::Ident,
    fn_name: &syn::Ident,
    param_names: &[proc_macro2::TokenStream],
    function_call_prep: &TokenStream2,
    wrapper_generation_flags: WrapperGenerationFlags,
    component_info: &ComponentInfo,
) -> TokenStream2 {
    let function_call = if wrapper_generation_flags.uses_self {
        quote! {
            let res = instance.#fn_name(#(#param_names),*);
        }
    } else if param_names.is_empty() {
        quote! {
            let res = #struct_name::#fn_name();
        }
    } else {
        quote! {
            let res = #struct_name::#fn_name(#(#param_names),*);
        }
    };

    let result_processing = if wrapper_generation_flags.is_install_or_deploy {
        generate_result_processing_with_self_save(&component_info.struct_fields)
    } else {
        generate_result_processing()
    };

    let final_storage_save_sync = if wrapper_generation_flags.needs_final_save {
        generate_storage_saving(&component_info.struct_fields)
    } else {
        quote! {}
    };

    let sync_cleanup_and_save = if wrapper_generation_flags.needs_storage_management {
        if wrapper_generation_flags.needs_final_save {
            quote! {
                #self_ptr_cleanup
                #final_storage_save_sync
            }
        } else {
            self_ptr_cleanup.clone()
        }
    } else {
        quote! {}
    };

    quote! {
        #cfg_attr
        #[unsafe(link_section = ".text.init")]
        #[unsafe(no_mangle)]
        #[allow(clippy::not_unsafe_ptr_arg_deref)]
        pub unsafe extern "C" fn #entry_point_name(arg_len: i32, arg_bytes: *const u8, const_execution_metadata_len: i32, const_execution_metadata_bytes: *const u8) -> u32 {
            use alloc::format;

            let const_execution_metadata = unsafe {
                ::genie::c_arg_bytes_to_slice(const_execution_metadata_len, const_execution_metadata_bytes)
            };
            ::genie::init_execution_ctx(const_execution_metadata);
            ::genie::ExecutionContext::debug_message(
                &format!("> {}::{} set up execution context", #module_name_str, #entry_point_name_str),
            );

            #arg_deserialization
            #function_call_prep
            #instance_creation
            #self_ptr_setup
            #function_call
            #sync_cleanup_and_save

            ::genie::ExecutionContext::debug_message(
                &format!("> {}::{} tear down execution context", #module_name_str, #entry_point_name_str),
            );
            #result_processing
        }
    }
}

// =============================================================================
// Installation Request Entry Point
// =============================================================================

// =============================================================================
// ABI Generation
// =============================================================================

/// Generate ABI for a component.
fn generate_component_abi(
    component_info: &ComponentInfo,
    all_component_infos: &[ComponentInfo],
    contract_name: &str,
    component_type_names: &HashSet<String>,
    error_type_names: &[syn::Ident],
    event_type_names: &[syn::Ident],
) -> Result<(), syn::Error> {
    let RoleAssignmentArtifacts {
        role_map,
        components_enum_metadata,
    } = build_role_map_and_components_metadata(contract_name, all_component_infos)
        .map_err(|err| syn::Error::new(Span::call_site(), err.to_string()))?;

    let component_type_index = *role_map.get(&component_info.name).ok_or_else(|| {
        syn::Error::new(
            format_ident!("{}", component_info.name).span(),
            ROLE_ASSIGNMENT_MISSING_MSG,
        )
    })?;

    // Only generate installation_request ABI if:
    // 1. This is the root component
    // 2. There are non-root components
    // 3. The installation_request function exists
    let has_installation_request = component_info.is_root
        && all_component_infos.iter().any(|info| !info.is_root)
        && component_info.installation_request_function.is_some();

    let root_component = all_component_infos.iter().find(|info| info.is_root);
    let root_installation_return_type =
        root_component.and_then(|info| info.root_installation_return_type.as_deref());

    // Build ABI type maps with cross-component type resolution
    let abi_type_maps = build_abi_type_maps(
        component_info,
        root_component,
        root_installation_return_type,
    );

    // Build self-ref types map: PascalCase type name -> component type index
    let self_ref_types: HashMap<String, u32> = all_component_infos
        .iter()
        .filter_map(|info| {
            role_map
                .get(&info.name)
                .map(|&idx| (info.name.to_upper_camel_case(), idx))
        })
        .collect();

    let abi_output = generate_module_abi(
        FunctionLists {
            entry_functions: &component_info.entry_functions,
            private_functions: &component_info.private_functions,
            install_functions: &component_info.install_functions,
            deploy_functions: &component_info.deploy_functions,
        },
        InstallationContext {
            has_installation_request,
            contract_role_type: component_info.root_role_type.as_deref(),
            root_installation_return_type,
        },
        TypeMetadata {
            struct_definitions: &abi_type_maps.struct_definitions,
            enum_definitions: &abi_type_maps.enum_definitions,
            type_alias_definitions: &abi_type_maps.type_alias_definitions,
            imports: &abi_type_maps.imports,
            component_type_names,
            contract_components_enum: components_enum_metadata,
            error_type_names,
            event_type_names,
            self_ref_types: &self_ref_types,
            struct_name: &component_info.struct_name,
            struct_fields: &component_info.struct_fields,
        },
    )?;

    let abi_contract = AbiContract {
        contract_name: contract_name.into(),
        encoding: AbiEncoding::Borsh,
        module_name: component_info.name.clone().into(),
        component_type_index: component_type_index.into(),
        methods: abi_output.methods,
        types: abi_output.types,
        errors: abi_output.errors,
        events: abi_output.events,
        storage: abi_output.storage,
    };

    write_abi_to_target(
        &abi_contract,
        contract_name,
        &component_info.name,
        &abi_output.unresolved_types,
    )?;

    Ok(())
}

struct AbiTypeMaps {
    struct_definitions: HashMap<String, ItemStruct>,
    enum_definitions: HashMap<String, ItemEnum>,
    type_alias_definitions: HashMap<String, ItemType>,
    imports: Vec<ItemUse>,
}

/// Build ABI type maps with cross-component type resolution.
fn build_abi_type_maps(
    component_info: &ComponentInfo,
    root_component: Option<&ComponentInfo>,
    root_installation_return_type: Option<&str>,
) -> AbiTypeMaps {
    let mut abi_struct_definitions = component_info.struct_definitions.clone();
    let mut abi_enum_definitions = component_info.enum_definitions.clone();
    let mut abi_type_alias_definitions = component_info.type_alias_definitions.clone();
    let mut abi_imports = component_info.imports.clone();

    if !component_info.is_root
        && let (Some(root_comp), Some(type_name)) = (root_component, root_installation_return_type)
    {
        if let Some(definition) = root_comp.struct_definitions.get(type_name) {
            abi_struct_definitions.insert(type_name.to_string(), definition.clone());
        }
        if let Some(definition) = root_comp.enum_definitions.get(type_name) {
            abi_enum_definitions.insert(type_name.to_string(), definition.clone());
        }
        if let Some(definition) = root_comp.type_alias_definitions.get(type_name) {
            abi_type_alias_definitions.insert(type_name.to_string(), definition.clone());
        }

        if let Some(return_ident) = last_type_ident(type_name) {
            let mut seen = HashSet::<String>::new();
            for item in &abi_imports {
                seen.insert(item.to_token_stream().to_string());
            }

            for item_use in &root_comp.imports {
                if use_item_mentions_ident(item_use, &return_ident) {
                    let key = item_use.to_token_stream().to_string();
                    if seen.insert(key) {
                        abi_imports.push(item_use.clone());
                    }
                }
            }
        }
    }

    AbiTypeMaps {
        struct_definitions: abi_struct_definitions,
        enum_definitions: abi_enum_definitions,
        type_alias_definitions: abi_type_alias_definitions,
        imports: abi_imports,
    }
}

// =============================================================================
// Component Routers
// =============================================================================

/// Generate routers for a component.
fn generate_component_routers(component_info: &ComponentInfo) -> TokenStream2 {
    let mut routers = Vec::new();

    if !component_info.entry_functions.is_empty() || !component_info.private_functions.is_empty() {
        let entry_router = generate_entry_router_for_component(component_info);
        routers.push(entry_router);
    }

    quote! {
        #(#routers)*
    }
}

/// Generate entry router for a component.
fn generate_entry_router_for_component(component_info: &ComponentInfo) -> TokenStream2 {
    let component_name = &component_info.name;
    let module_name = component_name.as_str();

    let mut local_methods: Vec<TokenStream2> = component_info
        .entry_functions
        .iter()
        .filter(|func| !func.is_async)
        .map(|func| generate_local_router_method(func, module_name))
        .collect();

    let mut remote_methods: Vec<TokenStream2> = component_info
        .entry_functions
        .iter()
        .map(|func| generate_remote_router_method(func, module_name))
        .collect();

    let mut configured_local_methods: Vec<TokenStream2> = component_info
        .entry_functions
        .iter()
        .filter(|func| !func.is_async)
        .map(|func| generate_configured_local_router_method(func, module_name))
        .collect();

    let mut configured_remote_methods: Vec<TokenStream2> = component_info
        .entry_functions
        .iter()
        .map(|func| generate_configured_remote_router_method(func, module_name))
        .collect();

    let private_local_methods: Vec<TokenStream2> = component_info
        .private_functions
        .iter()
        .filter(|func| !func.is_async)
        .map(|func| generate_private_local_router_method(func, module_name))
        .collect();

    let private_remote_methods: Vec<TokenStream2> = component_info
        .private_functions
        .iter()
        .map(|func| generate_private_remote_router_method(func, module_name))
        .collect();

    let configured_private_local_methods: Vec<TokenStream2> = component_info
        .private_functions
        .iter()
        .filter(|func| !func.is_async)
        .map(|func| generate_configured_private_local_router_method(func, module_name))
        .collect();

    let configured_private_remote_methods: Vec<TokenStream2> = component_info
        .private_functions
        .iter()
        .map(|func| generate_configured_private_remote_router_method(func, module_name))
        .collect();

    let callbacks_fields: Vec<TokenStream2> = component_info
        .private_functions
        .iter()
        .map(generate_callback_field)
        .collect();

    let callbacks_field_inits: Vec<TokenStream2> = component_info
        .private_functions
        .iter()
        .map(|func| generate_callback_field_init(func, component_name))
        .collect();

    local_methods.extend(private_local_methods);
    remote_methods.extend(private_remote_methods);
    configured_local_methods.extend(configured_private_local_methods);
    configured_remote_methods.extend(configured_private_remote_methods);

    generate_router_structure(
        component_name,
        "Entry",
        RouterMethodSets::builder()
            .local_methods(local_methods)
            .remote_methods(remote_methods)
            .configured_local_methods(configured_local_methods)
            .configured_remote_methods(configured_remote_methods)
            .callbacks_fields(callbacks_fields)
            .callbacks_field_inits(callbacks_field_inits)
            .build(),
    )
}

// =============================================================================
// Component Helper Methods
// =============================================================================

/// Generate client methods for component struct.
///
/// Generates three client methods:
/// - `client(dest)` - component-scoped client returning only this component type's router
/// - `contract_client(dest)` - full contract client with access to all component routers
/// - `root_client()` - convenience method for accessing the root component (if root has entry points)
fn generate_component_client_method(
    struct_name: &str,
    contract_name: &str,
    component_module_name: &str,
    has_entry_or_private_functions: bool,
    root_has_entry_points: bool,
) -> TokenStream2 {
    if struct_name.is_empty() {
        return quote! {};
    }

    let struct_ident = format_ident!("{}", struct_name);
    let client_name = pascal_ident_with_suffix(contract_name, CLIENT_SUFFIX);
    let component_module_ident = format_ident!("{}", component_module_name);
    let router_name = pascal_ident_with_suffix(component_module_name, ENTRY_ROUTER_SUFFIX);

    let root_client_method = if root_has_entry_points {
        quote! {
            /// Get a client for communicating with the root component.
            ///
            /// This is a convenience method that automatically targets the root component
            /// of this contract. Equivalent to `Self::contract_client(Self::root_component()).root`.
            ///
            /// # Returns
            /// The root component's entry router
            pub fn root_client() -> super::root::RootEntryRouter {
                let root_id = ::genie::prelude::Component::current_operation_context().to.root_component_id();
                super::#client_name::new(root_id).root
            }
        }
    } else {
        quote! {}
    };

    let client_method = if has_entry_or_private_functions {
        quote! {
            /// Get a component-scoped client for communicating with the same component type
            /// at the destination.
            ///
            /// This returns a router for the current component type only, enabling calls
            /// to other instances of this same component type (on the same or different entities).
            ///
            /// For cross-component calls (calling different component types), use
            /// [`Self::contract_client`] instead.
            ///
            /// # Arguments
            /// * `dest` - The target component ID to communicate with
            ///
            /// # Returns
            /// The component's entry router for the destination
            pub fn client(dest: ::genie::GvmComponentId) -> super::#component_module_ident::#router_name {
                super::#component_module_ident::#router_name::new(dest)
            }
        }
    } else {
        quote! {}
    };

    quote! {
        impl #struct_ident {
            #client_method

            /// Get a full contract client for communicating with any component type
            /// at the destination.
            ///
            /// This returns a client with access to all component routers (root, holder,
            /// issuer, etc.), enabling cross-component calls.
            ///
            /// # Arguments
            /// * `dest` - The target component ID to communicate with
            ///
            /// # Returns
            /// A contract client configured for the destination component
            pub fn contract_client(dest: ::genie::GvmComponentId) -> super::#client_name {
                super::#client_name::new(dest)
            }

            #root_client_method
        }
    }
}

/// Generate context() associated function for component struct.
fn generate_component_context_method(struct_name: &str) -> TokenStream2 {
    if struct_name.is_empty() {
        return quote! {};
    }

    let struct_ident = format_ident!("{}", struct_name);

    quote! {
        impl #struct_ident {
            /// Get the current operation context.
            ///
            /// This is an associated function that can be called as `Self::context()`.
            ///
            /// # Returns
            /// The current operation context containing origin, destination, and permissions
            pub fn context() -> ::genie::CurrentOperationContext {
                ::genie::prelude::Component::current_operation_context()
            }

            /// Get the root component ID for this contract.
            ///
            /// This is an associated function that can be called as `Self::root_component()`.
            ///
            /// # Returns
            /// The component ID of the root component
            pub fn root_component() -> ::genie::GvmComponentId {
                ::genie::prelude::Component::current_operation_context().to.root_component_id()
            }

            /// Get the owner of this component.
            ///
            /// This is an associated function that can be called as `Self::owner()`.
            ///
            /// The owner is the `ComponentOwner` (either a `Signer`, another `Component`,
            /// or `Canonical`)
            /// that owns and controls this component instance. The owner can call methods
            /// marked with `#[owner]`.
            ///
            /// # Returns
            /// `Some(ComponentOwner)` if this component has an owner, `None` if it has no owner
            pub fn owner() -> Option<genie::ComponentOwner> {
                ::genie::prelude::Component::get_owner()
            }

            /// Set this component type's default route to `route_to`.
            ///
            /// This is a convenience wrapper around
            /// `::genie::prelude::Component::set_default_route(route_to)`.
            pub async fn set_default_route(route_to: ::genie::GvmComponentId) -> ::genie::Result<()> {
                ::genie::prelude::Component::set_default_route(route_to).await
            }

            /// Get this component type's default route for `gvm_contract`.
            ///
            /// This is a convenience wrapper around
            /// `::genie::prelude::Component::get_default_route(gvm_contract)`.
            pub async fn get_default_route(
                gvm_contract: ::genie::GvmContract
            ) -> ::genie::Result<Option<::genie::GvmComponentIndex>> {
                ::genie::prelude::Component::get_default_route(gvm_contract).await
            }

            /// Remove this component type's default route for `gvm_contract`.
            ///
            /// This is a convenience wrapper around
            /// `::genie::prelude::Component::remove_default_route(gvm_contract)`.
            pub async fn remove_default_route(
                gvm_contract: ::genie::GvmContract
            ) -> ::genie::Result<()> {
                ::genie::prelude::Component::remove_default_route(gvm_contract).await
            }
        }
    }
}

/// Generate callbacks() method for component struct.
fn generate_component_callbacks_method(
    struct_name: &str,
    component_name: &str,
    has_private_methods: bool,
) -> TokenStream2 {
    if struct_name.is_empty() || !has_private_methods {
        return quote! {};
    }

    let struct_ident = format_ident!("{}", struct_name);
    let callbacks_router_name =
        pascal_ident_with_suffix(component_name, ENTRY_CALLBACKS_ROUTER_SUFFIX);

    quote! {
        impl #struct_ident {
            /// Get the callbacks router for this component.
            ///
            /// Returns the typed callbacks for all `#[private]` methods on this component.
            /// Use these when registering error/success callbacks for async operations.
            ///
            /// This is an associated function (not a method) because the router
            /// is stateless and doesn't require access to component state.
            ///
            /// # Example
            /// ```ignore
            /// Self::contract_client(destination)
            ///     .holder
            ///     .remote
            ///     .receive(amount)
            ///     .spawn()
            ///     .on_error(Self::callbacks().handle_receive_failure);
            /// ```
            pub fn callbacks() -> #callbacks_router_name {
                #callbacks_router_name::new()
            }
        }
    }
}

// =============================================================================
// Storage Helper Functions
// =============================================================================

/// Generate instance construction by loading entire struct from storage.
fn generate_instance_construction(
    struct_name_ident: &syn::Ident,
    fields: &[StructField],
    mutable: bool,
    is_unit_struct: bool,
) -> TokenStream2 {
    if fields.is_empty() {
        generate_empty_struct_instance(struct_name_ident, mutable, is_unit_struct)
    } else if mutable {
        quote! {
            let mut instance = match ::genie::prelude::Storage::load_self::<#struct_name_ident>() {
                Ok(v) => v,
                Err(e) => {
                    let error_msg = alloc::format!("Failed to load component state: {:?}", e);
                    ::genie::ExecutionContext::panic_during_initialization(&error_msg);
                }
            };
        }
    } else {
        quote! {
            let instance = match ::genie::prelude::Storage::load_self::<#struct_name_ident>() {
                Ok(v) => v,
                Err(e) => {
                    let error_msg = alloc::format!("Failed to load component state: {:?}", e);
                    ::genie::ExecutionContext::panic_during_initialization(&error_msg);
                }
            };
        }
    }
}

/// Generate storage saving code for the entire struct.
fn generate_storage_saving(fields: &[StructField]) -> TokenStream2 {
    if fields.is_empty() {
        return quote! {};
    }
    quote! {
        if let Err(e) = ::genie::prelude::Storage::save_self(&instance) {
            let error_msg = alloc::format!("Failed to save component state: {:?}", e);
            ::genie::ExecutionContext::panic_during_initialization(&error_msg);
        }
    }
}

/// Generate storage saving code using self pointer (for async methods).
fn generate_storage_saving_via_ptr(
    struct_name_ident: &syn::Ident,
    fields: &[StructField],
) -> TokenStream2 {
    if fields.is_empty() {
        return quote! {};
    }
    quote! {
        ::genie::ExecutionContext::save_self_via_ptr::<#struct_name_ident>();
    }
}

/// Generate prologue callback setup.
fn generate_prologue_callback(
    struct_name_ident: &syn::Ident,
    fields: &[StructField],
) -> TokenStream2 {
    if fields.is_empty() {
        return quote! {
            ::genie::ExecutionContext::set_prologue(|| Ok(()));
        };
    }
    quote! {
        ::genie::ExecutionContext::setup_prologue::<#struct_name_ident>();
    }
}

/// Generate epilogue callback setup.
fn generate_epilogue_callback(
    struct_name_ident: &syn::Ident,
    fields: &[StructField],
) -> TokenStream2 {
    if fields.is_empty() {
        return quote! {
            ::genie::ExecutionContext::set_epilogue(|| Ok(()));
        };
    }
    quote! {
        ::genie::ExecutionContext::setup_epilogue::<#struct_name_ident>();
    }
}

// =============================================================================
// Utility Functions
// =============================================================================

/// Extracts the final identifier from a type path string.
fn last_type_ident(type_name: &str) -> Option<String> {
    let parsed = syn::parse_str::<Type>(type_name).ok()?;
    let Type::Path(type_path) = parsed else {
        return None;
    };
    type_path
        .path
        .segments
        .last()
        .map(|segment| segment.ident.to_string())
}

/// Check if a use item mentions a specific identifier.
fn use_item_mentions_ident(item_use: &ItemUse, ident: &str) -> bool {
    use_tree_mentions_ident(&item_use.tree, ident)
}

/// Check if a use tree mentions a specific identifier.
fn use_tree_mentions_ident(tree: &UseTree, ident: &str) -> bool {
    match tree {
        UseTree::Name(name) => name.ident == ident,
        UseTree::Rename(rename) => rename.ident == ident || rename.rename == ident,
        UseTree::Group(group) => group
            .items
            .iter()
            .any(|t| use_tree_mentions_ident(t, ident)),
        UseTree::Path(path) => use_tree_mentions_ident(&path.tree, ident),
        UseTree::Glob(_) => false,
    }
}
