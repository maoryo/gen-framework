//! Helper utilities for code generation.
//!
//! This module provides common utilities used across all generation submodules:
//! - Naming conventions (PascalCase conversion, suffix generation)
//! - Instance construction code
//! - Parameter extraction and serialization
//! - Storage management code generation

use std::collections::HashMap;

use heck::AsPascalCase;
use proc_macro2::Span;
use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};
use syn::{FnArg, Ident, Type};

use crate::contract_macro::types::ComponentInfo;
use crate::contract_macro::validation::ROLE_ASSIGNMENT_MISSING_MSG;

// =============================================================================
// Naming Conventions
// =============================================================================

/// Converts a string to PascalCase with a suffix and returns it as an identifier.
///
/// # Example
/// ```ignore
/// let ident = pascal_ident_with_suffix("my_component", "Client");
/// // Returns: MyComponentClient
/// ```
pub(crate) fn pascal_ident_with_suffix(name: &str, suffix: &str) -> Ident {
    format_ident!("{}{}", AsPascalCase(name).to_string(), suffix)
}

/// Converts a string to PascalCase and returns it as an identifier.
///
/// # Example
/// ```ignore
/// let ident = pascal_ident("my_component");
/// // Returns: MyComponent
/// ```
pub(crate) fn pascal_ident(name: &str) -> Ident {
    format_ident!("{}", AsPascalCase(name).to_string())
}

// =============================================================================
// Instance Construction
// =============================================================================

/// Generate instance creation code for a struct with no storage fields.
///
/// Handles both true unit structs (`struct X;`) and empty braced structs (`struct X {}`),
/// generating the appropriate Rust syntax for each.
///
/// # Arguments
/// * `struct_name_ident` - The struct identifier
/// * `mutable` - Whether to generate `let mut instance` vs `let instance`
/// * `is_unit_struct` - True for `struct X;`, false for `struct X {}`
pub(crate) fn generate_empty_struct_instance(
    struct_name_ident: &Ident,
    mutable: bool,
    is_unit_struct: bool,
) -> TokenStream2 {
    if is_unit_struct {
        // True unit struct (struct X;): use X
        if mutable {
            quote! { let mut instance = #struct_name_ident; }
        } else {
            quote! { let instance = #struct_name_ident; }
        }
    } else if mutable {
        quote! { let mut instance = #struct_name_ident {}; }
    } else {
        quote! { let instance = #struct_name_ident {}; }
    }
}

// =============================================================================
// Role Index Lookup
// =============================================================================

/// Looks up the role index for a component and converts it to a u8 discriminant.
pub(crate) fn role_discriminant_u8(
    role_map: &HashMap<String, u32>,
    info: &ComponentInfo,
) -> Result<u8, String> {
    let component_type_index = role_map
        .get(&info.name)
        .ok_or_else(|| ROLE_ASSIGNMENT_MISSING_MSG.to_string())?;

    (*component_type_index).try_into().map_err(|_| {
        format!(
            "Role index {} for component '{}' must fit in u8 (max 255) for Components enum discriminant",
            component_type_index, info.name
        )
    })
}

// =============================================================================
// Conditional Compilation
// =============================================================================

/// Generate cfg attribute for conditional entry point generation.
///
/// This allows selective module compilation via custom cfg flags.
///
/// # Requirements
///
/// The contract's `Cargo.toml` must define the `genie_contract` feature:
/// ```toml
/// [features]
/// genie_contract = []
/// ```
///
/// This feature is automatically enabled by genie when building the
/// contract binary. Module selection is controlled via custom `--cfg` flags
/// passed through `RUSTFLAGS` (e.g., `--cfg build_module="root"`).
///
/// Entry points are ONLY generated when a specific `build_module` is set.
/// This is necessary because:
/// 1. Entry points don't include module names (e.g., `disable_minting` not `root_disable_minting`)
/// 2. Multiple modules can have methods with the same name
/// 3. Without module selection, all entry points would be compiled causing symbol collisions
///
/// For lib builds (client SDK usage), entry points are not needed - they're only for the
/// contract binary that runs on the GVM.
pub(crate) fn generate_module_cfg_attribute(current_module: &str) -> TokenStream2 {
    // Only generate entry points when:
    // 1. feature = "genie_contract" is set (indicates we're building this contract's binary)
    // 2. AND the specific build_module for this component is selected
    // This prevents entry points from being included in lib builds or when a different
    // module is selected.
    quote! {
        #[allow(unexpected_cfgs)]
        #[cfg(all(
            feature = "genie_contract",
            build_module = #current_module
        ))]
    }
}

// =============================================================================
// Parameter Extraction
// =============================================================================

/// Extract parameter names from function inputs, excluding self.
pub(crate) fn extract_non_self_param_names(inputs: &[FnArg]) -> Vec<Ident> {
    inputs
        .iter()
        .filter_map(|input| match input {
            FnArg::Receiver(_) => None,
            FnArg::Typed(pat_type) => {
                if let syn::Pat::Ident(pat_ident) = pat_type.pat.as_ref() {
                    Some(pat_ident.ident.clone())
                } else {
                    None
                }
            }
        })
        .collect()
}

/// Extract non-self parameters (with types) from function inputs.
/// Used for generating router method signatures that don't include the component's self.
pub(crate) fn extract_non_self_params(inputs: &[FnArg]) -> Vec<&FnArg> {
    inputs
        .iter()
        .filter(|input| !matches!(input, FnArg::Receiver(_)))
        .collect()
}

// =============================================================================
// Entry Point Naming
// =============================================================================

/// Generate entry point name for a component method.
/// This is the single source of truth for entry point naming convention.
pub(crate) fn generate_entry_point_name(_module_name: &str, method_name: &Ident) -> String {
    method_name.to_string()
}

/// Generate entry point name with validation for install/deploy methods.
pub(crate) fn generate_entry_point_name_with_install_and_deploy(
    module_name: &str,
    method_name: &Ident,
    is_install: bool,
    is_deploy: bool,
) -> Result<String, syn::Error> {
    use crate::attribute_names::{DEPLOY, INSTALL, ROOT_MODULE_NAME};

    if is_install {
        if module_name == ROOT_MODULE_NAME {
            return Err(syn::Error::new(
                method_name.span(),
                "Root module cannot have install entry point",
            ));
        }
        if method_name != INSTALL {
            return Err(syn::Error::new(
                method_name.span(),
                "Install entry point must be named 'install'",
            ));
        }
    } else if is_deploy {
        if module_name != ROOT_MODULE_NAME {
            return Err(syn::Error::new(
                method_name.span(),
                "Non-root module cannot have deploy entry point",
            ));
        }
        if method_name != DEPLOY {
            return Err(syn::Error::new(
                method_name.span(),
                "Deploy entry point must be named 'deploy'",
            ));
        }
    }
    Ok(generate_entry_point_name(module_name, method_name))
}

// =============================================================================
// Tuple Type Generation
// =============================================================================

/// Generate a tuple type from a slice of types.
///
/// This is a common building block for generating tuple types from function parameters.
/// Handles special cases: empty produces `()`, single produces `(T,)`, multiple produces `(T1, T2, ...)`.
///
/// # Arguments
///
/// * `types` - Slice of types to include in the tuple
///
/// # Returns
///
/// A TokenStream representing the tuple type.
pub(crate) fn generate_tuple_type(types: &[&Type]) -> TokenStream2 {
    match types.len() {
        0 => quote! { () },
        1 => {
            let ty = types[0];
            quote! { (#ty,) }
        }
        _ => quote! { (#(#types),*) },
    }
}

// =============================================================================
// Parameter Serialization
// =============================================================================

/// Generate parameter serialization code for sync/local methods.
/// Always serializes as a tuple for consistency, regardless of parameter count.
/// Uses explicit error mapping for better error messages.
pub(crate) fn generate_param_serialization(param_names: &[Ident]) -> TokenStream2 {
    let param_names_str = param_names
        .iter()
        .map(|ident| ident.to_string())
        .collect::<Vec<_>>()
        .join(", ");
    let error_context_str = format!(
        "failed to serialize parameters ({}): {{:?}}",
        if param_names.is_empty() {
            "none".to_string()
        } else {
            param_names_str
        }
    );
    let error_context = syn::LitStr::new(&error_context_str, Span::call_site());

    quote! {
        borsh::to_vec(&(#(#param_names),*))
            .map_err(|e| genie::GenieError::SerializationError(alloc::format!(#error_context, e)))?
    }
}

/// Generate parameter serialization code for remote methods.
/// Always serializes as a tuple for consistency, regardless of parameter count.
///
/// SAFETY(contract-semantics): This intentionally uses `expect()` instead of `?`.
/// Remote methods are called after the caller has already made optimistic storage
/// changes (e.g. debiting tokens). If serialization fails as an `Err`, those changes
/// are NOT rolled back (errors don't trigger rollback in GVM). Panicking via `expect`
/// guarantees rollback to the last yield point, keeping the caller's state consistent.
/// Borsh serialization of well-typed parameters cannot fail under normal conditions;
/// a failure here indicates a critical system error (OOM, memory corruption) where
/// rollback is the only safe outcome.
pub(crate) fn generate_param_serialization_remote(param_names: &[Ident]) -> TokenStream2 {
    quote! { borsh::to_vec(&(#(#param_names),*)).expect("borsh serialization of primitive params should not fail") }
}

// =============================================================================
// Borsh Derive Helpers
// =============================================================================

/// Checks if a struct already has a specific derive attribute.
/// Handles both simple derives like `BorshSerialize` and fully qualified paths.
pub(crate) fn has_derive(attrs: &[syn::Attribute], derive_name: &str) -> bool {
    attrs.iter().any(|attr| {
        if !attr.path().is_ident("derive") {
            return false;
        }

        let syn::Meta::List(list) = &attr.meta else {
            return false;
        };

        // Parse `#[derive(Foo, bar::Baz)]` into a list of paths and match by last segment ident.
        if let Ok(paths) = list.parse_args_with(
            syn::punctuated::Punctuated::<syn::Path, syn::Token![,]>::parse_terminated,
        ) {
            paths.iter().any(|path| {
                path.segments
                    .last()
                    .is_some_and(|seg| seg.ident == derive_name)
            })
        } else {
            false
        }
    })
}

// =============================================================================
// Attribute Matching
// =============================================================================

/// Checks if an attribute matches a target name.
///
/// Handles both bare attributes (e.g., `#[gas]`) and namespaced attributes
/// (e.g., `#[genie::gas]`) by checking the last segment of the path.
///
/// # Arguments
///
/// * `attr` - The attribute to check
/// * `target` - The target name to match against
///
/// # Returns
///
/// `true` if the attribute's last path segment matches the target name
pub(crate) fn attribute_matches(attr: &syn::Attribute, target: &str) -> bool {
    if let Some(ident) = attr.path().get_ident() {
        return ident == target;
    }
    attr.path()
        .segments
        .last()
        .is_some_and(|segment| segment.ident == target)
}

// =============================================================================
// Derive Helpers
// =============================================================================

/// Generates additional derive attributes for a component struct if they're missing.
/// Checks for Clone, BorshSerialize, and BorshDeserialize.
pub(crate) fn generate_missing_component_derives(attrs: &[syn::Attribute]) -> TokenStream2 {
    let needs_clone = !has_derive(attrs, "Clone");
    let needs_serialize = !has_derive(attrs, "BorshSerialize");
    let needs_deserialize = !has_derive(attrs, "BorshDeserialize");

    let mut derives = Vec::new();
    if needs_clone {
        derives.push(quote! { Clone });
    }
    if needs_serialize {
        derives.push(quote! { borsh::BorshSerialize });
    }
    if needs_deserialize {
        derives.push(quote! { borsh::BorshDeserialize });
    }

    if derives.is_empty() {
        quote! {}
    } else {
        quote! { #[derive(#(#derives),*)] }
    }
}
