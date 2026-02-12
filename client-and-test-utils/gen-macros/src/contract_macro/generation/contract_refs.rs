//! Contract reference type generation.
//!
//! This module generates validated wrapper types for contract instances and implementations
//! based on `[package.metadata.genie.contract-refs]` sections in Cargo.toml.
//!
//! # Consumer-Declared Contract References
//!
//! Contracts declare external references they consume in their Cargo.toml:
//!
//! ```toml
//! [package.metadata.genie.contract-refs.token-mock]
//! implementation = { pusher_entity = "0x1234...", push_index = 1 }
//!
//! [package.metadata.genie.contract-refs.token-mock.instances]
//! alpha = { deployer_entity = "0xabcd...", component_index = 1 }
//! beta = { deployer_entity = "0xefgh...", component_index = 2 }
//! ```
//!
//! This generates local types in a namespaced module (e.g., `token_mock::Alpha`)
//! that the ABI generator can resolve.

use std::collections::BTreeMap;

use bon::Builder;
use heck::AsPascalCase;
use proc_macro2::{Ident, TokenStream as TokenStream2};
use quote::{format_ident, quote};
use vm_primitives::gvm::{GvmComponentIndex, GvmContract, GvmContractCodeId, GvmPushIndex};
use vm_primitives::{EntityId, VmComponentIndex};

use crate::contract_macro::metadata::{
    ContractRefsMetadata, GenieMetadata, InstanceConfig, ParsedCodeId, ParsedComponentType,
    discover_provider_components, resolve_dependency_path,
};

// =============================================================================
// DescribeAbi generation helpers for contract ref types
// =============================================================================

/// Context for generating a DescribeAbi impl for a contract ref type.
struct DescribeAbiContext {
    abi_type_name: String,
    contract_ref_def_tokens: TokenStream2,
}

/// Generate a DescribeAbi impl for a contract ref type.
fn generate_describe_abi_impl(type_name: &Ident, ctx: &DescribeAbiContext) -> TokenStream2 {
    let abi_type_name = &ctx.abi_type_name;
    let ref_def = &ctx.contract_ref_def_tokens;

    quote! {
        impl ::genie::_describe_abi::DescribeAbi for #type_name {
            fn describe() -> ::genie::_describe_abi::AbiTypeInfo {
                ::genie::_describe_abi::AbiTypeInfo::named_with_def(
                    ::genie::_describe_abi::AbiTypeDefinition {
                        name: #abi_type_name.into(),
                        docs: ::genie::_describe_abi::Vec::new(),
                        def: ::genie::_describe_abi::AbiValueType::contract_ref(#ref_def),
                    }
                )
            }

            fn collect_definitions(
                collector: &mut ::genie::_describe_abi::BTreeMap<
                    ::genie::_describe_abi::TypeName,
                    ::genie::_describe_abi::AbiTypeDefinition,
                >,
            ) {
                if let ::core::option::Option::Some(def) = Self::describe().definition {
                    collector.entry(def.name.clone()).or_insert(def);
                }
            }
        }
    }
}

/// Build token stream for an Instance AbiContractRefDef.
fn build_instance_ref_def_tokens(
    source_contract: &str,
    ref_name: &str,
    compact_address: &str,
) -> TokenStream2 {
    quote! {
        ::genie::_describe_abi::AbiContractRefDef::instance(
            #source_contract,
            #ref_name,
            ::core::option::Option::Some(::alloc::string::String::from(#compact_address)),
        )
    }
}

/// Build token stream for an InstanceComponent AbiContractRefDef.
fn build_instance_component_ref_def_tokens(
    source_contract: &str,
    ref_name: &str,
    compact_address: &str,
    component_type_index: u32,
) -> TokenStream2 {
    quote! {
        ::genie::_describe_abi::AbiContractRefDef::instance_component(
            #source_contract,
            #ref_name,
            ::core::option::Option::Some(::alloc::string::String::from(#compact_address)),
            #component_type_index,
        )
    }
}

/// Build token stream for an Implementation AbiContractRefDef.
fn build_implementation_ref_def_tokens(source_contract: &str, code_id_str: &str) -> TokenStream2 {
    quote! {
        ::genie::_describe_abi::AbiContractRefDef::implementation(
            #source_contract,
            ::core::option::Option::Some(::alloc::string::String::from(#code_id_str)),
        )
    }
}

/// Build token stream for an ImplementationComponent AbiContractRefDef.
fn build_implementation_component_ref_def_tokens(
    source_contract: &str,
    code_id_str: &str,
    component_type_index: u32,
) -> TokenStream2 {
    quote! {
        ::genie::_describe_abi::AbiContractRefDef::implementation_component(
            #source_contract,
            ::core::option::Option::Some(::alloc::string::String::from(#code_id_str)),
            #component_type_index,
        )
    }
}

/// Build token stream for a SelfRef AbiContractRefDef.
fn build_self_ref_def_tokens(component_name: &str, component_type_index: u32) -> TokenStream2 {
    quote! {
        ::genie::_describe_abi::AbiContractRefDef::self_ref(#component_name, #component_type_index)
    }
}

/// Compute compact address string at macro expansion time.
fn compute_compact_address(entity: &EntityId, index: u32) -> String {
    format!("{entity}::{index}")
}

// =============================================================================
// Auto-discovery helper
// =============================================================================

/// Auto-discover provider components from the provider's `modules.json` artifact.
///
/// Resolves the provider crate path from the consumer's `[dependencies]` section,
/// then reads the `artifacts/*_modules.json` file.
///
/// # Arguments
///
/// * `contract_name` - The provider crate name in kebab-case (e.g., "token-mock").
///
/// # Returns
///
/// Discovered components, or `None` if auto-discovery fails.
fn auto_discover_components(contract_name: &str) -> Option<Vec<ParsedComponentType>> {
    let provider_path = resolve_dependency_path(contract_name)?;
    discover_provider_components(&provider_path)
}

// =============================================================================
// Error message templates (reused across generation functions)
// =============================================================================

/// Error message template for invalid instance configuration.
const INVALID_INSTANCE_CONFIG_MSG: &str = "expected either \
    `{ deployer_entity = \"0x...\", component_index = N }` or \
    `{ contract = \"entity::index\" }`";

/// Error message template for invalid implementation configuration.
const INVALID_IMPL_CONFIG_MSG: &str = "expected either \
    `{ pusher_entity = \"0x...\", push_index = N }` or \
    `{ code_id = \"entity::index\" }`";

/// Build a single instance type from configuration.
///
/// Returns a compile_error if the configuration is invalid, rather than
/// silently skipping the instance.
fn build_instance_type(name: &str, config: &InstanceConfig) -> TokenStream2 {
    let Some(parsed) = config.parse_contract() else {
        let error_msg =
            format!("Invalid instance configuration for '{name}': {INVALID_INSTANCE_CONFIG_MSG}");
        return quote! {
            compile_error!(#error_msg);
        };
    };
    let type_name = format_ident!("{}", AsPascalCase(name).to_string());
    generate_single_instance_type(&type_name, &parsed.deployer_entity, parsed.component_index)
}

/// Generate instance wrapper types from Cargo.toml metadata.
///
/// For each instance declared in `[package.metadata.genie.instances]`, this generates
/// a wrapper struct at the contract level that validates the contract address.
///
/// Instance types are placed directly at the contract level (e.g., `token_mock::Alpha`)
/// rather than in a nested module, since name collisions at the contract level are rare.
///
/// # Arguments
///
/// * `metadata` - The parsed Genie metadata from Cargo.toml.
///
/// # Returns
///
/// Token stream containing all instance types at contract level.
pub(crate) fn generate_instance_types(metadata: &GenieMetadata) -> TokenStream2 {
    if metadata.instances.is_empty() {
        return quote! {};
    }

    let instance_types: Vec<TokenStream2> = metadata
        .instances
        .iter()
        .map(|(name, config)| build_instance_type(name, config))
        .collect();

    // Generate instance types directly at contract level (no nested module)
    quote! {
        #(#instance_types)*
    }
}

/// Generate a single instance type.
fn generate_single_instance_type(
    type_name: &Ident,
    deployer_entity: &EntityId,
    component_index: VmComponentIndex,
) -> TokenStream2 {
    let component_index_u32: u32 = component_index.into();
    let Ok(component_index_u8) = u8::try_from(component_index_u32) else {
        return quote! {
            compile_error!("component_index must be 0-255 (u8 range)");
        };
    };
    let component_index_literal = u32::from(component_index_u8);

    let doc_comment =
        format!("Validated reference to a component from the {type_name} contract instance.");

    let byte_literals = generate_entity_byte_literals(deployer_entity);
    let common_traits = generate_common_wrapper_traits(type_name, "Instance");

    quote! {
        #[doc = #doc_comment]
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, ::borsh::BorshSerialize)]
        pub struct #type_name(::genie::GvmComponentId);

        impl #type_name {
            /// The expected contract address for this instance.
            ///
            /// This is computed at compile time from the Cargo.toml metadata.
            pub fn expected_contract() -> ::genie::GvmContract {
                let entity_bytes: [u8; 32] = [#(#byte_literals),*];
                let entity_id = ::genie::EntityId::from_bytes(entity_bytes);
                let vm_index = ::genie::VmComponentIndex::new(#component_index_literal);
                let component_index = ::genie::GvmComponentIndex::Specified(vm_index);
                ::genie::GvmContract::new(entity_id, component_index)
            }

            /// Create a new validated instance reference.
            ///
            /// # Arguments
            ///
            /// * `id` - The component ID to validate.
            ///
            /// # Returns
            ///
            /// Returns `Ok(Self)` if the component belongs to the expected contract,
            /// `Err(ContractRefError::InstanceMismatch)` otherwise.
            ///
            /// # Errors
            ///
            /// Returns `ContractRefError::InstanceMismatch` if the component's contract
            /// address does not match the expected contract.
            pub fn new(id: ::genie::GvmComponentId) -> ::core::result::Result<Self, ::genie::ContractRefError> {
                let expected_contract = Self::expected_contract();
                let actual_contract = *id.header().contract();
                if actual_contract != expected_contract {
                    return ::core::result::Result::Err(::genie::ContractRefError::InstanceMismatch {
                        expected: expected_contract,
                        actual: actual_contract,
                    });
                }
                ::core::result::Result::Ok(Self(id))
            }

            /// Get the underlying component ID.
            pub fn component_id(&self) -> &::genie::GvmComponentId {
                &self.0
            }
        }

        #common_traits
    }
}

/// Generate implementation wrapper type from Cargo.toml metadata.
///
/// If `[package.metadata.genie.implementation]` is declared, this generates
/// a wrapper struct named `Implementation` that validates the contract code ID.
///
/// The type is named simply `Implementation` and placed at the contract level
/// (e.g., `token_mock::Implementation`) for consistency with instance types.
///
/// # Arguments
///
/// * `contract_name` - The name of the contract (for doc comments).
/// * `metadata` - The parsed Genie metadata from Cargo.toml.
///
/// # Returns
///
/// Token stream containing the implementation type, or empty if not configured.
pub(crate) fn generate_implementation_type(
    contract_name: &str,
    metadata: &GenieMetadata,
) -> TokenStream2 {
    let impl_config = match &metadata.implementation {
        Some(config) => config,
        None => return quote! {},
    };

    let parsed = match impl_config.parse_code_id() {
        Some(p) => p,
        None => {
            let error_msg = format!(
                "Invalid implementation configuration for '{contract_name}': \
                 missing or invalid `code_id` field. Expected format: \"entity_hex::index\" \
                 (e.g., code_id = \"0x1234...::1\") or explicit fields \
                 (pusher_entity = \"0x...\", push_index = 1)"
            );
            return quote! { compile_error!(#error_msg); };
        }
    };

    let type_name = format_ident!("Implementation");
    generate_implementation_type_tokens(
        &type_name,
        contract_name,
        &parsed.pusher_entity,
        parsed.push_index,
    )
}

/// Generate the token stream for an implementation type.
///
/// This is the shared implementation used by both `generate_implementation_type`
/// and `generate_single_implementation_type`.
fn generate_implementation_type_tokens(
    type_name: &Ident,
    contract_name: &str,
    pusher_entity: &EntityId,
    push_index: GvmPushIndex,
) -> TokenStream2 {
    let push_index_literal: u32 = push_index.into();

    let doc_comment =
        format!("Validated reference to a component from the {contract_name} implementation.");

    let byte_literals = generate_entity_byte_literals(pusher_entity);
    let common_traits = generate_common_wrapper_traits(type_name, "Implementation");

    quote! {
        #[doc = #doc_comment]
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, ::borsh::BorshSerialize)]
        pub struct #type_name(::genie::GvmComponentId);

        impl #type_name {
            /// The expected contract code ID for this implementation.
            ///
            /// This is computed at compile time from the Cargo.toml metadata.
            pub fn expected_code_id() -> ::genie::GvmContractCodeId {
                let entity_bytes: [u8; 32] = [#(#byte_literals),*];
                let pusher_entity = ::genie::EntityId::from_bytes(entity_bytes);
                let push_index = ::genie::GvmPushIndex::new(#push_index_literal);
                ::genie::GvmContractCodeId::new(pusher_entity, push_index)
            }

            /// Create a new validated implementation reference.
            ///
            /// # Arguments
            ///
            /// * `id` - The component ID to validate.
            ///
            /// # Returns
            ///
            /// Returns `Ok(Self)` if the component uses the expected code ID,
            /// `Err(ContractRefError::ImplementationMismatch)` otherwise.
            ///
            /// # Errors
            ///
            /// Returns `ContractRefError::ImplementationMismatch` if the component's
            /// code ID does not match the expected implementation.
            pub fn new(id: ::genie::GvmComponentId) -> ::core::result::Result<Self, ::genie::ContractRefError> {
                let expected = Self::expected_code_id();
                let actual = id.header().component_code_id().contract_code_id();
                if actual != expected {
                    return ::core::result::Result::Err(::genie::ContractRefError::ImplementationMismatch {
                        expected,
                        actual,
                    });
                }
                ::core::result::Result::Ok(Self(id))
            }

            /// Get the underlying component ID.
            pub fn component_id(&self) -> &::genie::GvmComponentId {
                &self.0
            }
        }

        #common_traits
    }
}

// =============================================================================
// Consumer-declared contract references
// =============================================================================

/// The kind of contract reference - instance, implementation, or component-level.
///
/// Uses the canonical `GvmContract` and `GvmContractCodeId` types from `vm_primitives`
/// to ensure compatibility if those types change in the future.
#[derive(Debug, Clone)]
pub(crate) enum ContractRefKind {
    /// Reference to a specific contract instance (validated by deployer + component index).
    Instance {
        /// The contract address (deployer entity + component index).
        contract: GvmContract,
    },
    /// Reference to a contract implementation (validated by pusher + push index).
    Implementation {
        /// The code ID (pusher entity + push index).
        code_id: GvmContractCodeId,
    },
    /// Reference to a specific component type within an instance.
    InstanceComponent {
        /// The contract address (deployer entity + component index).
        contract: GvmContract,
        /// Component type index within the contract.
        component_type_index: u32,
    },
    /// Reference to a specific component type within an implementation.
    ImplementationComponent {
        /// The code ID (pusher entity + push index).
        code_id: GvmContractCodeId,
        /// Component type index within the contract.
        component_type_index: u32,
    },
}

/// Information about a generated contract reference type.
///
/// This struct tracks metadata about each generated reference type so that
/// the ABI generator can emit proper `ContractRef` type definitions.
#[derive(Debug, Clone, Builder)]
pub(crate) struct GeneratedContractRef {
    /// The full type name as it appears in code (e.g., "UsdcToken")
    pub type_name: String,
    /// Source contract crate name (e.g., "fungible-token")
    pub source_contract: String,
    /// Reference name (e.g., "usdc_token", "gen_token", "implementation")
    pub ref_name: String,
    /// The kind of reference (instance or implementation) with its validation data.
    pub contract_ref_kind: ContractRefKind,
}

/// Result of generating consumer contract reference types.
pub(crate) struct ConsumerRefTypesResult {
    /// The generated token stream containing the modules
    pub tokens: TokenStream2,
    /// Information about each generated type for ABI resolution
    pub generated_refs: Vec<GeneratedContractRef>,
}

/// Generate contract reference types from consumer-declared metadata.
///
/// Types are generated in namespaced modules: `{contract_name}::{TypeName}`
/// (e.g., `token_mock::Alpha`, `token_mock::Implementation`).
///
/// # Arguments
///
/// * `refs_metadata` - The parsed consumer refs metadata from Cargo.toml.
///
/// # Returns
///
/// A `ConsumerRefTypesResult` containing the generated tokens, type metadata
/// for ABI resolution, and module names for re-exports.
pub(crate) fn generate_consumer_ref_types(
    refs_metadata: &ContractRefsMetadata,
) -> ConsumerRefTypesResult {
    let mut modules = Vec::new();
    let mut generated_refs = Vec::new();

    for (contract_name, declaration) in &refs_metadata.refs {
        // Convert kebab-case to snake_case for the module name
        let module_name = format_ident!("{}", contract_name.replace('-', "_"));

        let mut module_items = Vec::new();

        // Generate instance types
        for (instance_name, config) in &declaration.instances {
            let Some(parsed) = config.parse_contract() else {
                let error_msg = format!(
                    "Invalid instance configuration for '{contract_name}.{instance_name}': \
                     {INVALID_INSTANCE_CONFIG_MSG}"
                );
                module_items.push(quote! {
                    compile_error!(#error_msg);
                });
                continue;
            };

            let type_name = format_ident!("{}", AsPascalCase(instance_name).to_string());
            let type_name_str = type_name.to_string();

            // Generate the type
            let instance_type = generate_single_instance_type(
                &type_name,
                &parsed.deployer_entity,
                parsed.component_index,
            );

            // Generate DescribeAbi for the instance type
            let source_module = contract_name.replace('-', "_");
            let abi_type_name = format!("{source_module}::{type_name_str}");
            let compact_addr =
                compute_compact_address(&parsed.deployer_entity, parsed.component_index.into());
            let describe_abi = generate_describe_abi_impl(
                &type_name,
                &DescribeAbiContext {
                    abi_type_name,
                    contract_ref_def_tokens: build_instance_ref_def_tokens(
                        contract_name,
                        instance_name,
                        &compact_addr,
                    ),
                },
            );

            module_items.push(quote! { #instance_type #describe_abi });

            // Track for ABI generation (use simple name; ABI generator adds module prefix)
            generated_refs.push(
                GeneratedContractRef::builder()
                    .type_name(type_name_str.clone())
                    .source_contract(contract_name.clone())
                    .ref_name(instance_name.clone())
                    .contract_ref_kind(ContractRefKind::Instance {
                        contract: GvmContract::new(
                            parsed.deployer_entity,
                            GvmComponentIndex::Specified(parsed.component_index),
                        ),
                    })
                    .build(),
            );

            // Generate component submodule if components are declared or auto-discovered
            let mut components = config.parse_components();
            if components.is_empty()
                && let Some(discovered) = auto_discover_components(contract_name)
            {
                components = discovered;
            }
            if !components.is_empty() {
                let component_submodule = generate_instance_components_submodule(
                    instance_name,
                    &parsed.deployer_entity,
                    parsed.component_index,
                    &components,
                    &mut generated_refs,
                    contract_name,
                );
                module_items.push(component_submodule);
            }
        }

        // Generate implementation type (if present)
        if let Some(impl_config) = &declaration.implementation {
            let Some(parsed) = impl_config.parse_code_id() else {
                let error_msg = format!(
                    "Invalid implementation configuration for '{contract_name}': \
                     {INVALID_IMPL_CONFIG_MSG}"
                );
                module_items.push(quote! {
                    compile_error!(#error_msg);
                });
                continue;
            };

            let type_name = format_ident!("Implementation");
            let type_name_str = type_name.to_string();

            // Generate the type
            let impl_type = generate_single_implementation_type(&type_name, contract_name, &parsed);

            // Generate DescribeAbi for the implementation type
            let source_module = contract_name.replace('-', "_");
            let abi_type_name = format!("{source_module}::{type_name_str}");
            let code_id_str =
                compute_compact_address(&parsed.pusher_entity, parsed.push_index.into());
            let describe_abi = generate_describe_abi_impl(
                &type_name,
                &DescribeAbiContext {
                    abi_type_name,
                    contract_ref_def_tokens: build_implementation_ref_def_tokens(
                        contract_name,
                        &code_id_str,
                    ),
                },
            );

            module_items.push(quote! { #impl_type #describe_abi });

            // Track for ABI generation (use simple name; ABI generator adds module prefix)
            generated_refs.push(
                GeneratedContractRef::builder()
                    .type_name(type_name_str)
                    .source_contract(contract_name.clone())
                    .ref_name("implementation".to_string())
                    .contract_ref_kind(ContractRefKind::Implementation {
                        code_id: GvmContractCodeId::new(parsed.pusher_entity, parsed.push_index),
                    })
                    .build(),
            );

            // Generate component submodule if components are declared or auto-discovered
            let mut components = impl_config.parse_components();
            if components.is_empty()
                && let Some(discovered) = auto_discover_components(contract_name)
            {
                components = discovered;
            }
            if !components.is_empty() {
                let component_submodule = generate_implementation_components_submodule(
                    contract_name,
                    &parsed.pusher_entity,
                    parsed.push_index,
                    &components,
                    &mut generated_refs,
                    contract_name,
                );
                module_items.push(component_submodule);
            }
        }

        if !module_items.is_empty() {
            let module_doc = format!(
                "Contract reference types for the `{contract_name}` contract.\n\n\
                 These types provide compile-time and runtime validation for\n\
                 component references to the external contract."
            );
            modules.push(quote! {
                #[doc = #module_doc]
                pub mod #module_name {
                    #(#module_items)*
                }
            });
        }
    }

    let tokens = if modules.is_empty() {
        quote! {}
    } else {
        quote! { #(#modules)* }
    };

    ConsumerRefTypesResult {
        tokens,
        generated_refs,
    }
}

/// Generate a single implementation type for consumer refs.
fn generate_single_implementation_type(
    type_name: &Ident,
    contract_name: &str,
    parsed: &ParsedCodeId,
) -> TokenStream2 {
    generate_implementation_type_tokens(
        type_name,
        contract_name,
        &parsed.pusher_entity,
        parsed.push_index,
    )
}

// =============================================================================
// Common trait implementations for contract ref wrapper types
// =============================================================================

/// Generate common trait implementations for a contract ref wrapper type.
///
/// This generates: BorshDeserialize, From, TryFrom, and Deref.
/// Uses fully qualified paths (::borsh::, ::genie::, etc.) to prevent caller shadowing.
fn generate_common_wrapper_traits(type_name: &Ident, error_context: &str) -> TokenStream2 {
    quote! {
        impl ::borsh::BorshDeserialize for #type_name {
            fn deserialize_reader<R: ::borsh::io::Read>(reader: &mut R) -> ::borsh::io::Result<Self> {
                let id = ::genie::GvmComponentId::deserialize_reader(reader)?;
                Self::new(id).map_err(|e| {
                    ::borsh::io::Error::new(
                        ::borsh::io::ErrorKind::InvalidData,
                        ::alloc::format!("{} validation failed: {}", #error_context, e),
                    )
                })
            }
        }

        impl ::core::convert::From<#type_name> for ::genie::GvmComponentId {
            fn from(val: #type_name) -> Self {
                val.0
            }
        }

        impl ::core::convert::TryFrom<::genie::GvmComponentId> for #type_name {
            type Error = ::genie::ContractRefError;

            fn try_from(id: ::genie::GvmComponentId) -> ::core::result::Result<Self, Self::Error> {
                Self::new(id)
            }
        }

        impl ::core::ops::Deref for #type_name {
            type Target = ::genie::GvmComponentId;

            fn deref(&self) -> &Self::Target {
                &self.0
            }
        }
    }
}

/// Generate byte literal array for an EntityId.
fn generate_entity_byte_literals(entity: &EntityId) -> Vec<proc_macro2::TokenStream> {
    entity
        .as_array()
        .iter()
        .map(|b| {
            let lit = proc_macro2::Literal::u8_suffixed(*b);
            quote! { #lit }
        })
        .collect()
}

// =============================================================================
// Component-level contract reference types
// =============================================================================

/// Generate a component type for an instance that validates both the instance and component_type_index.
fn generate_instance_component_type(
    type_name: &Ident,
    instance_name: &str,
    deployer_entity: &EntityId,
    component_index: VmComponentIndex,
    component_type_index: u32,
) -> TokenStream2 {
    let component_index_u32: u32 = component_index.into();
    let Ok(component_index_u8) = u8::try_from(component_index_u32) else {
        return quote! {
            compile_error!("component_index must be 0-255 (u8 range)");
        };
    };
    let component_index_literal = u32::from(component_index_u8);

    let doc_comment = format!(
        "Validated reference to the {type_name} component of the {instance_name} contract instance.\n\n\
         Validates both the contract address and component type index."
    );

    let byte_literals = generate_entity_byte_literals(deployer_entity);
    let common_traits = generate_common_wrapper_traits(type_name, "Instance component");

    quote! {
        #[doc = #doc_comment]
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, ::borsh::BorshSerialize)]
        pub struct #type_name(::genie::GvmComponentId);

        impl #type_name {
            /// The expected contract address for this instance.
            pub fn expected_contract() -> ::genie::GvmContract {
                let entity_bytes: [u8; 32] = [#(#byte_literals),*];
                let entity_id = ::genie::EntityId::from_bytes(entity_bytes);
                let vm_index = ::genie::VmComponentIndex::new(#component_index_literal);
                let component_index = ::genie::GvmComponentIndex::Specified(vm_index);
                ::genie::GvmContract::new(entity_id, component_index)
            }

            /// The expected component type index.
            pub const fn expected_component_type_index() -> u32 {
                #component_type_index
            }

            /// Create a new validated component reference.
            ///
            /// # Arguments
            ///
            /// * `id` - The component ID to validate.
            ///
            /// # Returns
            ///
            /// Returns `Ok(Self)` if the component matches the expected instance and type index,
            /// `Err(ContractRefError)` otherwise.
            ///
            /// # Errors
            ///
            /// Returns `ContractRefError::InstanceMismatch` if the contract address doesn't match.
            /// Returns `ContractRefError::ComponentTypeMismatch` if the component type index doesn't match.
            pub fn new(id: ::genie::GvmComponentId) -> ::core::result::Result<Self, ::genie::ContractRefError> {
                let expected_contract = Self::expected_contract();
                let actual_contract = *id.header().contract();
                if actual_contract != expected_contract {
                    return ::core::result::Result::Err(::genie::ContractRefError::InstanceMismatch {
                        expected: expected_contract,
                        actual: actual_contract,
                    });
                }

                let expected_type_index = Self::expected_component_type_index();
                let actual_type_index = id.header().component_code_id().component_type_index().as_u32();
                if actual_type_index != expected_type_index {
                    return ::core::result::Result::Err(::genie::ContractRefError::ComponentTypeMismatch {
                        expected: expected_type_index,
                        actual: actual_type_index,
                    });
                }

                ::core::result::Result::Ok(Self(id))
            }

            /// Get the underlying component ID.
            pub fn component_id(&self) -> &::genie::GvmComponentId {
                &self.0
            }
        }

        #common_traits
    }
}

/// Generate a component type for an implementation that validates both the code_id and component_type_index.
fn generate_implementation_component_type(
    type_name: &Ident,
    contract_name: &str,
    pusher_entity: &EntityId,
    push_index: GvmPushIndex,
    component_type_index: u32,
) -> TokenStream2 {
    let push_index_literal: u32 = push_index.into();

    let doc_comment = format!(
        "Validated reference to the {type_name} component of the {contract_name} implementation.\n\n\
         Validates both the code ID and component type index."
    );

    let byte_literals = generate_entity_byte_literals(pusher_entity);
    let common_traits = generate_common_wrapper_traits(type_name, "Implementation component");

    quote! {
        #[doc = #doc_comment]
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, ::borsh::BorshSerialize)]
        pub struct #type_name(::genie::GvmComponentId);

        impl #type_name {
            /// The expected contract code ID for this implementation.
            pub fn expected_code_id() -> ::genie::GvmContractCodeId {
                let entity_bytes: [u8; 32] = [#(#byte_literals),*];
                let pusher_entity = ::genie::EntityId::from_bytes(entity_bytes);
                let push_index = ::genie::GvmPushIndex::new(#push_index_literal);
                ::genie::GvmContractCodeId::new(pusher_entity, push_index)
            }

            /// The expected component type index.
            pub const fn expected_component_type_index() -> u32 {
                #component_type_index
            }

            /// Create a new validated component reference.
            ///
            /// # Arguments
            ///
            /// * `id` - The component ID to validate.
            ///
            /// # Returns
            ///
            /// Returns `Ok(Self)` if the component matches the expected implementation and type index,
            /// `Err(ContractRefError)` otherwise.
            ///
            /// # Errors
            ///
            /// Returns `ContractRefError::ImplementationMismatch` if the code ID doesn't match.
            /// Returns `ContractRefError::ComponentTypeMismatch` if the component type index doesn't match.
            pub fn new(id: ::genie::GvmComponentId) -> ::core::result::Result<Self, ::genie::ContractRefError> {
                let expected_code_id = Self::expected_code_id();
                let actual_code_id = id.header().component_code_id().contract_code_id();
                if actual_code_id != expected_code_id {
                    return ::core::result::Result::Err(::genie::ContractRefError::ImplementationMismatch {
                        expected: expected_code_id,
                        actual: actual_code_id,
                    });
                }

                let expected_type_index = Self::expected_component_type_index();
                let actual_type_index = id.header().component_code_id().component_type_index().as_u32();
                if actual_type_index != expected_type_index {
                    return ::core::result::Result::Err(::genie::ContractRefError::ComponentTypeMismatch {
                        expected: expected_type_index,
                        actual: actual_type_index,
                    });
                }

                ::core::result::Result::Ok(Self(id))
            }

            /// Get the underlying component ID.
            pub fn component_id(&self) -> &::genie::GvmComponentId {
                &self.0
            }
        }

        #common_traits
    }
}

/// Parameters for component submodule generation.
enum ComponentSubmoduleKind<'a> {
    Instance {
        instance_name: &'a str,
        deployer_entity: &'a EntityId,
        component_index: VmComponentIndex,
    },
    Implementation {
        contract_name: &'a str,
        pusher_entity: &'a EntityId,
        push_index: GvmPushIndex,
    },
}

/// Build type tokens and metadata for a single component.
fn build_component_type_tokens(
    comp: &ParsedComponentType,
    kind: &ComponentSubmoduleKind<'_>,
    source_contract: &str,
) -> (TokenStream2, GeneratedContractRef) {
    let type_name = format_ident!("{}", AsPascalCase(&comp.type_name).to_string());
    let type_name_str = type_name.to_string();
    let comp_type_name = &comp.type_name;

    let source_module = source_contract.replace('-', "_");

    let (module_prefix, ref_kind, type_tokens, describe_abi) = match kind {
        ComponentSubmoduleKind::Instance {
            instance_name,
            deployer_entity,
            component_index,
        } => {
            let compact_addr = compute_compact_address(deployer_entity, (*component_index).into());
            let abi_type_name = format!("{source_module}::{instance_name}::{type_name_str}");
            let ref_name = format!("{instance_name}::{comp_type_name}");
            let describe_abi_impl = generate_describe_abi_impl(
                &type_name,
                &DescribeAbiContext {
                    abi_type_name,
                    contract_ref_def_tokens: build_instance_component_ref_def_tokens(
                        source_contract,
                        &ref_name,
                        &compact_addr,
                        comp.type_index,
                    ),
                },
            );
            (
                (*instance_name).to_string(),
                ContractRefKind::InstanceComponent {
                    contract: GvmContract::new(
                        **deployer_entity,
                        GvmComponentIndex::Specified(*component_index),
                    ),
                    component_type_index: comp.type_index,
                },
                generate_instance_component_type(
                    &type_name,
                    instance_name,
                    deployer_entity,
                    *component_index,
                    comp.type_index,
                ),
                describe_abi_impl,
            )
        }
        ComponentSubmoduleKind::Implementation {
            contract_name,
            pusher_entity,
            push_index,
        } => {
            let code_id_str = compute_compact_address(pusher_entity, (*push_index).into());
            let abi_type_name = format!("{source_module}::implementation::{type_name_str}");
            let describe_abi_impl = generate_describe_abi_impl(
                &type_name,
                &DescribeAbiContext {
                    abi_type_name,
                    contract_ref_def_tokens: build_implementation_component_ref_def_tokens(
                        contract_name,
                        &code_id_str,
                        comp.type_index,
                    ),
                },
            );
            (
                "implementation".to_string(),
                ContractRefKind::ImplementationComponent {
                    code_id: GvmContractCodeId::new(**pusher_entity, *push_index),
                    component_type_index: comp.type_index,
                },
                generate_implementation_component_type(
                    &type_name,
                    contract_name,
                    pusher_entity,
                    *push_index,
                    comp.type_index,
                ),
                describe_abi_impl,
            )
        }
    };

    let tokens = quote! { #type_tokens #describe_abi };

    // Use unprefixed path as type_name; ABI generator adds source contract prefix
    // e.g., "alpha::Root" - becomes "token_mock::alpha::Root" in ABI
    let generated_ref = GeneratedContractRef::builder()
        .type_name(format!("{module_prefix}::{type_name_str}"))
        .source_contract(source_contract.to_string())
        .ref_name(format!("{module_prefix}::{comp_type_name}"))
        .contract_ref_kind(ref_kind)
        .build();

    (tokens, generated_ref)
}

/// Generate a submodule for component types (instance or implementation).
fn generate_components_submodule(
    kind: ComponentSubmoduleKind<'_>,
    components: &[ParsedComponentType],
    generated_refs: &mut Vec<GeneratedContractRef>,
    source_contract: &str,
) -> TokenStream2 {
    if components.is_empty() {
        return quote! {};
    }

    let (submodule_name, submodule_doc) = match &kind {
        ComponentSubmoduleKind::Instance { instance_name, .. } => (
            format_ident!("{}", instance_name),
            format!(
                "Component types for the `{instance_name}` contract instance.\n\n\
                 Each type validates both the contract address and the component type index."
            ),
        ),
        ComponentSubmoduleKind::Implementation { contract_name, .. } => (
            format_ident!("implementation"),
            format!(
                "Component types for the `{contract_name}` implementation.\n\n\
                 Each type validates both the code ID and the component type index."
            ),
        ),
    };

    let mut component_types = Vec::with_capacity(components.len());
    for comp in components {
        let (tokens, generated_ref) = build_component_type_tokens(comp, &kind, source_contract);
        component_types.push(tokens);
        generated_refs.push(generated_ref);
    }

    quote! {
        #[doc = #submodule_doc]
        pub mod #submodule_name {
            #(#component_types)*
        }
    }
}

/// Generate a submodule for instance components.
fn generate_instance_components_submodule(
    instance_name: &str,
    deployer_entity: &EntityId,
    component_index: VmComponentIndex,
    components: &[ParsedComponentType],
    generated_refs: &mut Vec<GeneratedContractRef>,
    source_contract: &str,
) -> TokenStream2 {
    generate_components_submodule(
        ComponentSubmoduleKind::Instance {
            instance_name,
            deployer_entity,
            component_index,
        },
        components,
        generated_refs,
        source_contract,
    )
}

/// Generate a submodule for implementation components.
fn generate_implementation_components_submodule(
    contract_name: &str,
    pusher_entity: &EntityId,
    push_index: GvmPushIndex,
    components: &[ParsedComponentType],
    generated_refs: &mut Vec<GeneratedContractRef>,
    source_contract: &str,
) -> TokenStream2 {
    generate_components_submodule(
        ComponentSubmoduleKind::Implementation {
            contract_name,
            pusher_entity,
            push_index,
        },
        components,
        generated_refs,
        source_contract,
    )
}

// =============================================================================
// Provider-side component reference types
// =============================================================================

/// Generate a component type that validates only the component type index.
///
/// Used when no code_id is configured for the provider contract.
fn generate_type_index_only_component_type(
    type_name: &Ident,
    component_name: &str,
    component_type_index: u32,
) -> TokenStream2 {
    let doc_comment = format!(
        "Validated reference to a {component_name} component (type index {component_type_index}).\n\n\
         Validates the component type index."
    );
    let common_traits = generate_common_wrapper_traits(type_name, "Component");

    quote! {
        #[doc = #doc_comment]
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, ::borsh::BorshSerialize)]
        pub struct #type_name(::genie::GvmComponentId);

        impl #type_name {
            /// The expected component type index.
            pub const fn expected_component_type_index() -> u32 {
                #component_type_index
            }

            /// Create a new validated component reference.
            ///
            /// # Arguments
            ///
            /// * `id` - The component ID to validate.
            ///
            /// # Returns
            ///
            /// Returns `Ok(Self)` if the component type index matches,
            /// `Err(ContractRefError::ComponentTypeMismatch)` otherwise.
            ///
            /// # Errors
            ///
            /// Returns `ContractRefError::ComponentTypeMismatch` if the component type
            /// index does not match the expected value.
            pub fn new(id: ::genie::GvmComponentId) -> ::core::result::Result<Self, ::genie::ContractRefError> {
                let expected = Self::expected_component_type_index();
                let actual = id.header().component_code_id().component_type_index().as_u32();
                if actual != expected {
                    return ::core::result::Result::Err(::genie::ContractRefError::ComponentTypeMismatch {
                        expected,
                        actual,
                    });
                }
                ::core::result::Result::Ok(Self(id))
            }

            /// Get the underlying component ID.
            pub fn component_id(&self) -> &::genie::GvmComponentId {
                &self.0
            }
        }

        #common_traits
    }
}

/// Convert `SelfRefComponentInfo` list to `ParsedComponentType` list.
fn self_ref_infos_to_parsed_components(
    components: &[SelfRefComponentInfo],
) -> Vec<ParsedComponentType> {
    components
        .iter()
        .map(|c| ParsedComponentType {
            type_index: c.component_type_index(),
            type_name: c.name().to_string(),
        })
        .collect()
}

/// Generate provider-side component reference types.
///
/// This generates a `pub mod component_refs` containing:
/// - An `implementation` submodule with per-component types (Root, Holder)
///   that validate code_id + component_type_index
/// - An `Implementation` type (if code_id declared)
/// - Instance types (Alpha, Beta) from `[package.metadata.genie.instances]`
/// - Per-instance component submodules (alpha::Root, alpha::Holder)
///
/// All types include DescribeAbi implementations.
///
/// # Arguments
///
/// * `components` - The contract's component info (names and type indices).
/// * `code_id` - Optional parsed code_id from the provider's own Cargo.toml.
/// * `instances` - Instance declarations from the provider's Cargo.toml.
///
/// # Returns
///
/// Token stream containing the `component_refs` module.
pub(crate) fn generate_provider_component_refs(
    components: &[SelfRefComponentInfo],
    code_id: Option<&ParsedCodeId>,
    instances: &BTreeMap<String, InstanceConfig>,
) -> TokenStream2 {
    if components.is_empty() && instances.is_empty() && code_id.is_none() {
        return quote! {};
    }

    let package_name = std::env::var("CARGO_PKG_NAME").unwrap_or_default();
    let parsed_components = self_ref_infos_to_parsed_components(components);

    let mut module_items = Vec::new();
    // Dummy vec for generated_refs (not used for ABI registration on provider side,
    // but required by the shared submodule generation functions).
    let mut generated_refs = Vec::new();

    // -------------------------------------------------------------------------
    // Implementation submodule: per-component types that validate code_id + type_index
    // -------------------------------------------------------------------------
    if let Some(parsed_code_id) = code_id {
        let submodule = generate_implementation_components_submodule(
            &package_name,
            &parsed_code_id.pusher_entity,
            parsed_code_id.push_index,
            &parsed_components,
            &mut generated_refs,
            &package_name,
        );
        module_items.push(submodule);
    } else if !components.is_empty() {
        // Without code_id, generate type-index-only component types in an
        // implementation submodule.
        let mut impl_component_items = Vec::new();
        for component in components {
            let type_name = format_ident!("{}", AsPascalCase(component.name()).to_string());
            let type_name_str = type_name.to_string();
            let component_type_index = component.component_type_index();

            let type_tokens = generate_type_index_only_component_type(
                &type_name,
                component.name(),
                component_type_index,
            );

            let abi_type_name = format!("component_refs::implementation::{type_name_str}");
            let describe_abi = generate_describe_abi_impl(
                &type_name,
                &DescribeAbiContext {
                    abi_type_name,
                    contract_ref_def_tokens: quote! {
                        ::genie::_describe_abi::AbiContractRefDef::implementation_component(
                            #package_name,
                            ::core::option::Option::<::alloc::string::String>::None,
                            #component_type_index,
                        )
                    },
                },
            );

            impl_component_items.push(quote! { #type_tokens #describe_abi });
        }

        let submodule_doc = format!(
            "Component types for the `{package_name}` implementation.\n\n\
             Each type validates the component type index."
        );
        module_items.push(quote! {
            #[doc = #submodule_doc]
            pub mod implementation {
                #(#impl_component_items)*
            }
        });
    }

    // -------------------------------------------------------------------------
    // Implementation type (only if code_id is present)
    // -------------------------------------------------------------------------
    if let Some(parsed_code_id) = code_id {
        let type_name = format_ident!("Implementation");

        let impl_tokens = generate_implementation_type_tokens(
            &type_name,
            &package_name,
            &parsed_code_id.pusher_entity,
            parsed_code_id.push_index,
        );

        let code_id_str = compute_compact_address(
            &parsed_code_id.pusher_entity,
            parsed_code_id.push_index.into(),
        );
        let abi_type_name = "component_refs::Implementation".to_string();
        let describe_abi = generate_describe_abi_impl(
            &type_name,
            &DescribeAbiContext {
                abi_type_name,
                contract_ref_def_tokens: build_implementation_ref_def_tokens(
                    &package_name,
                    &code_id_str,
                ),
            },
        );

        module_items.push(quote! { #impl_tokens #describe_abi });
    }

    // -------------------------------------------------------------------------
    // Instance types and their component submodules
    // -------------------------------------------------------------------------
    for (instance_name, config) in instances {
        let Some(parsed) = config.parse_contract() else {
            let error_msg = format!(
                "Invalid instance configuration for '{instance_name}': \
                 {INVALID_INSTANCE_CONFIG_MSG}"
            );
            module_items.push(quote! { compile_error!(#error_msg); });
            continue;
        };

        let type_name = format_ident!("{}", AsPascalCase(instance_name).to_string());
        let type_name_str = type_name.to_string();

        // Generate instance type
        let instance_type = generate_single_instance_type(
            &type_name,
            &parsed.deployer_entity,
            parsed.component_index,
        );

        // Generate DescribeAbi for the instance type
        let abi_type_name = format!("component_refs::{type_name_str}");
        let compact_addr =
            compute_compact_address(&parsed.deployer_entity, parsed.component_index.into());
        let describe_abi = generate_describe_abi_impl(
            &type_name,
            &DescribeAbiContext {
                abi_type_name,
                contract_ref_def_tokens: build_instance_ref_def_tokens(
                    &package_name,
                    instance_name,
                    &compact_addr,
                ),
            },
        );

        module_items.push(quote! { #instance_type #describe_abi });

        // Generate instance component submodule using the provider's own
        // component structure (no need for modules.json -- we already know it).
        if !parsed_components.is_empty() {
            let component_submodule = generate_instance_components_submodule(
                instance_name,
                &parsed.deployer_entity,
                parsed.component_index,
                &parsed_components,
                &mut generated_refs,
                &package_name,
            );
            module_items.push(component_submodule);
        }
    }

    quote! {
        /// Provider-side component reference types for this contract.
        ///
        /// These types can be imported by consumer contracts to reference
        /// specific components and instances of this contract.
        pub mod component_refs {
            #(#module_items)*
        }
    }
}

// =============================================================================
// Self-Reference Type Generation
// =============================================================================

/// Information about a component for self-ref generation.
#[derive(Clone, Debug)]
pub(crate) struct SelfRefComponentInfo {
    /// Module name (e.g., "root", "holder", "issuer").
    name: String,
    /// Component type index (role index in the contract).
    component_type_index: u32,
    /// Whether this component has routers (entry points or private functions).
    /// If true, the self-ref type will include embedded router fields.
    has_routers: bool,
}

impl SelfRefComponentInfo {
    pub(crate) fn new(name: String, component_type_index: u32, has_routers: bool) -> Self {
        Self {
            name,
            component_type_index,
            has_routers,
        }
    }

    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    pub(crate) fn component_type_index(&self) -> u32 {
        self.component_type_index
    }

    pub(crate) fn has_routers(&self) -> bool {
        self.has_routers
    }
}

/// Generate self-reference types for all components in the current contract.
///
/// Self-references validate at runtime that:
/// 1. The referenced component belongs to the same contract instance as the caller
/// 2. The component has the expected component type index
///
/// Unlike external contract refs (which validate hardcoded addresses), self-refs
/// validate contract identity dynamically since the contract address is not known
/// until deployment.
///
/// # Generated Module Structure
///
/// ```text
/// pub mod self_refs {
///     pub struct Holder(GvmComponentId);  // validates same-contract + type_index=1
///     pub struct Root(GvmComponentId);    // validates same-contract + type_index=0
///     pub struct Issuer(GvmComponentId);  // validates same-contract + type_index=2
/// }
/// ```
///
/// # Arguments
///
/// * `components` - List of component information (name and type index).
///
/// # Returns
///
/// Token stream containing the `self_refs` module with all component wrapper types.
pub(crate) fn generate_self_ref_types(components: &[SelfRefComponentInfo]) -> TokenStream2 {
    if components.is_empty() {
        return quote! {};
    }

    let self_ref_types: Vec<TokenStream2> = components
        .iter()
        .map(|component| {
            generate_single_self_ref_type(
                component.name(),
                component.component_type_index(),
                component.has_routers(),
            )
        })
        .collect();

    quote! {
        /// Self-reference types for components within this contract.
        ///
        /// These types validate at runtime that:
        /// 1. The referenced component belongs to the same contract instance as the caller
        /// 2. The component has the expected component type index
        ///
        /// Use these types in method signatures to ensure callers pass valid component
        /// references from the same contract instance.
        ///
        /// Components with entry points include embedded router fields (`.local` and `.remote`)
        /// for convenient method invocation directly on the self-ref type.
        pub mod self_refs {
            extern crate alloc;

            #(#self_ref_types)*
        }
    }
}

/// Generate a single self-reference wrapper type for a component.
///
/// # Arguments
///
/// * `component_name` - The module name (e.g., "holder", "issuer")
/// * `component_type_index` - The component type index in the contract
/// * `has_routers` - Whether this component has routers (entry/private functions)
fn generate_single_self_ref_type(
    component_name: &str,
    component_type_index: u32,
    has_routers: bool,
) -> TokenStream2 {
    let type_name = format_ident!("{}", AsPascalCase(component_name).to_string());
    let component_index_literal = component_type_index;

    if has_routers {
        generate_self_ref_type_with_routers(component_name, &type_name, component_index_literal)
    } else {
        generate_self_ref_type_without_routers(component_name, &type_name, component_index_literal)
    }
}

/// Generate a self-reference type WITH embedded router fields.
///
/// This variant includes `.local` and `.remote` fields for direct method invocation.
fn generate_self_ref_type_with_routers(
    component_name: &str,
    type_name: &Ident,
    component_type_index: u32,
) -> TokenStream2 {
    let doc_comment = format!(
        "Validated self-reference to a {component_name} component of this contract instance."
    );
    let module_ident = format_ident!("{}", component_name);
    let local_router_name = format_ident!(
        "{}EntryLocalRouter",
        AsPascalCase(component_name).to_string()
    );
    let remote_router_name = format_ident!(
        "{}EntryRemoteRouter",
        AsPascalCase(component_name).to_string()
    );

    let validation_logic = generate_self_ref_validation_logic(component_type_index);
    let common_traits = generate_self_ref_wrapper_traits_with_routers(
        type_name,
        &module_ident,
        &local_router_name,
        &remote_router_name,
    );

    let type_name_str = type_name.to_string();
    let abi_type_name = format!("self_refs::{type_name_str}");
    let describe_abi = generate_describe_abi_impl(
        type_name,
        &DescribeAbiContext {
            abi_type_name,
            contract_ref_def_tokens: build_self_ref_def_tokens(
                component_name,
                component_type_index,
            ),
        },
    );

    quote! {
        #[doc = #doc_comment]
        ///
        /// This type validates at runtime that:
        /// - The component belongs to the same contract instance as the caller
        /// - The component has the expected component type index
        ///
        /// Includes embedded router fields for convenient method invocation:
        /// - `.local` - For synchronous calls to components on the same entity
        /// - `.remote` - For asynchronous calls to components on any entity
        #[derive(Clone, Copy, Debug)]
        pub struct #type_name {
            component_id: ::genie::GvmComponentId,
            /// Local router for synchronous calls to this component (same entity).
            pub local: super::#module_ident::#local_router_name,
            /// Remote router for asynchronous calls to this component (any entity).
            pub remote: super::#module_ident::#remote_router_name,
        }

        impl #type_name {
            /// Component type index for this component (compile-time constant).
            pub const COMPONENT_TYPE_INDEX: u32 = #component_type_index;

            #validation_logic

            /// Get the underlying component ID.
            pub fn component_id(&self) -> &::genie::GvmComponentId {
                &self.component_id
            }
        }

        #common_traits
        #describe_abi
    }
}

/// Generate a self-reference type WITHOUT router fields (simple tuple struct).
///
/// This variant is used for components that have no entry points.
fn generate_self_ref_type_without_routers(
    component_name: &str,
    type_name: &Ident,
    component_type_index: u32,
) -> TokenStream2 {
    let doc_comment = format!(
        "Validated self-reference to a {component_name} component of this contract instance."
    );

    let validation_logic = generate_self_ref_validation_logic(component_type_index);
    let common_traits = generate_self_ref_wrapper_traits_without_routers(type_name);

    let type_name_str = type_name.to_string();
    let abi_type_name = format!("self_refs::{type_name_str}");
    let describe_abi = generate_describe_abi_impl(
        type_name,
        &DescribeAbiContext {
            abi_type_name,
            contract_ref_def_tokens: build_self_ref_def_tokens(
                component_name,
                component_type_index,
            ),
        },
    );

    quote! {
        #[doc = #doc_comment]
        ///
        /// This type validates at runtime that:
        /// - The component belongs to the same contract instance as the caller
        /// - The component has the expected component type index
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, ::borsh::BorshSerialize)]
        pub struct #type_name(::genie::GvmComponentId);

        impl #type_name {
            /// Component type index for this component (compile-time constant).
            pub const COMPONENT_TYPE_INDEX: u32 = #component_type_index;

            #validation_logic

            /// Get the underlying component ID.
            pub fn component_id(&self) -> &::genie::GvmComponentId {
                &self.0
            }
        }

        #common_traits
        #describe_abi
    }
}

/// Generate the validation logic for self-reference `new()` method.
///
/// This is shared between both router and non-router variants.
fn generate_self_ref_validation_logic(component_type_index: u32) -> TokenStream2 {
    quote! {
        /// Create a new validated self-reference.
        ///
        /// # Arguments
        ///
        /// * `id` - The component ID to validate.
        ///
        /// # Returns
        ///
        /// Returns `Ok(Self)` if the component belongs to the same contract instance
        /// and has the expected component type index.
        ///
        /// # Errors
        ///
        /// * `SelfRefError::ContractMismatch` - Component belongs to a different contract
        /// * `SelfRefError::ComponentTypeMismatch` - Component has wrong type index
        pub fn new(id: ::genie::GvmComponentId) -> ::core::result::Result<Self, ::genie::SelfRefError> {
            // Get the current contract from the execution context
            let current = ::genie::Component::current_operation_context().to;
            let current_contract = *current.header().contract();
            let target_contract = *id.header().contract();

            // Validate same contract instance
            if current_contract != target_contract {
                return ::core::result::Result::Err(::genie::SelfRefError::ContractMismatch {
                    expected: current_contract,
                    actual: target_contract,
                });
            }

            // Validate component type index
            let actual_index = id.header().component_code_id().component_type_index().as_u32();
            if actual_index != #component_type_index {
                return ::core::result::Result::Err(::genie::SelfRefError::ComponentTypeMismatch {
                    expected: #component_type_index,
                    actual: actual_index,
                });
            }

            Self::new_unchecked(id)
        }
    }
}

/// Generate common trait implementations shared by all self-reference types.
///
/// These traits are identical regardless of whether the type has routers:
/// - `BorshDeserialize`: Conditional validation based on `genie_contract` feature
/// - `TryFrom<GvmComponentId>`: Conditional validation based on `genie_contract` feature
///
/// When `genie_contract` feature is enabled (compiling the contract itself):
///   - Full validation via `new()` (contract match + type index)
///
/// When `genie_contract` feature is NOT enabled (used as 3rd party dependency):
///   - Type-only validation (component type index only)
fn generate_self_ref_common_traits(type_name: &Ident) -> TokenStream2 {
    quote! {
        impl #type_name {
            /// Create a self-reference with context-appropriate validation.
            ///
            /// - When compiling the contract itself: full validation via `new()`
            /// - When used as 3rd party dependency: type index validation only
            fn validated(id: ::genie::GvmComponentId) -> ::core::result::Result<Self, ::genie::SelfRefError> {
                #[cfg(feature = "genie_contract")]
                { Self::new(id) }

                #[cfg(not(feature = "genie_contract"))]
                {
                    let actual_index = id.header().component_code_id().component_type_index().as_u32();
                    if actual_index != Self::COMPONENT_TYPE_INDEX {
                        return ::core::result::Result::Err(::genie::SelfRefError::ComponentTypeMismatch {
                            expected: Self::COMPONENT_TYPE_INDEX,
                            actual: actual_index,
                        });
                    }
                    Self::new_unchecked(id)
                }
            }
        }

        impl ::borsh::BorshDeserialize for #type_name {
            fn deserialize_reader<R: ::borsh::io::Read>(reader: &mut R) -> ::borsh::io::Result<Self> {
                let id = ::genie::GvmComponentId::deserialize_reader(reader)?;
                Self::validated(id).map_err(|e| {
                    ::borsh::io::Error::new(
                        ::borsh::io::ErrorKind::InvalidData,
                        ::alloc::format!("Self-ref validation failed: {}", e),
                    )
                })
            }
        }

        impl ::core::convert::TryFrom<::genie::GvmComponentId> for #type_name {
            type Error = ::genie::SelfRefError;

            fn try_from(id: ::genie::GvmComponentId) -> ::core::result::Result<Self, Self::Error> {
                Self::validated(id)
            }
        }
    }
}

/// Generate wrapper traits for self-reference types WITH routers.
///
/// Includes custom Borsh serialization that only serializes the component ID
/// (routers are reconstructed on deserialization).
fn generate_self_ref_wrapper_traits_with_routers(
    type_name: &Ident,
    module_ident: &Ident,
    local_router_name: &Ident,
    remote_router_name: &Ident,
) -> TokenStream2 {
    let common_traits = generate_self_ref_common_traits(type_name);

    quote! {
        impl #type_name {
            /// Create a new self-reference without validation (internal use only).
            ///
            /// This is used after validation has already been performed.
            fn new_unchecked(id: ::genie::GvmComponentId) -> ::core::result::Result<Self, ::genie::SelfRefError> {
                ::core::result::Result::Ok(Self {
                    component_id: id,
                    local: super::#module_ident::#local_router_name::new(id),
                    remote: super::#module_ident::#remote_router_name::new(id),
                })
            }
        }

        impl ::borsh::BorshSerialize for #type_name {
            fn serialize<W: ::borsh::io::Write>(&self, writer: &mut W) -> ::borsh::io::Result<()> {
                self.component_id.serialize(writer)
            }
        }

        #common_traits

        impl PartialEq for #type_name {
            fn eq(&self, other: &Self) -> bool {
                self.component_id == other.component_id
            }
        }

        impl Eq for #type_name {}

        impl ::core::hash::Hash for #type_name {
            fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
                self.component_id.hash(state);
            }
        }

        impl ::core::convert::From<#type_name> for ::genie::GvmComponentId {
            fn from(val: #type_name) -> Self {
                val.component_id
            }
        }

        impl ::core::ops::Deref for #type_name {
            type Target = ::genie::GvmComponentId;

            fn deref(&self) -> &Self::Target {
                &self.component_id
            }
        }
    }
}

/// Generate wrapper traits for self-reference types WITHOUT routers.
///
/// Uses derive-based Borsh serialization since the struct is a simple tuple.
fn generate_self_ref_wrapper_traits_without_routers(type_name: &Ident) -> TokenStream2 {
    let common_traits = generate_self_ref_common_traits(type_name);

    quote! {
        impl #type_name {
            /// Create a new self-reference without validation (internal use only).
            ///
            /// This is used after validation has already been performed.
            fn new_unchecked(id: ::genie::GvmComponentId) -> ::core::result::Result<Self, ::genie::SelfRefError> {
                ::core::result::Result::Ok(Self(id))
            }
        }

        #common_traits

        impl ::core::convert::From<#type_name> for ::genie::GvmComponentId {
            fn from(val: #type_name) -> Self {
                val.0
            }
        }

        impl ::core::ops::Deref for #type_name {
            type Target = ::genie::GvmComponentId;

            fn deref(&self) -> &Self::Target {
                &self.0
            }
        }
    }
}
