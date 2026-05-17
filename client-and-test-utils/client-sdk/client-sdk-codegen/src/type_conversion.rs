//! Converts ABI v1 type trees into Rust token streams.
//!
//! This module handles two similar but distinct ABI type enums:
//! - `AbiMethodValueType`: Used in method parameters/returns (no inline struct/enum)
//! - `AbiValueType`: Used in type definitions (includes struct/enum definitions)
//!
//! Both share the same conversion logic for common variants (primitives, arrays, etc.),
//! implemented via a common internal helper to avoid duplication.

use gen_contract_metadata::abi::abi_v1::{
    AbiContractRefDef, AbiEnumDef, AbiImportedDef, AbiMethodValueType, AbiSelfStorageSchema,
    AbiStructDef, AbiTypeDefinition, AbiValueType, AbiVariant, AbiVariantFields,
    CONTRACT_REF_SEPARATOR, PrimitiveType, parse_compact_address,
};
use gen_contract_metadata::abi::storage_key_to_hex;
use gen_system_types::system_types;
use heck::{ToSnakeCase, ToUpperCamelCase};
use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};
use std::collections::{BTreeMap, HashSet};
use syn::{Ident, Result, parse_str};

// =============================================================================
// System Types Configuration
// =============================================================================

/// The expected path prefix for imported system types.
/// Only types from the `genie` crate are supported.
pub const IMPORTED_TYPE_PATH_PREFIX: &str = "genie::";

// =============================================================================
// Contract Reference Types
// =============================================================================

/// Collected contract reference metadata for generating type-safe wrapper modules.
///
/// Contract references are grouped by source contract name, with each group
/// containing the individual reference types (instances and implementations).
#[derive(Debug, Default)]
pub struct ContractRefRegistry {
    /// Map from source contract name (e.g., "token-mock") to its reference types.
    /// Uses BTreeMap for deterministic iteration order in generated code.
    /// Inner map is keyed by type_name for O(log n) duplicate checks and lookups.
    refs_by_source: BTreeMap<String, BTreeMap<String, AbiContractRefDef>>,
}

impl ContractRefRegistry {
    /// Register a contract reference type.
    ///
    /// Duplicates (same type_name for the same source contract) are ignored to prevent
    /// duplicate type definitions when multiple ABIs reference the same contract-ref type.
    ///
    /// # Panics
    /// Panics if called with a SelfRef variant. SelfRefs should be registered with
    /// `SelfRefRegistry` instead.
    pub fn register(&mut self, type_name: &str, def: &AbiContractRefDef) {
        assert!(
            !def.is_self_ref(),
            "ContractRefRegistry::register called with SelfRef type `{type_name}`. \
             Use SelfRefRegistry for self-reference types."
        );
        let source = def.component_code_name().as_ref().replace('-', "_");
        let refs = self.refs_by_source.entry(source.clone()).or_default();

        // Strip the source module prefix if present (e.g., "token_mock::Alpha" -> "Alpha")
        let expected_prefix = format!("{source}{CONTRACT_REF_SEPARATOR}");
        let relative_name = type_name
            .strip_prefix(&expected_prefix)
            .unwrap_or(type_name);

        // Use entry API for O(log n) duplicate check and insert
        refs.entry(relative_name.to_string())
            .or_insert_with(|| def.clone());
    }

    /// Get the source contract for a given type name.
    ///
    /// Handles both fully-qualified names (e.g., `token_mock::alpha::Root`)
    /// and relative names (e.g., `alpha::Root`).
    pub fn source_contract_for(&self, type_name: &str) -> Option<&str> {
        for (source, refs) in &self.refs_by_source {
            // Check relative name directly
            if refs.contains_key(type_name) {
                return Some(source);
            }
            // Check if it's a fully-qualified name with this source prefix
            let expected_prefix = format!("{source}{CONTRACT_REF_SEPARATOR}");
            if let Some(relative) = type_name.strip_prefix(&expected_prefix)
                && refs.contains_key(relative)
            {
                return Some(source);
            }
        }
        None
    }

    /// Generate modules for all registered contract references.
    ///
    /// Returns a list of module token streams, one per source contract.
    /// BTreeMap ensures deterministic iteration order by type name.
    pub fn generate_modules(&self) -> Vec<TokenStream2> {
        self.refs_by_source
            .iter()
            .map(|(source_contract, refs)| generate_contract_ref_module(source_contract, refs))
            .collect()
    }

    /// Check if the registry is empty.
    pub fn is_empty(&self) -> bool {
        self.refs_by_source.is_empty()
    }

    /// Get all source contract module names for generating re-exports.
    ///
    /// Returns deduplicated module identifiers in snake_case (e.g., `token_mock`).
    /// Filters out reserved names (storage, events, errors) to prevent conflicts
    /// with generated modules. See [`crate::reserved_names::RESERVED_MODULE_NAMES`].
    /// These should be re-exported at the component level with `pub use super::{modules};`
    pub fn source_module_idents(&self) -> Vec<Ident> {
        use crate::reserved_names::is_reserved_module_name;

        let mut seen = HashSet::new();
        self.refs_by_source
            .keys()
            .map(|source| source.to_snake_case())
            .filter(|snake_name| {
                // Filter out reserved names to prevent conflict with generated modules
                !is_reserved_module_name(snake_name) && seen.insert(snake_name.clone())
            })
            .map(|snake_name| format_ident!("{}", snake_name))
            .collect()
    }

    /// Resolve a contract ref type to its wrapper type tokens.
    ///
    /// Generates paths like `token_mock::Alpha` or `token_mock::alpha::Holder`.
    ///
    /// Registry type names are relative to the source contract (e.g., `Alpha`,
    /// `alpha::Holder`). This method prefixes with the source contract module
    /// to produce fully-qualified paths for `ContractRefTypeName::parse`.
    ///
    /// For component-level code, requires `pub use super::token_mock;` re-export.
    /// For protocol-level code, the module is a direct sibling.
    ///
    /// Returns `None` if the type is not a contract reference.
    pub fn resolve_contract_ref_type(&self, ty: &AbiMethodValueType) -> Option<TokenStream2> {
        // Contract refs in method parameters are always Named references (e.g., "Alpha").
        // The ABI generator registers them as named types in the types section.
        let AbiMethodValueType::Named(name) = ty else {
            return None;
        };

        let name_str = name.as_ref();
        // Only process if registered as a contract ref type
        let source = self.source_contract_for(name_str)?;

        // Get the relative name (strip source prefix if present)
        let expected_prefix = format!("{source}{CONTRACT_REF_SEPARATOR}");
        let relative_name = name_str.strip_prefix(&expected_prefix).unwrap_or(name_str);

        // Prefix with source contract module to produce a fully-qualified path
        // e.g., "Alpha" → "token_mock::Alpha", "alpha::Holder" → "token_mock::alpha::Holder"
        let qualified = format!(
            "{}{}{}",
            source.to_snake_case(),
            CONTRACT_REF_SEPARATOR,
            relative_name
        );
        Some(contract_ref_path_to_tokens(&qualified, false))
    }
}

// =============================================================================
// Self-Reference Types
// =============================================================================

/// Self-ref data extracted from `AbiContractRefDef::SelfRef` variant.
#[derive(Debug, Clone)]
struct SelfRefData {
    component_name: String,
    component_type_index: u32,
}

/// Collected self-reference metadata for generating type-safe wrapper modules.
///
/// Self-references are component references within the same contract instance.
/// Unlike contract refs (which validate against known addresses), self-refs validate
/// that a component belongs to the same contract instance and has the correct type index.
#[derive(Debug, Default)]
pub struct SelfRefRegistry {
    /// Map from component name (PascalCase, e.g., "Root", "Holder") to its data.
    /// Uses BTreeMap for deterministic iteration order in generated code.
    refs: BTreeMap<String, SelfRefData>,
}

impl SelfRefRegistry {
    /// Register a self-reference type from an `AbiContractRefDef`.
    ///
    /// Only processes `SelfRef` variants; other variants are ignored.
    /// Duplicates are ignored (first registration wins).
    pub fn register(&mut self, def: &AbiContractRefDef) {
        if let AbiContractRefDef::SelfRef {
            component_name,
            component_type_index,
        } = def
        {
            let type_name = component_name.as_ref().to_upper_camel_case();
            self.refs.entry(type_name).or_insert_with(|| SelfRefData {
                component_name: component_name.to_string(),
                component_type_index: *component_type_index,
            });
        }
    }

    /// Recursively collect self-ref types from an ABI method value type.
    ///
    /// This walks the type tree and registers any ContractRef::SelfRef types found.
    pub fn collect_from_method_type(&mut self, ty: &AbiMethodValueType) {
        ty.for_each_recursive(&mut |node| self.register_if_self_ref(node));
    }

    /// Register a node if it's a self-ref type.
    fn register_if_self_ref(&mut self, node: &AbiMethodValueType) {
        if let AbiMethodValueType::ContractRef(def) = node
            && def.is_self_ref()
        {
            self.register(def);
        }
    }

    /// Check if the registry is empty.
    pub fn is_empty(&self) -> bool {
        self.refs.is_empty()
    }

    /// Generate the self_refs module containing wrapper types.
    ///
    /// Self-ref wrappers are lightweight typed wrappers around `GvmComponentId`.
    /// Validation happens at runtime on the contract side during deserialization.
    pub fn generate_module(&self) -> TokenStream2 {
        if self.refs.is_empty() {
            return quote!();
        }

        let wrapper_types: Vec<_> = self
            .refs
            .iter()
            .map(|(type_name, data)| generate_self_ref_wrapper(type_name, data))
            .collect();

        quote! {
            /// Self-reference types for components within the same contract instance.
            ///
            /// These types are lightweight wrappers around `GvmComponentId`.
            /// Validation is performed on the contract side at runtime.
            ///
            /// # Example
            ///
            /// ```ignore
            /// use my_contract_client::self_refs;
            ///
            /// let holder_ref = self_refs::Holder::new(holder_id);
            /// client.some_method(holder_ref).await?;
            /// ```
            pub mod self_refs {
                #(#wrapper_types)*
            }
        }
    }

    /// Resolve a self-ref type to its wrapper type tokens.
    ///
    /// Returns `Some(tokens)` if the ABI type is a ContractRef::SelfRef, `None` otherwise.
    /// The generated path is `self_refs::TypeName`.
    pub fn resolve_self_ref_type(&self, ty: &AbiMethodValueType) -> Option<TokenStream2> {
        let AbiMethodValueType::ContractRef(def) = ty else {
            return None;
        };
        let component_name = def.self_ref_component_name()?;
        let type_name = component_name.as_ref().to_upper_camel_case();
        let type_ident = format_ident!("{}", type_name);
        Some(quote!(self_refs::#type_ident))
    }
}

// =============================================================================
// Shared Wrapper Generation Helpers
// =============================================================================

/// Generate common methods for self-ref wrappers (non-validating `new()`).
fn generate_wrapper_common_methods(new_doc: &str) -> TokenStream2 {
    let new_doc_comments = generate_doc_comment(new_doc);

    quote! {
        #new_doc_comments
        pub fn new(id: ::client_sdk::types::GvmComponentId) -> Self {
            Self(id)
        }

        /// Returns the underlying `GvmComponentId`.
        pub fn component_id(&self) -> &::client_sdk::types::GvmComponentId {
            &self.0
        }

        /// Consumes the wrapper and returns the underlying `GvmComponentId`.
        pub fn into_inner(self) -> ::client_sdk::types::GvmComponentId {
            self.0
        }
    }
}

/// Generate common methods for contract-ref wrappers (`new_without_validation()`).
///
/// Contract refs have a separate validating `new()` generated per-type.
fn generate_wrapper_common_impls(new_without_validation_doc: &str) -> TokenStream2 {
    let new_doc_comments = generate_doc_comment(new_without_validation_doc);

    quote! {
        #new_doc_comments
        pub fn new_without_validation(id: ::client_sdk::types::GvmComponentId) -> Self {
            Self(id)
        }

        /// Returns the underlying `GvmComponentId`.
        pub fn component_id(&self) -> &::client_sdk::types::GvmComponentId {
            &self.0
        }

        /// Consumes the wrapper and returns the underlying `GvmComponentId`.
        pub fn into_inner(self) -> ::client_sdk::types::GvmComponentId {
            self.0
        }
    }
}

/// Generate common trait implementations for component ID wrappers.
///
/// Shared by both contract-ref and self-ref wrappers.
/// `From<GvmComponentId>` is NOT included here because contract refs require validation;
/// self-ref callers add it separately.
fn generate_wrapper_trait_impls(type_ident: &Ident) -> TokenStream2 {
    quote! {
        impl ::core::convert::From<#type_ident> for ::client_sdk::types::GvmComponentId {
            fn from(wrapper: #type_ident) -> Self {
                wrapper.0
            }
        }

        impl ::core::convert::AsRef<::client_sdk::types::GvmComponentId> for #type_ident {
            fn as_ref(&self) -> &::client_sdk::types::GvmComponentId {
                &self.0
            }
        }

        impl ::core::ops::Deref for #type_ident {
            type Target = ::client_sdk::types::GvmComponentId;

            fn deref(&self) -> &Self::Target {
                &self.0
            }
        }

        impl ::borsh::BorshDeserialize for #type_ident {
            fn deserialize_reader<R: ::std::io::Read>(reader: &mut R) -> ::std::io::Result<Self> {
                let id = ::client_sdk::types::GvmComponentId::deserialize_reader(reader)?;
                // Note: Deserialization does NOT validate. Use new() for validation.
                Ok(Self(id))
            }
        }
    }
}

/// Generate a single self-reference wrapper type.
///
/// The generated type is a simple wrapper around `GvmComponentId` with no
/// client-side validation. Validation happens at runtime on the contract side.
fn generate_self_ref_wrapper(type_name: &str, data: &SelfRefData) -> TokenStream2 {
    let type_ident = format_ident!("{}", type_name);
    let component_name = &data.component_name;
    let type_index = data.component_type_index;

    let struct_doc = format!(
        "Type-safe wrapper for a `{component_name}` component reference within the same contract.\n\n\
This is a simple wrapper around `GvmComponentId`. Validation happens at runtime\n\
on the contract side when the self-ref is deserialized."
    );

    let new_doc = format!(
        "Creates a new `{type_name}` reference.\n\n\
# Arguments\n\n\
* `id` - The component ID to wrap\n\n\
# Note\n\n\
No client-side validation is performed. The contract will validate\n\
the component ID at runtime during deserialization."
    );

    let struct_doc_comments = generate_doc_comment(&struct_doc);
    let common_methods = generate_wrapper_common_methods(&new_doc);
    let trait_impls = generate_wrapper_trait_impls(&type_ident);

    quote! {
        #struct_doc_comments
        #[derive(Debug, Clone, Copy, PartialEq, Eq, ::borsh::BorshSerialize, ::serde::Serialize, ::serde::Deserialize)]
        pub struct #type_ident(::client_sdk::types::GvmComponentId);

        impl #type_ident {
            /// Expected component type index for this self-ref type.
            pub const EXPECTED_TYPE_INDEX: u32 = #type_index;

            #common_methods
        }

        impl ::core::convert::From<::client_sdk::types::GvmComponentId> for #type_ident {
            fn from(id: ::client_sdk::types::GvmComponentId) -> Self {
                Self(id)
            }
        }

        #trait_impls
    }
}

// =============================================================================
// Contract Ref Path Parsing
// =============================================================================

/// Parsed contract reference type name from the ABI.
///
/// ABI type names are prefixed with the source contract module:
/// - `"token_mock::Alpha"` → module="token_mock", submodule=None, type_name="Alpha"
/// - `"token_mock::alpha::Holder"` → module="token_mock", submodule=Some("alpha"), type_name="Holder"
struct ContractRefTypeName<'a> {
    /// Source contract module (e.g., "token_mock")
    module: &'a str,
    /// Optional submodule for component-level refs (e.g., "alpha")
    submodule: Option<&'a str>,
    /// Type name (e.g., "Alpha", "Holder")
    type_name: &'a str,
}

/// Error returned when parsing a contract ref type name fails.
struct ContractRefTypeNameError {
    name: String,
    segment_count: usize,
}

impl ContractRefTypeNameError {
    /// Generate a compile_error! token stream for this error.
    fn to_compile_error(&self) -> TokenStream2 {
        let msg = format!(
            "Invalid contract ref type name `{}`: expected 2 or 3 segments (module::Type or \
             module::submodule::Type), got {} segments",
            self.name, self.segment_count
        );
        quote! { compile_error!(#msg); }
    }
}

impl<'a> ContractRefTypeName<'a> {
    /// Parse an ABI type name into its components.
    ///
    /// Valid formats:
    /// - `"module::Type"` (2 segments) - top-level contract ref
    /// - `"module::submodule::Type"` (3 segments) - component-level contract ref
    ///
    /// # Errors
    ///
    /// Returns an error if the name has fewer than 2 or more than 3 segments.
    fn parse(abi_type_name: &'a str) -> core::result::Result<Self, ContractRefTypeNameError> {
        let parts: Vec<&str> = abi_type_name.split(CONTRACT_REF_SEPARATOR).collect();
        match parts.len() {
            2 => Ok(Self {
                module: parts[0],
                submodule: None,
                type_name: parts[1],
            }),
            3 => Ok(Self {
                module: parts[0],
                submodule: Some(parts[1]),
                type_name: parts[2],
            }),
            n => Err(ContractRefTypeNameError {
                name: abi_type_name.to_string(),
                segment_count: n,
            }),
        }
    }

    /// Convert to Rust path tokens.
    ///
    /// `use_super` adds `super::` prefix for references from within component modules.
    fn to_tokens(&self, use_super: bool) -> TokenStream2 {
        let module_ident = format_ident!("{}", self.module.to_snake_case());
        let type_ident = format_ident!("{}", self.type_name.to_upper_camel_case());

        if let Some(submodule) = self.submodule {
            let submodule_ident = format_ident!("{}", submodule.to_snake_case());
            if use_super {
                quote!(super::#module_ident::#submodule_ident::#type_ident)
            } else {
                quote!(#module_ident::#submodule_ident::#type_ident)
            }
        } else if use_super {
            quote!(super::#module_ident::#type_ident)
        } else {
            quote!(#module_ident::#type_ident)
        }
    }
}

/// Convert a contract ref ABI type name to Rust path tokens.
///
/// Returns a `compile_error!` if the type name format is invalid.
pub fn contract_ref_path_to_tokens(abi_type_name: &str, use_super: bool) -> TokenStream2 {
    match ContractRefTypeName::parse(abi_type_name) {
        Ok(parsed) => parsed.to_tokens(use_super),
        Err(e) => e.to_compile_error(),
    }
}

/// Generate a module containing contract reference wrapper types for a source contract.
///
/// Registry type names are **relative** to the source contract:
/// - 1 segment (`"Alpha"`) → top-level type in the module
/// - 2 segments (`"alpha::Holder"`) → nested in a submodule (`pub mod alpha { ... }`)
///
/// Component-level refs (with `component_type_index`) are organized into nested submodules.
/// For example, `alpha::Root` is generated in `pub mod alpha { pub struct Root(...); }`.
fn generate_contract_ref_module(
    source_contract: &str,
    refs: &BTreeMap<String, AbiContractRefDef>,
) -> TokenStream2 {
    let module_name = format_ident!("{}", source_contract.to_snake_case());

    // Separate top-level types from component types (which need submodules).
    // Names are relative to the source contract, so:
    //   "Alpha"            → 1 segment → top-level
    //   "alpha::Holder"    → 2 segments → submodule "alpha", type "Holder"
    let mut top_level_types = Vec::new();
    let mut submodule_types: BTreeMap<String, Vec<(String, AbiContractRefDef)>> = BTreeMap::new();

    for (type_name, def) in refs {
        let parts: Vec<&str> = type_name.split(CONTRACT_REF_SEPARATOR).collect();
        match parts.len() {
            1 => {
                // Top-level type (e.g., "Alpha")
                top_level_types.push(generate_contract_ref_wrapper(parts[0], def));
            }
            2 => {
                // Submodule type (e.g., "alpha::Holder")
                submodule_types
                    .entry(parts[0].to_snake_case())
                    .or_default()
                    .push((parts[1].to_string(), def.clone()));
            }
            n => {
                let msg = format!(
                    "Invalid contract ref type name `{type_name}`: expected 1 or 2 segments \
                     (Type or submodule::Type), got {n} segments"
                );
                top_level_types.push(quote! { compile_error!(#msg); });
            }
        }
    }

    // Generate submodules for component types
    let submodules: Vec<TokenStream2> = submodule_types
        .into_iter()
        .map(|(submodule_name, components)| {
            let submodule_ident = format_ident!("{}", submodule_name);
            let component_types: Vec<_> = components
                .iter()
                .map(|(name, def)| generate_contract_ref_wrapper(name, def))
                .collect();

            let submodule_doc = format!(
                "Component types for the `{submodule_name}` contract instance/implementation."
            );

            quote! {
                #[doc = #submodule_doc]
                pub mod #submodule_ident {
                    #(#component_types)*
                }
            }
        })
        .collect();

    let module_doc = format!(
        "Contract reference types for the `{source_contract}` contract.\n\n\
         These types are simple wrappers around `GvmComponentId`. Validation happens\n\
         at runtime on the contract side."
    );

    quote! {
        #[doc = #module_doc]
        pub mod #module_name {
            #(#top_level_types)*
            #(#submodules)*
        }
    }
}

/// Parsed contract reference parameters for code generation.
#[derive(bon::Builder)]
struct ContractRefParams {
    /// The entity bytes (deployer or pusher)
    entity_bytes: Vec<u8>,
    /// The index (component_index or push_index)
    index: u32,
    /// Optional component type index for component-level refs
    type_index: Option<u32>,
    /// Whether this is an instance (true) or implementation (false)
    is_instance: bool,
    /// Entity hex string for documentation
    entity_hex: String,
}

impl ContractRefParams {
    /// Generate validation code and documentation for this contract ref.
    fn generate_validation(&self) -> (TokenStream2, String, &'static str, &'static str) {
        let entity_bytes = &self.entity_bytes;
        let index = self.index;

        if self.is_instance {
            let (entity_const, index_const) = (
                format_ident!("EXPECTED_DEPLOYER"),
                format_ident!("EXPECTED_COMPONENT_INDEX"),
            );

            if let Some(type_index) = self.type_index {
                (
                    quote! {
                        const #entity_const: [u8; 32] = [#(#entity_bytes),*];
                        const #index_const: u32 = #index;
                        const EXPECTED_TYPE_INDEX: u32 = #type_index;
                        ::client_sdk::validation::validate_instance_component(
                            &id, &#entity_const, #index_const, EXPECTED_TYPE_INDEX,
                        )?;
                    },
                    format!(
                        "Validates that the component was deployed by entity `{}` \
                         with component index `{index}` and type index `{type_index}`.",
                        self.entity_hex
                    ),
                    "InstanceMismatch or ComponentTypeMismatch",
                    "instance component (deployer + component index + type index)",
                )
            } else {
                (
                    quote! {
                        const #entity_const: [u8; 32] = [#(#entity_bytes),*];
                        const #index_const: u32 = #index;
                        ::client_sdk::validation::validate_instance(&id, &#entity_const, #index_const)?;
                    },
                    format!(
                        "Validates that the component was deployed by entity `{}` \
                         with component index `{index}`.",
                        self.entity_hex
                    ),
                    "InstanceMismatch",
                    "instance (deployer + component index)",
                )
            }
        } else {
            let (entity_const, index_const) = (
                format_ident!("EXPECTED_PUSHER"),
                format_ident!("EXPECTED_PUSH_INDEX"),
            );

            if let Some(type_index) = self.type_index {
                (
                    quote! {
                        const #entity_const: [u8; 32] = [#(#entity_bytes),*];
                        const #index_const: u32 = #index;
                        const EXPECTED_TYPE_INDEX: u32 = #type_index;
                        ::client_sdk::validation::validate_implementation_component(
                            &id, &#entity_const, #index_const, EXPECTED_TYPE_INDEX,
                        )?;
                    },
                    format!(
                        "Validates that the component was deployed from code pushed by entity `{}` \
                         with push index `{index}` and type index `{type_index}`.",
                        self.entity_hex
                    ),
                    "ImplementationMismatch or ComponentTypeMismatch",
                    "implementation component (pusher + push index + type index)",
                )
            } else {
                (
                    quote! {
                        const #entity_const: [u8; 32] = [#(#entity_bytes),*];
                        const #index_const: u32 = #index;
                        ::client_sdk::validation::validate_implementation(&id, &#entity_const, #index_const)?;
                    },
                    format!(
                        "Validates that the component was deployed from code pushed by entity `{}` \
                         with push index `{index}`.",
                        self.entity_hex
                    ),
                    "ImplementationMismatch",
                    "implementation (pusher + push index)",
                )
            }
        }
    }
}

/// Generate a single contract reference wrapper type with validation.
///
/// Uses compact addressing to parse the `contract` and `code_id` fields.
fn generate_contract_ref_wrapper(type_name: &str, def: &AbiContractRefDef) -> TokenStream2 {
    // Check for SelfRef first - this function should never be called with SelfRef variants
    if def.is_self_ref() {
        let error_msg = format!(
            "Internal error: generate_contract_ref_wrapper called with SelfRef type `{type_name}`. \
             SelfRef types should be handled by generate_self_ref_wrapper."
        );
        return quote! { compile_error!(#error_msg); };
    }

    let type_ident = format_ident!("{}", type_name.to_upper_camel_case());
    let component_code_name = def.component_code_name().as_ref();
    let contract_instance_name = def.contract_instance_name_or_default();

    // Parse the contract ref definition into common parameters
    let params = match def {
        AbiContractRefDef::Instance {
            contract,
            component_type_index,
            ..
        } => {
            let Some((entity_hex, index)) =
                contract.as_ref().and_then(|s| parse_compact_address(s))
            else {
                let error_msg = format!(
                    "Invalid contract ref `{type_name}`: missing or invalid `contract` field. \
                     Expected format: \"entity_hex::index\" (e.g., \"0x1234...::1\")"
                );
                return quote! { compile_error!(#error_msg); };
            };
            ContractRefParams::builder()
                .entity_bytes(hex_string_to_byte_array(&entity_hex))
                .index(index)
                .maybe_type_index(*component_type_index)
                .is_instance(true)
                .entity_hex(entity_hex)
                .build()
        }
        AbiContractRefDef::Implementation {
            code_id,
            component_type_index,
            ..
        } => {
            let Some((entity_hex, index)) = code_id.as_ref().and_then(|s| parse_compact_address(s))
            else {
                let error_msg = format!(
                    "Invalid contract ref `{type_name}`: missing or invalid `code_id` field. \
                     Expected format: \"entity_hex::index\" (e.g., \"0x1234...::1\")"
                );
                return quote! { compile_error!(#error_msg); };
            };
            ContractRefParams::builder()
                .entity_bytes(hex_string_to_byte_array(&entity_hex))
                .index(index)
                .maybe_type_index(*component_type_index)
                .is_instance(false)
                .entity_hex(entity_hex)
                .build()
        }
        AbiContractRefDef::SelfRef { .. } => {
            let error_msg = format!(
                "Internal error: generate_contract_ref_wrapper called with SelfRef type `{type_name}`. \
                 SelfRef types should be handled by generate_self_ref_wrapper."
            );
            return quote! { compile_error!(#error_msg); };
        }
    };

    let (validation_code, validation_doc, error_variant, ref_type_desc) =
        params.generate_validation();

    let struct_doc = format!(
        "Type-safe wrapper for a `{component_code_name}::{contract_instance_name}` contract reference.\n\n\
         This wrapper validates that the underlying `GvmComponentId` matches the expected\n\
         contract {ref_type_desc}. Validation occurs when calling `new()`, providing early error\n\
         detection before sending transactions.\n\n\
         {validation_doc}"
    );

    let new_doc = format!(
        "Creates a new `{type_name}` reference with validation.\n\n\
         # Errors\n\n\
         Returns `ContractRefError::{error_variant}` if the component ID doesn't match\n\
         the expected contract reference parameters."
    );

    let new_without_validation_doc = format!(
        "Creates a new `{type_name}` reference without validation.\n\n\
         # Safety Note\n\n\
         The caller is responsible for ensuring the component ID is valid.\n\
         If an invalid ID is passed, the contract will reject it during execution.\n\
         Use this only when you're certain the ID is correct (e.g., from a trusted source\n\
         or when performance is critical and validation was done elsewhere)."
    );

    let common_methods = generate_wrapper_common_impls(&new_without_validation_doc);
    let trait_impls = generate_wrapper_trait_impls(&type_ident);

    quote! {
        #[doc = #struct_doc]
        #[derive(Debug, Clone, Copy, PartialEq, Eq, ::borsh::BorshSerialize, ::serde::Serialize, ::serde::Deserialize)]
        pub struct #type_ident(::client_sdk::types::GvmComponentId);

        impl #type_ident {
            #[doc = #new_doc]
            pub fn new(
                id: ::client_sdk::types::GvmComponentId
            ) -> ::core::result::Result<Self, ::client_sdk::errors::ContractRefError> {
                #validation_code
                Ok(Self(id))
            }

            #common_methods
        }

        #trait_impls

        impl ::core::convert::TryFrom<::client_sdk::types::GvmComponentId> for #type_ident {
            type Error = ::client_sdk::errors::ContractRefError;

            fn try_from(
                id: ::client_sdk::types::GvmComponentId
            ) -> ::core::result::Result<Self, Self::Error> {
                Self::new(id)
            }
        }
    }
}

/// Convert a hex string to a byte array.
fn hex_string_to_byte_array(hex: &str) -> Vec<u8> {
    gen_contract_metadata::hex::parse_hex_to_bytes_32(hex).to_vec()
}

// =============================================================================
// Public API: Type Conversion
// =============================================================================

/// Converts an `AbiMethodValueType` (used in method signatures) into Rust tokens.
///
/// # Errors
/// Returns an error if an imported type is not a known system type.
pub fn value_type_to_tokens(
    ty: &AbiMethodValueType,
    span: proc_macro2::Span,
) -> Result<TokenStream2> {
    value_type_to_tokens_impl(ty, span, NamedTypeQualification::Unqualified)
}

/// Converts an `AbiMethodValueType` into Rust tokens, qualifying ABI-local named types when needed.
///
/// This is used when generating helpers *outside* the ABI client submodule (e.g. protocol-level
/// `deploy_contract` / `install_*` wrappers), where ABI-local types like `Decimals` are not in scope
/// unless referenced as `root::Decimals` (or `issuer::IssuerConfig`, etc).
///
/// # Example
///
/// If a module defines a local ABI type `Decimals`, and helpers are generated at the protocol root:
/// - Unqualified: `Decimals` (won't compile at the protocol root)
/// - Qualified: `root::Decimals` (compiles, since the type is defined in `root` submodule)
///
/// ```ignore
/// // Pseudocode inside the macro generator:
/// // - local_type_names contains "Decimals"
/// // - module_prefix is `root`
/// // - the result tokens will be `root::Decimals`
/// ```
pub fn value_type_to_tokens_with_local_prefix(
    ty: &AbiMethodValueType,
    local_type_names: &HashSet<String>,
    module_prefix: &Ident,
    span: proc_macro2::Span,
) -> Result<TokenStream2> {
    value_type_to_tokens_impl(
        ty,
        span,
        NamedTypeQualification::LocalPrefix {
            local_type_names,
            module_prefix,
        },
    )
}

// =============================================================================
// Public API: Type Definition Generation
// =============================================================================

#[derive(Clone, Copy)]
enum NamedTypeQualification<'a> {
    Unqualified,
    LocalPrefix {
        local_type_names: &'a HashSet<String>,
        module_prefix: &'a Ident,
    },
}

fn value_type_to_tokens_impl(
    ty: &AbiMethodValueType,
    span: proc_macro2::Span,
    named_qualification: NamedTypeQualification<'_>,
) -> Result<TokenStream2> {
    match ty {
        AbiMethodValueType::Primitive(p) => Ok(primitive_to_tokens(p)),
        AbiMethodValueType::Named(name) => Ok(named_to_tokens_with_qualification(
            name.as_ref(),
            named_qualification,
        )),
        AbiMethodValueType::Array { inner, length } => {
            let inner_tokens = value_type_to_tokens_impl(inner, span, named_qualification)?;
            Ok(array_tokens(inner_tokens, *length))
        }
        AbiMethodValueType::Vector(inner) => {
            let inner_tokens = value_type_to_tokens_impl(inner, span, named_qualification)?;
            Ok(vector_tokens(inner_tokens))
        }
        AbiMethodValueType::Tuple(elements) => {
            let element_tokens = elements
                .iter()
                .map(|e| value_type_to_tokens_impl(e, span, named_qualification))
                .collect::<Result<Vec<_>>>()?;
            Ok(tuple_tokens(&element_tokens))
        }
        AbiMethodValueType::Option(inner) => {
            let inner_tokens = value_type_to_tokens_impl(inner, span, named_qualification)?;
            Ok(option_tokens(inner_tokens))
        }
        AbiMethodValueType::Map { key, value } => {
            let key_tokens = value_type_to_tokens_impl(key, span, named_qualification)?;
            let value_tokens = value_type_to_tokens_impl(value, span, named_qualification)?;
            Ok(quote!(::client_sdk::types::IndexMap<#key_tokens, #value_tokens>))
        }
        AbiMethodValueType::Set(inner) => {
            let inner_tokens = value_type_to_tokens_impl(inner, span, named_qualification)?;
            Ok(quote!(::client_sdk::types::IndexSet<#inner_tokens>))
        }
        AbiMethodValueType::Imported(imported) => map_imported_path(imported, span),
        AbiMethodValueType::ContractRef(_) => {
            // ContractRef types (including SelfRef variants) are wrappers around GvmComponentId.
            // For client SDK purposes, we treat them as their underlying GvmComponentId type.
            // The client sends/receives GvmComponentId, and validation happens in the contract.
            Ok(quote! { ::client_sdk::types::GvmComponentId })
        }
    }
}

/// Generates all user-defined type definitions from an ABI.
///
/// Validates that type names are unique and valid, then generates Rust
/// struct/enum definitions for each type.
///
/// Returns a tuple of (type definitions, contract ref registry).
/// The contract ref registry should be used to generate the contract ref modules.
pub fn generate_type_definitions(
    types: &[AbiTypeDefinition],
    span: proc_macro2::Span,
) -> Result<(Vec<TokenStream2>, ContractRefRegistry)> {
    validate_unique_type_names(types, span)?;

    let mut registry = ContractRefRegistry::default();
    let definitions = types
        .iter()
        .map(|def| generate_type_definition(def, span, &mut registry))
        .collect::<Result<Vec<_>>>()?;

    Ok((definitions, registry))
}

/// Generates Rust error type definitions from ABI error definitions.
///
/// In addition to the type definition itself, each generated error type gets a
/// `TryFrom<::client_sdk::types::GvmError>` implementation so callers can use
/// `error.try_as::<GeneratedError>()` without depending on the original
/// contract crate.
pub fn generate_error_definitions(
    errors: &[AbiTypeDefinition],
    span: proc_macro2::Span,
    registry: &ContractRefRegistry,
) -> Result<Vec<TokenStream2>> {
    validate_unique_type_names(errors, span)?;

    errors
        .iter()
        .map(|def| generate_error_definition(def, span, registry))
        .collect()
}

/// Generates a storage struct for deserializing component state from storage reads.
///
/// The generated struct matches the component's storage schema and can be used
/// to deserialize the Borsh-encoded component state from storage reads.
///
/// # Arguments
///
/// * `storage` - The storage schema from the ABI
/// * `span` - Span for error reporting
///
/// # Returns
///
/// `Some(TokenStream2)` containing the storage module and struct, or `None` if
/// the storage has no fields.
pub fn generate_storage_struct(
    storage: &AbiSelfStorageSchema,
    span: proc_macro2::Span,
    registry: &ContractRefRegistry,
) -> Result<Option<TokenStream2>> {
    if storage.fields.is_empty() {
        return Ok(None);
    }

    let storage_key = &storage.key;
    let struct_name = &storage.struct_name;
    let struct_ident = format_ident!("{}", struct_name);

    let mut fields = Vec::with_capacity(storage.fields.len());
    for field in &storage.fields {
        let field_name = format_ident!("{}", field.name.as_ref());
        let field_type = field_type_to_tokens(&field.r#type, span, registry)?;
        let field_docs = generate_doc_comments(&field.docs);
        fields.push(quote! {
            #field_docs
            pub #field_name: #field_type,
        });
    }

    let storage_key_hex = storage_key_to_hex(storage_key);
    let struct_doc = format!(
        "Component storage struct `{struct_name}`.\n\n\
This struct can be used to deserialize component state from storage reads.\n\
Storage key: `{storage_key}`\n\
Storage key (hex): `{storage_key_hex}`"
    );

    let struct_doc_comments = generate_doc_comment(&struct_doc);

    Ok(Some(quote! {
        /// Storage types for deserializing component state from storage reads.
        pub mod storage {
            use super::*;

            #struct_doc_comments
            #[derive(Debug, Clone, ::borsh::BorshSerialize, ::borsh::BorshDeserialize)]
            pub struct #struct_ident {
                #(#fields)*
            }
        }
    }))
}

/// Generates a single Rust type definition from an ABI type definition.
///
/// Structs, tuple structs, and enums are supported. Imported types produce no
/// output (they're re-exported from `client_sdk::types`).
/// ContractRef types are registered in the registry for module generation.
fn generate_type_definition(
    def: &AbiTypeDefinition,
    span: proc_macro2::Span,
    registry: &mut ContractRefRegistry,
) -> Result<TokenStream2> {
    let name_str = def.name.as_ref();
    let doc_comments = generate_doc_comments(&def.docs);

    match &def.def {
        AbiValueType::Struct(struct_def) => {
            validate_type_name(name_str, span)?;
            let (module_segments, type_name) = split_type_name_path(name_str);
            let name = format_ident!("{}", type_name);
            let tokens = generate_struct(&name, &doc_comments, struct_def, span, registry)?;
            Ok(wrap_in_nested_modules(&module_segments, tokens))
        }
        AbiValueType::Enum(enum_def) => {
            validate_type_name(name_str, span)?;
            let (module_segments, type_name) = split_type_name_path(name_str);
            let name = format_ident!("{}", type_name);
            let tokens = generate_enum(&name, &doc_comments, enum_def, span, registry)?;
            Ok(wrap_in_nested_modules(&module_segments, tokens))
        }
        AbiValueType::Tuple(elements) => {
            validate_type_name(name_str, span)?;
            let (module_segments, type_name) = split_type_name_path(name_str);
            let name = format_ident!("{}", type_name);
            let tokens = generate_tuple_struct(&name, &doc_comments, elements, span, registry)?;
            Ok(wrap_in_nested_modules(&module_segments, tokens))
        }
        AbiValueType::Imported(_) => {
            if name_str.contains(CONTRACT_REF_SEPARATOR) {
                return Err(syn::Error::new(
                    span,
                    format!(
                        "Imported type `{name_str}` must be a plain system type identifier, not a path"
                    ),
                ));
            }
            if !system_types::is_system_type(name_str) {
                return Err(syn::Error::new(
                    span,
                    format!(
                        "Imported type `{name_str}` is not a known system type. \
                         Only system types re-exported from client_sdk::types can be imported."
                    ),
                ));
            }
            let name = format_ident!("{}", name_str);
            Ok(quote!(pub use ::client_sdk::types::#name;))
        }
        AbiValueType::ContractRef(ref_def) => {
            // ContractRef types are registered for protocol-level module generation.
            // The actual wrapper types will be generated at the protocol level (not inside
            // this role module). We just register them here; no code is emitted.
            // SelfRef variants are handled separately by SelfRefRegistry, so we skip them here.
            validate_type_name(name_str, span)?;
            if !ref_def.is_self_ref() {
                registry.register(name_str, ref_def);
            }

            // No output needed here - types are generated at protocol level
            // and accessed via the protocol-level module path (e.g., token_mock::Alpha or self_refs::Root)
            Ok(quote!())
        }
        _ => Err(syn::Error::new(
            span,
            format!(
                "Type definition `{name_str}` must be a struct, tuple struct, or enum. \
                 Primitives, arrays, vectors, and options cannot be named types."
            ),
        )),
    }
}

fn generate_error_definition(
    def: &AbiTypeDefinition,
    span: proc_macro2::Span,
    registry: &ContractRefRegistry,
) -> Result<TokenStream2> {
    let name_str = def.name.as_ref();
    validate_type_name(name_str, span)?;
    let (module_segments, type_name) = split_type_name_path(name_str);
    let type_ident = format_ident!("{type_name}");

    let type_tokens = match &def.def {
        AbiValueType::Struct(struct_def) => generate_struct(
            &type_ident,
            &generate_doc_comments(&def.docs),
            struct_def,
            span,
            registry,
        )?,
        AbiValueType::Enum(enum_def) => generate_enum(
            &type_ident,
            &generate_doc_comments(&def.docs),
            enum_def,
            span,
            registry,
        )?,
        AbiValueType::Tuple(elements) => generate_tuple_struct(
            &type_ident,
            &generate_doc_comments(&def.docs),
            elements,
            span,
            registry,
        )?,
        _ => {
            return Err(syn::Error::new(
                span,
                format!("Error definition `{name_str}` must be a struct, tuple struct, or enum."),
            ));
        }
    };

    let conversion_impl = quote! {
        impl ::core::convert::TryFrom<::client_sdk::types::GvmError> for #type_ident {
            type Error = &'static str;

            fn try_from(
                gvm_error: ::client_sdk::types::GvmError,
            ) -> ::core::result::Result<Self, Self::Error> {
                match gvm_error {
                    ::client_sdk::types::GvmError::ExecutionError(details) => {
                        let serialized_data =
                            details.serialized_data.ok_or("No serialized_data available")?;
                        ::borsh::from_slice(&serialized_data).map_err(|_| "Failed to deserialize")
                    }
                    _ => Err("Cannot convert non-ExecutionError GvmError to this error type"),
                }
            }
        }
    };

    Ok(wrap_in_nested_modules(
        &module_segments,
        quote! {
            #type_tokens
            #conversion_impl
        },
    ))
}

fn split_type_name_path(name: &str) -> (Vec<String>, String) {
    let mut segments: Vec<String> = name
        .split(CONTRACT_REF_SEPARATOR)
        .map(ToOwned::to_owned)
        .collect();

    let type_name = segments
        .pop()
        .expect("split_type_name_path called with non-empty type name");

    (segments, type_name)
}

fn wrap_in_nested_modules(module_segments: &[String], item_tokens: TokenStream2) -> TokenStream2 {
    module_segments
        .iter()
        .rev()
        .fold(item_tokens, |inner, segment| {
            let module_ident = format_ident!("{}", segment);
            quote! {
                pub mod #module_ident {
                    use super::*;

                    #inner
                }
            }
        })
}

// =============================================================================
// Internal: Common Token Generation Helpers
// =============================================================================

/// Convert an ABI `PrimitiveType` to its Rust token representation.
pub fn primitive_to_tokens(p: &PrimitiveType) -> TokenStream2 {
    match p {
        PrimitiveType::Bool => quote!(bool),
        PrimitiveType::String => quote!(String),
        PrimitiveType::U8 => quote!(u8),
        PrimitiveType::U16 => quote!(u16),
        PrimitiveType::U32 => quote!(u32),
        PrimitiveType::U64 => quote!(u64),
        PrimitiveType::U128 => quote!(u128),
        PrimitiveType::I8 => quote!(i8),
        PrimitiveType::I16 => quote!(i16),
        PrimitiveType::I32 => quote!(i32),
        PrimitiveType::I64 => quote!(i64),
        PrimitiveType::I128 => quote!(i128),
    }
}

fn named_to_tokens(name: &str) -> TokenStream2 {
    // Handle path-style names like "token_mock::Alpha" or "token_mock::alpha::Holder"
    if name.contains(CONTRACT_REF_SEPARATOR) {
        let parts: Vec<&str> = name.split(CONTRACT_REF_SEPARATOR).collect();
        let idents: Vec<_> = parts.iter().map(|p| format_ident!("{}", p)).collect();
        quote!(#(#idents)::*)
    } else {
        let ident = format_ident!("{}", name);
        quote!(#ident)
    }
}

fn named_to_tokens_with_qualification(
    name: &str,
    qualification: NamedTypeQualification<'_>,
) -> TokenStream2 {
    match qualification {
        NamedTypeQualification::Unqualified => named_to_tokens(name),
        NamedTypeQualification::LocalPrefix {
            local_type_names,
            module_prefix,
        } => {
            let type_tokens = named_to_tokens(name);
            if local_type_names.contains(name) {
                quote!(#module_prefix::#type_tokens)
            } else {
                type_tokens
            }
        }
    }
}

fn array_tokens(inner: TokenStream2, length: u32) -> TokenStream2 {
    let len = length as usize;
    quote!([#inner; #len])
}

fn vector_tokens(inner: TokenStream2) -> TokenStream2 {
    quote!(Vec<#inner>)
}

fn option_tokens(inner: TokenStream2) -> TokenStream2 {
    quote!(Option<#inner>)
}

/// Generates tuple tokens with correct handling of edge cases:
/// - 0 elements: `()`
/// - 1 element: `(T,)` (trailing comma required for 1-tuple)
/// - 2+ elements: `(T, U, ...)`
fn tuple_tokens(elements: &[TokenStream2]) -> TokenStream2 {
    match elements.len() {
        0 => quote!(()),
        1 => {
            let inner = &elements[0];
            quote!((#inner,))
        }
        _ => quote!((#(#elements),*)),
    }
}

/// Maps an imported type to `::client_sdk::types::TypeName` (or
/// `::client_sdk::types::TypeName<Args...>` for generic imports).
///
/// Types from the `genie` crate are mapped to `::client_sdk::types::TypeName`.
/// Generic type arguments are resolved structurally from [`AbiImportedDef::type_args`],
/// avoiding any string-based parsing of parameterized type names.
fn map_imported_path(imported: &AbiImportedDef, span: proc_macro2::Span) -> Result<TokenStream2> {
    let path = imported.path.as_ref();

    // Validate path prefix
    if !path.starts_with(IMPORTED_TYPE_PATH_PREFIX) {
        return Err(syn::Error::new(
            span,
            format!(
                "Imported type path `{path}` must start with `{IMPORTED_TYPE_PATH_PREFIX}`. \
                 Only types from the genie crate are supported.",
            ),
        ));
    }

    let type_name = path.rsplit(CONTRACT_REF_SEPARATOR).next().unwrap_or(path);

    // Validate type name is not empty
    if type_name.is_empty() {
        return Err(syn::Error::new(
            span,
            format!("Imported type path `{path}` has an empty type name."),
        ));
    }

    let type_ident = format_ident!("{}", type_name);
    if imported.type_args.is_empty() {
        Ok(quote!(::client_sdk::types::#type_ident))
    } else {
        let args = imported
            .type_args
            .iter()
            .map(|arg| value_type_to_tokens(arg, span))
            .collect::<Result<Vec<_>>>()?;
        Ok(quote!(::client_sdk::types::#type_ident<#(#args),*>))
    }
}

// =============================================================================
// Internal: Type Definition Field Conversion
// =============================================================================

/// Converts an `AbiValueType` (used in struct/enum fields) into Rust tokens.
fn field_type_to_tokens(
    ty: &AbiValueType,
    span: proc_macro2::Span,
    registry: &ContractRefRegistry,
) -> Result<TokenStream2> {
    match ty {
        AbiValueType::Primitive(p) => Ok(primitive_to_tokens(p)),
        AbiValueType::Named(name) => {
            let name_str = name.as_ref();
            if let Some(source) = registry.source_contract_for(name_str) {
                let source_snake = source.to_snake_case();
                let expected_prefix = format!("{source_snake}{CONTRACT_REF_SEPARATOR}");
                let relative_name = name_str.strip_prefix(&expected_prefix).unwrap_or(name_str);
                let qualified = format!("{source_snake}{CONTRACT_REF_SEPARATOR}{relative_name}");
                Ok(contract_ref_path_to_tokens(&qualified, false))
            } else if name_str.contains(CONTRACT_REF_SEPARATOR) {
                Ok(quote!(::client_sdk::types::GvmComponentId))
            } else {
                Ok(named_to_tokens(name_str))
            }
        }
        AbiValueType::Array { inner, length } => {
            let inner_tokens = field_type_to_tokens(inner, span, registry)?;
            Ok(array_tokens(inner_tokens, *length))
        }
        AbiValueType::Vector(inner) => {
            let inner_tokens = field_type_to_tokens(inner, span, registry)?;
            Ok(vector_tokens(inner_tokens))
        }
        AbiValueType::Tuple(elements) => {
            let element_tokens = elements
                .iter()
                .map(|e| field_type_to_tokens(e, span, registry))
                .collect::<Result<Vec<_>>>()?;
            Ok(tuple_tokens(&element_tokens))
        }
        AbiValueType::Option(inner) => {
            let inner_tokens = field_type_to_tokens(inner, span, registry)?;
            Ok(option_tokens(inner_tokens))
        }
        AbiValueType::Map { key, value } => {
            let key_tokens = field_type_to_tokens(key, span, registry)?;
            let value_tokens = field_type_to_tokens(value, span, registry)?;
            Ok(quote!(::client_sdk::types::IndexMap<#key_tokens, #value_tokens>))
        }
        AbiValueType::Set(inner) => {
            let inner_tokens = field_type_to_tokens(inner, span, registry)?;
            Ok(quote!(::client_sdk::types::IndexSet<#inner_tokens>))
        }
        AbiValueType::Imported(imported) => map_imported_path(imported, span),
        AbiValueType::ContractRef(_) => {
            // Contract ref types in struct fields use GvmComponentId.
            // The protocol-level wrapper types are at a different module level,
            // so we can't reference them with simple paths from inside role modules.
            // Contract-side validation still happens during deserialization.
            // This includes both external contract refs and SelfRef variants.
            Ok(quote!(::client_sdk::types::GvmComponentId))
        }
        AbiValueType::Struct(_) | AbiValueType::Enum(_) => Err(syn::Error::new(
            span,
            "Inline struct/enum not allowed in field types. Define the type separately and reference it by name.",
        )),
    }
}

// =============================================================================
// Internal: Struct/Enum Generation
// =============================================================================

fn generate_struct(
    name: &Ident,
    doc_comments: &TokenStream2,
    struct_def: &AbiStructDef,
    span: proc_macro2::Span,
    registry: &ContractRefRegistry,
) -> Result<TokenStream2> {
    let fields = struct_def
        .fields
        .iter()
        .map(|field| {
            let field_name = format_ident!("{}", field.name.as_ref());
            let field_type = field_type_to_tokens(&field.r#type, span, registry)?;
            let field_docs = generate_doc_comments(&field.docs);
            Ok(quote! {
                #field_docs
                pub #field_name: #field_type,
            })
        })
        .collect::<Result<Vec<_>>>()?;

    Ok(quote! {
        #doc_comments
        #[derive(Debug, Clone, PartialEq, Eq, ::borsh::BorshSerialize, ::borsh::BorshDeserialize, ::serde::Serialize, ::serde::Deserialize)]
        pub struct #name {
            #(#fields)*
        }
    })
}

fn generate_tuple_struct(
    name: &Ident,
    doc_comments: &TokenStream2,
    elements: &[AbiValueType],
    span: proc_macro2::Span,
    registry: &ContractRefRegistry,
) -> Result<TokenStream2> {
    let fields = elements
        .iter()
        .map(|ty| {
            let field_type = field_type_to_tokens(ty, span, registry)?;
            Ok(quote!(pub #field_type,))
        })
        .collect::<Result<Vec<_>>>()?;

    Ok(quote! {
        #doc_comments
        #[derive(Debug, Clone, PartialEq, Eq, ::borsh::BorshSerialize, ::borsh::BorshDeserialize, ::serde::Serialize, ::serde::Deserialize)]
        pub struct #name(#(#fields)*);
    })
}

fn generate_enum(
    name: &Ident,
    doc_comments: &TokenStream2,
    enum_def: &AbiEnumDef,
    span: proc_macro2::Span,
    registry: &ContractRefRegistry,
) -> Result<TokenStream2> {
    let variants = enum_def
        .variants
        .iter()
        .map(|variant| generate_enum_variant(variant, span, registry))
        .collect::<Result<Vec<_>>>()?;

    Ok(quote! {
        #doc_comments
        #[derive(Debug, Clone, PartialEq, Eq, ::borsh::BorshSerialize, ::borsh::BorshDeserialize, ::serde::Serialize, ::serde::Deserialize)]
        pub enum #name {
            #(#variants)*
        }
    })
}

fn generate_enum_variant(
    variant: &AbiVariant,
    span: proc_macro2::Span,
    registry: &ContractRefRegistry,
) -> Result<TokenStream2> {
    let name = format_ident!("{}", variant.name.as_ref());
    let docs = generate_doc_comments(&variant.docs);

    match &variant.fields {
        None => Ok(quote! {
            #docs
            #name,
        }),
        Some(AbiVariantFields::Tuple(types)) => {
            let field_types = types
                .iter()
                .map(|t| field_type_to_tokens(t, span, registry))
                .collect::<Result<Vec<_>>>()?;
            Ok(quote! {
                #docs
                #name(#(#field_types),*),
            })
        }
        Some(AbiVariantFields::Named(fields)) => {
            let named_fields = fields
                .iter()
                .map(|f| {
                    let field_name = format_ident!("{}", f.name.as_ref());
                    let field_type = field_type_to_tokens(&f.r#type, span, registry)?;
                    let field_docs = generate_doc_comments(&f.docs);
                    Ok(quote! {
                        #field_docs
                        #field_name: #field_type
                    })
                })
                .collect::<Result<Vec<_>>>()?;
            Ok(quote! {
                #docs
                #name { #(#named_fields),* },
            })
        }
    }
}

// =============================================================================
// Internal: Validation
// =============================================================================

fn validate_type_name(name: &str, span: proc_macro2::Span) -> Result<()> {
    if name.is_empty() {
        return Err(syn::Error::new(span, "Type name cannot be empty"));
    }

    if name.starts_with("r#") {
        return Err(syn::Error::new(
            span,
            "Type name cannot use a raw identifier (prefix `r#` is not allowed)",
        ));
    }

    // Handle path-style names like "alpha::Holder" - validate each segment
    if name.contains(CONTRACT_REF_SEPARATOR) {
        for segment in name.split(CONTRACT_REF_SEPARATOR) {
            parse_str::<Ident>(segment).map_err(|_| {
                syn::Error::new(
                    span,
                    format!(
                        "Path segment `{segment}` in type name `{name}` is not a valid Rust identifier"
                    ),
                )
            })?;
        }
    } else {
        parse_str::<Ident>(name).map_err(|_| {
            syn::Error::new(
                span,
                format!("Type name `{name}` is not a valid Rust identifier"),
            )
        })?;
    }

    if system_types::is_system_type(name) {
        return Err(syn::Error::new(
            span,
            format!(
                "Type name `{name}` conflicts with a system type. \
                 Choose a different name to avoid ambiguity."
            ),
        ));
    }

    Ok(())
}

fn validate_unique_type_names(types: &[AbiTypeDefinition], span: proc_macro2::Span) -> Result<()> {
    let mut seen = HashSet::new();
    for def in types {
        let name = def.name.as_ref();
        if !seen.insert(name) {
            return Err(syn::Error::new(
                span,
                format!("Duplicate type name `{name}` in ABI types array"),
            ));
        }
    }
    Ok(())
}

// =============================================================================
// Internal: Doc Comments
// =============================================================================

fn generate_doc_comments(docs: &[String]) -> TokenStream2 {
    if docs.is_empty() {
        return quote!();
    }
    let comments = docs.iter().map(|doc| quote!(#[doc = #doc]));
    quote!(#(#comments)*)
}

fn generate_doc_comment(doc: &str) -> TokenStream2 {
    let docs = doc
        .split('\n')
        .map(|line| {
            if line.is_empty() {
                String::new()
            } else {
                format!(" {line}")
            }
        })
        .collect::<Vec<_>>();
    generate_doc_comments(&docs)
}
