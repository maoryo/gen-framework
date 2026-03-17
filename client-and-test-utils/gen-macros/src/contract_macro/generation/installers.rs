//! Installer generation for component installation.
//!
//! This module generates the installer structures that handle
//! component installation on entities.

use heck::AsPascalCase;
use proc_macro2::Span;
use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};
use syn::FnArg;

use crate::contract_macro::generation::helpers::pascal_ident_with_suffix;
use crate::contract_macro::types::ComponentInfo;

// =============================================================================
// Parameter Extraction
// =============================================================================

/// Extract parameter names and types from function arguments, optionally skipping
/// the first N parameters.
///
/// # Arguments
///
/// * `params` - The function parameters to extract
/// * `skip_count` - Number of leading parameters to skip
///
/// # Returns
///
/// A tuple of (declarations, names) where:
/// - `declarations` are `name: Type` token streams for function signatures
/// - `names` are just the parameter names for function calls
fn extract_params_for_function(
    params: &[FnArg],
    skip_count: usize,
) -> (Vec<TokenStream2>, Vec<TokenStream2>) {
    let mut param_declarations = Vec::new();
    let mut param_names = Vec::new();

    for param in params.iter().skip(skip_count) {
        if let FnArg::Typed(pat_type) = param
            && let syn::Pat::Ident(pat_ident) = pat_type.pat.as_ref()
        {
            let param_name = &pat_ident.ident;
            let param_type = &pat_type.ty;

            param_declarations.push(quote! { #param_name: #param_type });
            param_names.push(quote! { #param_name });
        }
    }

    (param_declarations, param_names)
}

/// Extract parameter names and types for install parameters.
/// Skips the first parameter (the installation_request return value).
pub(crate) fn extract_install_params_for_function(
    params: &[FnArg],
) -> (Vec<TokenStream2>, Vec<TokenStream2>) {
    extract_params_for_function(params, 1)
}

/// Extract parameter names and types for deploy parameters.
/// Includes all typed parameters (no skip).
pub(crate) fn extract_deploy_params_for_function(
    params: &[FnArg],
) -> (Vec<TokenStream2>, Vec<TokenStream2>) {
    extract_params_for_function(params, 0)
}

// =============================================================================
// Component Installer Generation
// =============================================================================

/// Generate installer for a component with install methods.
pub(crate) fn generate_component_installer(
    component_name: &str,
    component_info: &ComponentInfo,
    contract_name: &str,
    _all_component_infos: &[ComponentInfo],
) -> TokenStream2 {
    let installer_name = pascal_ident_with_suffix(component_name, "Installer");
    let installation_result_name = pascal_ident_with_suffix(component_name, "InstallationResult");

    // Generate the component trait type name (e.g., ContractIssuerComponent)
    let component_trait_name = format_ident!(
        "{}{}Component",
        AsPascalCase(contract_name.to_string()).to_string(),
        AsPascalCase(component_name.to_string()).to_string()
    );

    // Extract install method parameters from install functions
    let (param_declarations, param_names) = if !component_info.install_functions.is_empty() {
        let install_func = &component_info.install_functions[0];
        extract_install_params_for_function(&install_func.inputs)
    } else {
        (vec![], vec![])
    };

    // Create error context for installer serialization with component name
    let installer_error_msg =
        format!("failed to serialize {component_name} installer parameters: {{:?}}");
    let installer_error_msg = syn::LitStr::new(&installer_error_msg, Span::call_site());
    let default_route_error_msg = syn::LitStr::new(
        "with_default_route requires installing on the caller's entity: caller entity={:?}, installed_on_entity={:?}",
        Span::call_site(),
    );

    // Simple install method - uses current operation context for owner and entity
    let install_method_simple = quote! {
        /// Install this component on the current caller's entity.
        ///
        /// This is a convenience method that automatically sets:
        /// - `installed_on_entity` to the caller's entity (`context.to.component_entity_id()`)
        /// - `owner` to the caller component (`context.to`)
        ///
        /// For more control over the installation target, use [`install_with_options`].
        pub async fn install(
            &self,
            gvm_contract: genie::GvmContract,
            #(#param_declarations),*
        ) -> genie::Result<#installation_result_name> {
            let caller = genie::prelude::Component::current_operation_context();
            let installed_on_entity = *caller.to.component_entity_id();
            let owner = caller.to;
            self.install_with_options(gvm_contract, installed_on_entity, owner, #(#param_names),*).await
        }
    };

    // Advanced install method with full control over owner and entity
    let install_method_with_options = quote! {
        /// Install and configure this component with explicit control over installation target.
        ///
        /// Use this method when you need to:
        /// - Install a component on a different entity than the caller
        /// - Set a different owner than the calling component
        ///
        /// For most cases, the simpler [`install`] method is preferred.
        pub async fn install_with_options(
            &self,
            gvm_contract: genie::GvmContract,
            installed_on_entity: genie::EntityId,
            owner: genie::GvmComponentId,
            #(#param_declarations),*
        ) -> genie::Result<#installation_result_name> {
            if self.set_default_route {
                // `with_default_route()` expands to `set_default_route(None, ...)`, which sets
                // the caller component's own default route. That only makes sense for installs on
                // the caller's entity; cross-entity installs must route explicitly.
                let caller_entity =
                    *genie::prelude::Component::current_operation_context()
                        .to
                        .component_entity_id();
                if installed_on_entity != caller_entity {
                    return Err(genie::GenieError::InvalidInput(alloc::format!(
                        #default_route_error_msg,
                        caller_entity,
                        installed_on_entity
                    )));
                }
            }

            // Get the role index for this component type
            let component_type_index = genie::ComponentTypeIndex::new(super::#component_trait_name::component_type_index());

            // Serialize additional install params separately as Vec<u8>
            // This allows the account to pass them through without knowing the types
            let extra_params_bytes: alloc::vec::Vec<u8> = borsh::to_vec(&(#(#param_names),*))
                .map_err(|e| genie::GenieError::SerializationError(alloc::format!(#installer_error_msg, e)))?;

            // Create GvmComponentId for the Account
            let account_id = genie::GvmComponentId::account_for(installed_on_entity);

            let owner = genie::DefaultGvmOrigin::Component(owner);

            // Serialize the input: (gvm_contract, component_type_index, extra_params_bytes)
            let input_bytes = borsh::to_vec(&(gvm_contract, component_type_index, Some(owner), extra_params_bytes))
                .map_err(|e| genie::GenieError::SerializationError(alloc::format!(#installer_error_msg, e)))?;

            // Use ComponentCallFuture to make the async request and deserialize as NewComponent
            let new_component: genie::NewComponent = genie::ComponentCallFuture::<genie::NewComponent, ()>::new(
                account_id,
                genie::ACCOUNT_INSTALL_FUNC,
                input_bytes,
            ).await?;

            let new_component_header = genie::GvmComponentHeader::builder()
                .version(genie::ContractVersion::LATEST)
                .index(new_component.new_component_index)
                .contract(gvm_contract)
                .component_code_id(new_component.component_code_id)
                .build();
            let installed_component = genie::GvmComponentId::new(
                installed_on_entity,
                new_component_header,
            );

            if self.set_default_route {
                genie::Component::set_default_route(None, installed_component).await?;
            }

            Ok(#installation_result_name::new(installed_component))
        }
    };

    quote! {
        /// Result of installing a component, containing the installed component ID.
        #[derive(Clone, Debug)]
        pub struct #installation_result_name {
            /// The component ID of the newly installed component
            pub installed_component: genie::GvmComponentId,
        }

        impl #installation_result_name {
            /// Creates a new installation result.
            pub fn new(installed_component: genie::GvmComponentId) -> Self {
                Self {
                    installed_component,
                }
            }
        }

        /// Auto-generated installer for this component
        pub struct #installer_name {
            set_default_route: bool,
        }

        impl #installer_name {
            pub fn new() -> Self {
                Self {
                    set_default_route: false,
                }
            }

            /// Configure the installer to set the caller component's default route
            /// to the installed component after a successful installation.
            ///
            /// This requires the install target entity to match the caller's entity.
            pub fn with_default_route(mut self) -> Self {
                self.set_default_route = true;
                self
            }

            #install_method_simple

            #install_method_with_options
        }
    }
}
