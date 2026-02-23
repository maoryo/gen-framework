//! Contract-level code generation.
//!
//! This module generates contract-level infrastructure:
//! - Unified contract client
//! - Component traits
//! - Roles enum (RootComponent + Components)
//! - Deployment result structs
//! - Contract installer

use std::collections::{HashMap, HashSet};

use gen_contract_common::assign_role_indices;
use heck::AsPascalCase;
use proc_macro2::Span;
use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};
use thiserror::Error;

use crate::abi_generation::{ComponentsEnumMetadata, ComponentsEnumVariant};
use crate::attribute_names::{CLIENT_SUFFIX, ROOT_MODULE_NAME};
use crate::contract_macro::generation::helpers::{
    pascal_ident, pascal_ident_with_suffix, role_discriminant_u8,
};
use crate::contract_macro::generation::installers::extract_deploy_params_for_function;
use crate::contract_macro::types::ComponentInfo;
use crate::contract_macro::validation::{MAX_NON_ROOT_COMPONENTS, ROLE_ASSIGNMENT_MISSING_MSG};

// =============================================================================
// Role Assignment
// =============================================================================

/// Artifacts produced by role assignment.
pub(crate) struct RoleAssignmentArtifacts {
    pub(crate) role_map: HashMap<String, u32>,
    pub(crate) components_enum_metadata: Option<ComponentsEnumMetadata>,
}

#[derive(Debug, Error)]
pub(crate) enum RoleAssignmentArtifactsError {
    #[error(
        "Too many non-root components: {count}. Maximum allowed is 255 due to u8 discriminant limitation."
    )]
    TooManyNonRootComponents { count: usize },

    #[error(
        "Role index {component_type_index} for component '{component_name}' must fit in u8 (max 255) for Components enum discriminant"
    )]
    RoleIndexTooLarge {
        component_name: String,
        component_type_index: u32,
    },

    #[error("{}", ROLE_ASSIGNMENT_MISSING_MSG)]
    MissingRoleAssignment { component_name: String },
}

/// Build role map and components enum metadata from component infos.
pub(crate) fn build_role_map_and_components_metadata(
    contract_name: &str,
    component_infos: &[ComponentInfo],
) -> Result<RoleAssignmentArtifacts, RoleAssignmentArtifactsError> {
    let module_names: Vec<String> = component_infos
        .iter()
        .map(|info| info.name.clone())
        .collect();
    let role_assignments = assign_role_indices(&module_names);
    let role_map: HashMap<String, u32> = role_assignments
        .iter()
        .map(|assignment| (assignment.name.clone(), assignment.component_type_index))
        .collect();

    let non_root_component_count = component_infos.iter().filter(|info| !info.is_root).count();
    if non_root_component_count > MAX_NON_ROOT_COMPONENTS {
        return Err(RoleAssignmentArtifactsError::TooManyNonRootComponents {
            count: non_root_component_count,
        });
    }

    let components_enum_metadata =
        build_components_enum_metadata(contract_name, component_infos, &role_map)?;

    Ok(RoleAssignmentArtifacts {
        role_map,
        components_enum_metadata,
    })
}

fn build_components_enum_metadata(
    contract_name: &str,
    component_infos: &[ComponentInfo],
    role_map: &HashMap<String, u32>,
) -> Result<Option<ComponentsEnumMetadata>, RoleAssignmentArtifactsError> {
    let non_root_components: Vec<_> = component_infos
        .iter()
        .filter(|info| !info.is_root)
        .collect();

    if non_root_components.is_empty() {
        return Ok(None);
    }

    let enum_name = pascal_ident_with_suffix(contract_name, "Components").to_string();
    let mut variants = Vec::with_capacity(non_root_components.len());
    for info in non_root_components {
        let component_type_index = *role_map.get(&info.name).ok_or_else(|| {
            RoleAssignmentArtifactsError::MissingRoleAssignment {
                component_name: info.name.clone(),
            }
        })?;
        let _: u8 = component_type_index.try_into().map_err(|_| {
            RoleAssignmentArtifactsError::RoleIndexTooLarge {
                component_name: info.name.clone(),
                component_type_index,
            }
        })?;

        variants.push(ComponentsEnumVariant {
            name: pascal_ident(&info.name).to_string(),
        });
    }

    Ok(Some(ComponentsEnumMetadata {
        name: enum_name,
        variants,
    }))
}

// =============================================================================
// Roles Enum Generation
// =============================================================================

/// Generate the two required enums: RootComponent and Components.
pub(crate) fn generate_roles_enum(
    contract_name: &str,
    component_infos: &[ComponentInfo],
) -> TokenStream2 {
    // Generate RootComponent enum
    let root_component_enum = quote! {
        /// Auto-generated root component enum
        #[derive(Clone, Copy, Debug)]
        pub enum RootComponent {}

        /// Implementation of TryFrom for RootComponent
        /// RootComponent is an empty enum, so conversion is never possible
        impl core::convert::TryFrom<genie::ComponentTypeIndex> for RootComponent {
            type Error = ();

            fn try_from(_component_type_index: genie::ComponentTypeIndex) -> core::result::Result<Self, Self::Error> {
                Err(())
            }
        }
    };

    // Generate Components enum for non-root components
    let components_enum_name = pascal_ident_with_suffix(contract_name, "Components");

    let non_root_components: Vec<_> = component_infos
        .iter()
        .filter(|info| !info.is_root)
        .collect();

    // Use shared role assignment logic to ensure consistency with genie
    let RoleAssignmentArtifacts {
        role_map,
        components_enum_metadata: _,
    } = match build_role_map_and_components_metadata(contract_name, component_infos) {
        Ok(artifacts) => artifacts,
        Err(err) => {
            let msg = syn::LitStr::new(&err.to_string(), Span::call_site());
            return quote! { compile_error!(#msg); };
        }
    };

    // Collect component variants
    let mut component_variants = Vec::new();
    for info in &non_root_components {
        match role_discriminant_u8(&role_map, info) {
            Ok(discriminant) => {
                let variant_name = pascal_ident(&info.name);
                component_variants.push(quote! { #variant_name = #discriminant });
            }
            Err(err) => {
                let msg = syn::LitStr::new(&err, Span::call_site());
                return quote! { compile_error!(#msg); };
            }
        }
    }

    // Collect try_from match arms
    let mut try_from_match_arms = Vec::new();
    for info in &non_root_components {
        match role_discriminant_u8(&role_map, info) {
            Ok(discriminant) => {
                let variant_name = pascal_ident(&info.name);
                try_from_match_arms.push(quote! { #discriminant => Some(Self::#variant_name) });
            }
            Err(err) => {
                let msg = syn::LitStr::new(&err, Span::call_site());
                return quote! { compile_error!(#msg); };
            }
        }
    }

    let components_enum = if !component_variants.is_empty() {
        quote! {
            /// Auto-generated components enum for non-root components
            ///
            /// This enum uses explicit u8 discriminants starting from 1, matching the role indices
            /// in the contract (where role 0 is the root component, and role 1+ are user components).
            /// Maximum of 255 components supported.
            #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, borsh::BorshSerialize, borsh::BorshDeserialize)]
            #[repr(u8)]
            #[borsh(use_discriminant = true)]
            pub enum #components_enum_name {
                #(#component_variants,)*
            }

            impl #components_enum_name {
                /// Convert from a u8 discriminant to the enum variant
                ///
                /// # Arguments
                /// * `discriminant` - The numeric discriminant (starting from 1)
                ///
                /// # Returns
                /// `Some(variant)` if the discriminant is valid, `None` otherwise
                pub fn try_from_discriminant(discriminant: u8) -> Option<Self> {
                    match discriminant {
                        #(#try_from_match_arms,)*
                        _ => None,
                    }
                }

                /// Convert from a role index to the enum variant
                ///
                /// Role index 1 corresponds to the first component after the root component.
                /// This converts the u32 ComponentTypeIndex to u8 and then attempts conversion.
                ///
                /// # Arguments
                /// * `component_type_index` - The role index value (typically from `ComponentTypeIndex.0`)
                ///
                /// # Returns
                /// `Some(variant)` if the role index is valid and < 256, `None` otherwise
                pub fn try_from_component_type_index(component_type_index: u32) -> Option<Self> {
                    if component_type_index > 255 {
                        return None;
                    }
                    Self::try_from_discriminant(component_type_index as u8)
                }
            }

            impl core::convert::TryFrom<genie::ComponentTypeIndex> for #components_enum_name {
                type Error = ();

                fn try_from(component_type_index: genie::ComponentTypeIndex) -> core::result::Result<Self, Self::Error> {
                    Self::try_from_component_type_index(component_type_index.as_u32())
                        .ok_or(())
                }
            }
        }
    } else {
        quote! {}
    };

    quote! {
        #root_component_enum
        #components_enum
    }
}

// =============================================================================
// Contract Interface Traits Generation
// =============================================================================

/// Generate contract interface enum and component interface traits for external implementations.
pub(crate) fn generate_contract_interface_traits(
    contract_name: &str,
    component_infos: &[ComponentInfo],
) -> TokenStream2 {
    let interface_enum_name = pascal_ident_with_suffix(contract_name, "Protocol");

    let enum_variants: Vec<TokenStream2> = component_infos
        .iter()
        .map(|info| {
            let component_name = &info.name;
            let variant_name = if info.is_root {
                format_ident!("RootComponentProtocol")
            } else {
                format_ident!(
                    "{}ComponentProtocol",
                    AsPascalCase(component_name).to_string()
                )
            };
            quote! { #variant_name }
        })
        .collect();

    quote! {
        /// Contract enum defining all component interfaces
        ///
        /// To implement the contract, implement all corresponding traits
        pub enum #interface_enum_name {
            #(#enum_variants,)*
        }
    }
}

/// Generate an interface trait for a single component.
pub(crate) fn generate_component_interface_trait(component_info: &ComponentInfo) -> TokenStream2 {
    let component_name = &component_info.name;
    let trait_name = if component_info.is_root {
        format_ident!("RootComponentProtocol")
    } else {
        format_ident!(
            "{}ComponentProtocol",
            AsPascalCase(component_name).to_string()
        )
    };

    let mut trait_methods: Vec<TokenStream2> = Vec::new();

    for func in &component_info.entry_functions {
        let method_name = &func.name;
        let inputs = &func.inputs;
        let output = &func.output;

        if func.is_async {
            trait_methods.push(quote! {
                async fn #method_name(#(#inputs),*) #output;
            });
        } else {
            trait_methods.push(quote! {
                fn #method_name(#(#inputs),*) #output;
            });
        }
    }

    quote! {
        /// Contract trait for external implementations
        pub trait #trait_name {
            #(#trait_methods)*
        }
    }
}

// =============================================================================
// Component Traits Generation
// =============================================================================

/// Generate component traits for each component including root.
pub(crate) fn generate_component_traits(
    contract_name: &str,
    component_names: &[String],
) -> TokenStream2 {
    let mut component_traits = Vec::new();

    // Generate Root component trait (always present)
    let root_trait = generate_component_wrapper(contract_name, ROOT_MODULE_NAME, true);
    component_traits.push(root_trait);

    // Generate component traits for each non-root component
    for component_name in component_names {
        let component_trait = generate_component_wrapper(contract_name, component_name, false);
        component_traits.push(component_trait);
    }

    quote! {
        #(#component_traits)*
    }
}

/// Generate a component trait for a component (including root).
pub(crate) fn generate_component_wrapper(
    contract_name: &str,
    component_name: &str,
    is_root: bool,
) -> TokenStream2 {
    let trait_name = if is_root {
        format_ident!(
            "{}RootComponent",
            AsPascalCase(contract_name.to_string()).to_string()
        )
    } else {
        format_ident!(
            "{}{}Component",
            AsPascalCase(contract_name.to_string()).to_string(),
            AsPascalCase(component_name.to_string()).to_string()
        )
    };

    let doc_comment = if is_root {
        "Auto-generated root component struct"
    } else {
        "Auto-generated component struct"
    };

    let role_doc = if is_root {
        "Role index for root component (always 0)"
    } else {
        "Role index for this component"
    };

    let component_type_index_impl = if is_root {
        quote! { 0 }
    } else {
        let enum_name = pascal_ident_with_suffix(contract_name, "Components");
        let enum_variant = pascal_ident(component_name);
        quote! { root::#enum_name::#enum_variant as u32 }
    };

    quote! {
        #[doc = #doc_comment]
        #[derive(Clone, Debug, borsh::BorshSerialize)]
        pub struct #trait_name {
            component_id: genie::GvmComponentId,
        }

        impl #trait_name {
            pub fn new(component_id: genie::GvmComponentId) -> Self {
                Self { component_id }
            }

            #[doc = #role_doc]
            pub fn component_type_index() -> u32 { #component_type_index_impl }

            pub fn get_gen_component_id(&self) -> genie::GvmComponentId {
                self.component_id
            }
        }

        impl borsh::BorshDeserialize for #trait_name {
            fn deserialize_reader<R: borsh::io::Read>(reader: &mut R) -> borsh::io::Result<Self> {
                let component_id = genie::GvmComponentId::deserialize_reader(reader)?;

                genie::prelude::Component::ensure_same_contract(&component_id)
                    .map_err(|e| borsh::io::Error::new(
                        borsh::io::ErrorKind::InvalidData,
                        alloc::format!("Component must be from the same contract: {}", e)
                    ))?;

                Ok(Self { component_id })
            }
        }
    }
}

/// Generate the full set of component type names produced by this contract.
pub(crate) fn generate_component_type_names(
    contract_name: &str,
    component_infos: &[ComponentInfo],
) -> HashSet<String> {
    let mut names = HashSet::new();
    let contract_pascal = AsPascalCase(contract_name).to_string();

    names.insert(format!("{contract_pascal}RootComponent"));

    for info in component_infos {
        if info.is_root {
            continue;
        }
        let component_pascal = AsPascalCase(info.name.as_str()).to_string();
        names.insert(format!("{contract_pascal}{component_pascal}Component"));
    }

    names
}

// =============================================================================
// Contract Infrastructure Generation
// =============================================================================

/// Generate contract-level infrastructure (clients, installers, traits).
pub(crate) fn generate_contract_infrastructure(
    contract_name: &str,
    component_infos: &[ComponentInfo],
) -> Result<TokenStream2, syn::Error> {
    let client = generate_contract_client(contract_name, component_infos)?;
    let installer = generate_contract_installer(contract_name, component_infos)?;
    let interface_traits = generate_contract_interface_traits(contract_name, component_infos);

    Ok(quote! {
        #client
        #installer
        #interface_traits
    })
}

/// Generate unified contract client that includes all component routers.
pub(crate) fn generate_contract_client(
    contract_name: &str,
    component_infos: &[ComponentInfo],
) -> Result<TokenStream2, syn::Error> {
    let client_name = pascal_ident_with_suffix(contract_name, CLIENT_SUFFIX);

    let mut component_fields = Vec::new();
    let mut component_constructor = Vec::new();

    for component_info in component_infos {
        if !component_info.entry_functions.is_empty()
            || !component_info.private_functions.is_empty()
        {
            let component_ident = format_ident!("{}", component_info.name);
            let router_name = pascal_ident_with_suffix(&component_info.name, "EntryRouter");

            component_fields.push(quote! {
                /// Component entry router
                pub #component_ident: #component_ident::#router_name,
            });

            component_constructor.push(quote! {
                #component_ident: #component_ident::#router_name::new(component_id),
            });
        }
    }

    // Generate installer method if there are non-root components
    let non_root_components: Vec<_> = component_infos
        .iter()
        .filter(|info| !info.is_root)
        .collect();
    let installer_method = if !non_root_components.is_empty() {
        let installer_name = pascal_ident_with_suffix(contract_name, "Installer");
        quote! {
            /// Get component installers for each role
            pub fn installer() -> #installer_name {
                #installer_name::new()
            }
        }
    } else {
        quote! {}
    };

    Ok(quote! {
        /// Auto-generated contract-level client
        #[derive(Clone, Debug, borsh::BorshSerialize, borsh::BorshDeserialize)]
        pub struct #client_name {
            /// Component identifier
            component_id: genie::GvmComponentId,
            #(#component_fields)*
        }

        impl #client_name {
            /// Create a new contract client instance
            pub fn new(component_id: genie::GvmComponentId) -> Self {
                Self {
                    component_id,
                    #(#component_constructor)*
                }
            }

            /// Get the component ID
            pub fn component_id(&self) -> &genie::GvmComponentId {
                &self.component_id
            }

            #installer_method
        }
    })
}

/// Generate deploy methods for the Installer struct.
///
/// These methods are generated inside the root module (as `impl super::InstallerName`)
/// so that types used in deploy parameters are resolved in the correct scope.
pub(crate) fn generate_root_deployer(
    contract_name: &str,
    root_component_info: &ComponentInfo,
) -> TokenStream2 {
    let client_name = pascal_ident_with_suffix(contract_name, "Client");
    let contract_pascal = AsPascalCase(contract_name).to_string();
    let deployment_result_name = format_ident!("{}DeploymentResult", contract_pascal);

    let (param_declarations, param_names) = if !root_component_info.deploy_functions.is_empty() {
        let deploy_func = &root_component_info.deploy_functions[0];
        extract_deploy_params_for_function(&deploy_func.inputs)
    } else {
        (vec![], vec![])
    };

    let deployer_error_msg =
        format!("failed to serialize {contract_name} deploy parameters: {{:?}}");
    let deployer_error_msg = syn::LitStr::new(&deployer_error_msg, Span::call_site());

    let deploy_method_simple = quote! {
        /// Deploy the contract on the current caller's entity.
        ///
        /// This is a convenience method that automatically sets:
        /// - `deployed_on_entity` to the caller's entity (`context.to.component_entity_id()`)
        /// - `owner` to the caller component (`context.to`)
        ///
        /// For more control over the deployment target, use [`deploy_with_options`].
        ///
        /// # Arguments
        ///
        /// * `contract_code_id` - The code ID from pushing this contract (from push operation)
        #[allow(clippy::too_many_arguments)]
        pub async fn deploy(
            contract_code_id: genie::GvmContractCodeId,
            #(#param_declarations),*
        ) -> genie::Result<super::#deployment_result_name> {
            let caller = genie::prelude::Component::current_operation_context();
            let deployed_on_entity = *caller.to.component_entity_id();
            let owner = caller.to;
            Self::deploy_with_options(contract_code_id, deployed_on_entity, owner, #(#param_names),*).await
        }
    };

    let deploy_method_with_options = quote! {
        /// Deploy the contract with explicit control over deployment target.
        ///
        /// Use this method when you need to:
        /// - Deploy the contract on a different entity than the caller
        /// - Set a different owner than the calling component
        ///
        /// For most cases, the simpler [`deploy`] method is preferred.
        ///
        /// # Arguments
        ///
        /// * `contract_code_id` - The code ID from pushing this contract (from push operation)
        /// * `deployed_on_entity` - The entity where the contract will be deployed
        /// * `owner` - The component that will own the deployed contract
        #[allow(clippy::too_many_arguments)]
        pub async fn deploy_with_options(
            contract_code_id: genie::GvmContractCodeId,
            deployed_on_entity: genie::EntityId,
            owner: genie::GvmComponentId,
            #(#param_declarations),*
        ) -> genie::Result<super::#deployment_result_name> {
            let deploy_params_bytes: alloc::vec::Vec<u8> = borsh::to_vec(&(#(#param_names),*))
                .map_err(|e| genie::GenieError::SerializationError(alloc::format!(#deployer_error_msg, e)))?;

            let entity_manager_id = genie::GvmComponentId::entity_manager_for(deployed_on_entity);
            let owner = genie::DefaultGvmOrigin::Component(owner);

            let input_bytes = borsh::to_vec(&(contract_code_id, Some(owner), deploy_params_bytes, genie::ContractVersion::Latest))
                .map_err(|e| genie::GenieError::SerializationError(alloc::format!(#deployer_error_msg, e)))?;

            let new_component: genie::NewComponent = genie::ComponentCallFuture::<genie::NewComponent, ()>::new(
                entity_manager_id,
                genie::ENTITY_MANAGER_DEPLOY_FUNC,
                input_bytes,
            ).await?;

            let gvm_contract = genie::GvmContract::new(deployed_on_entity, new_component.new_component_index);

            let new_component_header = genie::GvmComponentHeader::builder()
                .version(genie::ContractVersion::Latest)
                .index(new_component.new_component_index)
                .contract(gvm_contract)
                .component_code_id(new_component.component_code_id)
                .build();
            let deployed_component = genie::GvmComponentId::new(
                deployed_on_entity,
                new_component_header,
            );

            Ok(super::#deployment_result_name::new(deployed_component, gvm_contract))
        }
    };

    quote! {
        impl super::#client_name {
            #deploy_method_simple
            #deploy_method_with_options
        }
    }
}

/// Generate unified contract installer that includes all component installers.
pub(crate) fn generate_contract_installer(
    contract_name: &str,
    component_infos: &[ComponentInfo],
) -> Result<TokenStream2, syn::Error> {
    let installer_name = pascal_ident_with_suffix(contract_name, "Installer");
    let contract_pascal = AsPascalCase(contract_name).to_string();
    let deployment_result_name = format_ident!("{}DeploymentResult", contract_pascal);

    let root_component = component_infos.iter().find(|info| info.is_root);

    let installer_fields: Vec<TokenStream2> = component_infos
        .iter()
        .filter(|info| !info.is_root)
        .map(|info| {
            let component_ident = format_ident!("{}", info.name);
            let installer_struct_name = pascal_ident_with_suffix(&info.name, "Installer");
            quote! {
                /// Component installer
                pub #component_ident: #component_ident::#installer_struct_name,
            }
        })
        .collect();

    let installer_constructor: Vec<TokenStream2> = component_infos
        .iter()
        .filter(|info| !info.is_root)
        .map(|info| {
            let component_ident = format_ident!("{}", info.name);
            let installer_struct_name = pascal_ident_with_suffix(&info.name, "Installer");
            quote! {
                #component_ident: #component_ident::#installer_struct_name::new(),
            }
        })
        .collect();

    let has_root = root_component.is_some();
    let has_non_root = !installer_fields.is_empty();

    if !has_root && !has_non_root {
        return Ok(quote! {});
    }

    let deployment_result_struct = if has_root {
        quote! {
            /// Result of deploying the contract, containing the deployed component ID and contract reference.
            #[derive(Clone, Debug)]
            pub struct #deployment_result_name {
                /// The component ID of the newly deployed root component
                pub deployed_component: genie::GvmComponentId,
                /// The contract reference (entity + root component index) for installing other components
                pub contract: genie::GvmContract,
            }

            impl #deployment_result_name {
                /// Creates a new deployment result.
                pub fn new(deployed_component: genie::GvmComponentId, contract: genie::GvmContract) -> Self {
                    Self {
                        deployed_component,
                        contract,
                    }
                }
            }
        }
    } else {
        quote! {}
    };

    Ok(quote! {
        #deployment_result_struct

        /// Auto-generated installer for all contract components
        pub struct #installer_name {
            #(#installer_fields)*
        }

        impl #installer_name {
            /// Create a new installer
            pub fn new() -> Self {
                Self {
                    #(#installer_constructor)*
                }
            }
        }

        impl Default for #installer_name {
            fn default() -> Self {
                Self::new()
            }
        }
    })
}
