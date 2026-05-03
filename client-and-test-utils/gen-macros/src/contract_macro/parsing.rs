//! AST parsing and extraction for the contract macro.
//!
//! This module is responsible for Phase 1 of the contract macro pipeline:
//! extracting structured information from the Rust AST into our intermediate
//! representation ([`ParsedContract`], [`ComponentInfo`], [`FunctionInfo`]).
//!
//! # Parsing Pipeline
//!
//! ```text
//! #[contract]
//! pub mod my_contract {         ─┐
//!     pub mod root { ... }       │  parse_contract_module()
//!     pub mod holder { ... }     │         │
//! }                             ─┘         ▼
//!                                   ParsedContract {
//!                                     name: "my_contract",
//!                                     components: [
//!                                       ComponentInfo { name: "root", ... },
//!                                       ComponentInfo { name: "holder", ... },
//!                                     ],
//!                                   }
//! ```
//!
//! # Key Functions
//!
//! | Function                    | Purpose                                    |
//! |-----------------------------|--------------------------------------------|
//! | [`parse_contract_module`]   | Main entry point - parses entire contract  |
//! | [`is_component_module`]     | Detects if a module is a component         |
//! | [`extract_component_info`]  | Extracts all info from a component module  |
//! | [`extract_function_info`]   | Extracts function metadata                 |
//!
//! # Component Detection
//!
//! A module is considered a component if it has:
//! - Functions with `#[deploy]` or `#[install]` attributes
//!
//! Modules containing only type definitions (structs/enums) are NOT components.

use crate::attribute_names::{
    ALLOW_PUB_ON_NON_ENTRYPOINT, DEPLOY, INSTALL, INSTALLATION_REQUEST, OWNER, PRIVATE, PUBLIC,
    VIEW,
};
use crate::utils::{get_module_name, has_target_attribute, is_method_async, is_root_component};
use proc_macro2::Span;
use std::collections::HashMap;
use syn::{FnArg, Item, ItemEnum, ItemMod, ItemStruct, ItemType, ItemUse, Type, Visibility};

use super::generation::helpers::attribute_matches;
use super::types::{ComponentInfo, FunctionInfo, ParsedContract, SelfKind, StructField};
use super::validation::{
    extract_and_validate_gas_config, extract_return_value_type_from_installation_request,
    extract_role_type_from_installation_request, validate_install_deploy_return_type,
};

// =============================================================================
// Main Entry Point
// =============================================================================

/// Parses a contract module and extracts all component information.
///
/// This is the main entry point for Phase 1 (parsing) of the contract macro pipeline.
/// It transforms the raw `ItemMod` AST into a structured [`ParsedContract`] containing
/// all the information needed for validation and code generation.
///
/// # Arguments
///
/// * `module` - The contract module AST (the module annotated with `#[contract]`)
///
/// # Returns
///
/// A [`ParsedContract`] containing:
/// - Contract name
/// - All component information
/// - Error types from genie manifest
/// - Event types from genie manifest
///
/// # Errors
///
/// Returns a compile error if:
/// - Any component module fails to parse
/// - Error types manifest cannot be read
///
/// # Example
///
/// ```ignore
/// let module: ItemMod = syn::parse_quote! {
///     pub mod my_contract {
///         pub mod root { ... }
///         pub mod holder { ... }
///     }
/// };
///
/// let parsed = parse_contract_module(module)?;
/// assert_eq!(parsed.name, "my_contract");
/// assert_eq!(parsed.components.len(), 2);
/// ```
pub(crate) fn parse_contract_module(module: ItemMod) -> Result<ParsedContract, syn::Error> {
    let name = get_module_name(&module);
    let mut components = Vec::new();

    // Extract information about all component modules
    if let Some((_, items)) = &module.content {
        for item in items {
            if let Item::Mod(component_module) = item
                && is_component_module(component_module)
            {
                let component_info = extract_component_info(component_module)?;
                components.push(component_info);
            }
        }
    }

    // Read error types from genie manifest
    let error_types = read_error_types_from_manifest()?;

    // Read event types from genie manifest
    let event_types = read_event_types_from_manifest()?;

    Ok(ParsedContract {
        name,
        original_module: module,
        components,
        error_types,
        event_types,
    })
}

// =============================================================================
// Component Detection
// =============================================================================

/// Determines if a module should be treated as a component module.
///
/// A module is a component if it has methods with `#[deploy]`, `#[install]`, or
/// `#[installation_request]` attributes in an `impl` block.
///
/// Modules containing only type definitions (structs/enums) are NOT components
/// and will be passed through unchanged.
///
/// # Arguments
///
/// * `module` - The module to check
///
/// # Returns
///
/// `true` if the module is a component, `false` otherwise.
///
/// # Example
///
/// ```ignore
/// // This IS a component (has #[deploy])
/// pub mod root {
///     pub struct RootComponent;
///     impl RootComponent {
///         #[deploy]
///         pub async fn deploy() -> Result<Self> { Ok(Self) }
///     }
/// }
///
/// // This is NOT a component (only type definitions)
/// pub mod types {
///     pub struct Metadata { ... }
/// }
/// ```
pub(crate) fn is_component_module(module: &ItemMod) -> bool {
    let Some((_, items)) = &module.content else {
        return false;
    };

    for item in items {
        if let Item::Impl(impl_block) = item {
            // Check for entry point functions in impl blocks
            for impl_item in &impl_block.items {
                if let syn::ImplItem::Fn(method) = impl_item
                    && (has_target_attribute(&method.attrs, DEPLOY)
                        || has_target_attribute(&method.attrs, INSTALL)
                        || has_target_attribute(&method.attrs, INSTALLATION_REQUEST))
                {
                    return true;
                }
            }
        }
    }

    false
}

// =============================================================================
// Component Extraction
// =============================================================================

/// Extracts comprehensive information about a component from its module.
///
/// This function performs a complete analysis of a component module, extracting:
/// - Component struct identification
/// - All entry point functions (view, owner, public, private, deploy, install)
/// - Installation_request component/return types (for root components)
/// - Type definitions (structs, enums) for ABI generation
/// - Storage field information
///
/// # Arguments
///
/// * `module` - The component module to analyze
///
/// # Returns
///
/// A [`ComponentInfo`] containing all extracted metadata.
///
/// # Errors
///
/// Returns a compile error if:
/// - Multiple structs implement entry point methods
/// - Multiple structs have impl blocks (only one component struct allowed)
/// - Multiple error types are marked with `#[error_type]`
/// - Function extraction fails (e.g., invalid gas configuration)
///
/// # Component Struct Detection
///
/// The component struct is identified with this priority:
/// 1. Struct with `#[deploy]` or `#[install]` functions
/// 2. The single struct with impl blocks (if only one exists)
///
/// Note: `#[installation_request]` is only valid in the root component.
pub(crate) fn extract_component_info(module: &ItemMod) -> Result<ComponentInfo, syn::Error> {
    let name = get_module_name(module);
    let is_root = is_root_component(module);

    // Initialize collectors
    let mut entry_functions = Vec::new();
    let mut private_functions = Vec::new();
    let mut install_functions = Vec::new();
    let mut deploy_functions = Vec::new();
    let mut installation_request_function = None;
    let mut struct_name = String::new();
    let mut root_role_type = None;
    let mut root_installation_return_type = None;
    let mut error_type_enums = Vec::new();
    let mut struct_definitions = HashMap::new();
    let mut enum_definitions = HashMap::new();
    let mut type_alias_definitions = HashMap::new();
    let mut imports = Vec::new();
    let mut component_struct_fields: Vec<StructField> = Vec::new();
    let mut component_is_unit_struct = true;

    // Track structs with impl blocks
    let mut impl_struct_names: Vec<String> = Vec::new();
    let mut deploy_install_struct_name: Option<String> = None;

    let Some((_, items)) = &module.content else {
        return Ok(build_component_info(
            name,
            is_root,
            struct_name,
            entry_functions,
            private_functions,
            install_functions,
            deploy_functions,
            installation_request_function,
            root_role_type,
            root_installation_return_type,
            error_type_enums.first().cloned(),
            struct_definitions,
            enum_definitions,
            type_alias_definitions,
            imports,
            component_struct_fields,
            component_is_unit_struct,
        ));
    };

    for item in items {
        match item {
            Item::Enum(enum_item) => {
                enum_definitions.insert(enum_item.ident.to_string(), enum_item.clone());
                if has_error_type_attribute(&enum_item.attrs) {
                    error_type_enums.push(enum_item.ident.to_string());
                }
            }
            Item::Struct(item_struct) => {
                struct_definitions.insert(item_struct.ident.to_string(), item_struct.clone());
            }
            Item::Type(item_type) => {
                type_alias_definitions.insert(item_type.ident.to_string(), item_type.clone());
            }
            Item::Use(item_use) => {
                imports.push(item_use.clone());
            }
            Item::Impl(impl_block) => {
                process_impl_block(
                    impl_block,
                    &mut impl_struct_names,
                    &mut deploy_install_struct_name,
                    &mut private_functions,
                    &mut entry_functions,
                    &mut install_functions,
                    &mut deploy_functions,
                    &mut installation_request_function,
                )?;
            }
            _ => {}
        }
    }

    // Validate: exactly one component struct per module
    if impl_struct_names.len() > 1 {
        return Err(syn::Error::new(
            module.ident.span(),
            format!(
                "Component module '{name}' has {} structs with impl blocks: {}. \
                Each component module must have exactly one component struct (the struct with entry point methods). \
                Move other structs with impl blocks to separate modules.",
                impl_struct_names.len(),
                impl_struct_names.join(", ")
            ),
        ));
    }

    // Determine the component struct name (priority: deploy/install > single impl)
    if let Some(deploy_struct) = deploy_install_struct_name {
        struct_name = deploy_struct;
    } else if impl_struct_names.len() == 1 {
        struct_name = impl_struct_names.into_iter().next().unwrap_or_default();
    }

    // Validate error type count
    if error_type_enums.len() > 1 {
        return Err(syn::Error::new(
            module.ident.span(),
            format!(
                "Component '{}' has {} error types marked with #[error_type]. \
                At most one error type per component is allowed. Found: {}",
                name,
                error_type_enums.len(),
                error_type_enums.join(", ")
            ),
        ));
    }

    // Extract struct fields for storage management
    if !struct_name.is_empty()
        && let Some(main_struct) = struct_definitions.get(&struct_name)
    {
        component_struct_fields = extract_struct_fields(main_struct)?;
        component_is_unit_struct = is_unit_struct(main_struct);
    }

    // If installation_request function exists, extract types from it
    // This takes precedence over types from any other sources
    if let Some(ref installation_request_func) = installation_request_function {
        // Extract ComponentType from the function signature
        let role_type = extract_role_type_from_installation_request(
            &installation_request_func.inputs,
            &installation_request_func.name,
        )?;
        root_role_type = Some(role_type);

        // Extract ReturnValue type from the function signature
        let return_value_type =
            extract_return_value_type_from_installation_request(&installation_request_func.output)?;
        root_installation_return_type = Some(return_value_type);
    }

    Ok(build_component_info(
        name,
        is_root,
        struct_name,
        entry_functions,
        private_functions,
        install_functions,
        deploy_functions,
        installation_request_function,
        root_role_type,
        root_installation_return_type,
        error_type_enums.first().cloned(),
        struct_definitions,
        enum_definitions,
        type_alias_definitions,
        imports,
        component_struct_fields,
        component_is_unit_struct,
    ))
}

/// Helper to build ComponentInfo from extracted data.
#[expect(clippy::too_many_arguments)]
fn build_component_info(
    name: String,
    is_root: bool,
    struct_name: String,
    entry_functions: Vec<FunctionInfo>,
    private_functions: Vec<FunctionInfo>,
    install_functions: Vec<FunctionInfo>,
    deploy_functions: Vec<FunctionInfo>,
    installation_request_function: Option<FunctionInfo>,
    root_role_type: Option<String>,
    root_installation_return_type: Option<String>,
    error_type_name: Option<String>,
    struct_definitions: HashMap<String, ItemStruct>,
    enum_definitions: HashMap<String, ItemEnum>,
    type_alias_definitions: HashMap<String, ItemType>,
    imports: Vec<ItemUse>,
    struct_fields: Vec<StructField>,
    is_unit_struct: bool,
) -> ComponentInfo {
    ComponentInfo {
        name,
        is_root,
        struct_name,
        entry_functions,
        private_functions,
        install_functions,
        deploy_functions,
        installation_request_function,
        root_role_type,
        root_installation_return_type,
        error_type_name,
        struct_definitions,
        enum_definitions,
        type_alias_definitions,
        imports,
        struct_fields,
        is_unit_struct,
    }
}

// =============================================================================
// Impl Block Processing
// =============================================================================

/// Processes an impl block to extract component information.
///
/// This handles regular impl blocks, extracting functions and struct identification.
#[expect(clippy::too_many_arguments)]
fn process_impl_block(
    impl_block: &syn::ItemImpl,
    impl_struct_names: &mut Vec<String>,
    deploy_install_struct_name: &mut Option<String>,
    private_functions: &mut Vec<FunctionInfo>,
    entry_functions: &mut Vec<FunctionInfo>,
    install_functions: &mut Vec<FunctionInfo>,
    deploy_functions: &mut Vec<FunctionInfo>,
    installation_request_function: &mut Option<FunctionInfo>,
) -> Result<(), syn::Error> {
    // Extract struct name from impl block
    let current_impl_struct_name = if let Type::Path(type_path) = &*impl_block.self_ty
        && let Some(segment) = type_path.path.segments.last()
    {
        let name = segment.ident.to_string();
        if !impl_struct_names.contains(&name) {
            impl_struct_names.push(name.clone());
        }
        Some(name)
    } else {
        None
    };

    // Check for #[deploy], #[install], or #[installation_request] attributed functions
    let mut has_deploy_or_install = false;
    for impl_item in &impl_block.items {
        if let syn::ImplItem::Fn(method) = impl_item
            && (has_target_attribute(&method.attrs, DEPLOY)
                || has_target_attribute(&method.attrs, INSTALL)
                || has_target_attribute(&method.attrs, INSTALLATION_REQUEST))
        {
            has_deploy_or_install = true;
        }
    }
    if has_deploy_or_install && let Some(ref struct_name_from_impl) = current_impl_struct_name {
        *deploy_install_struct_name = Some(struct_name_from_impl.clone());
    }

    let mut accumulated_error: Option<syn::Error> = None;

    // Extract functions from impl blocks
    for impl_item in &impl_block.items {
        if let syn::ImplItem::Fn(method) = impl_item {
            if let Err(error) = validate_entrypoint_method_is_public(method) {
                if let Some(existing_error) = &mut accumulated_error {
                    existing_error.combine(error);
                } else {
                    accumulated_error = Some(error);
                }
            }

            if let Err(error) = validate_public_method_has_entrypoint_attr(method) {
                if let Some(existing_error) = &mut accumulated_error {
                    existing_error.combine(error);
                } else {
                    accumulated_error = Some(error);
                }
            }

            if let Err(error) = extract_function_info(
                method,
                private_functions,
                entry_functions,
                install_functions,
                deploy_functions,
                installation_request_function,
            ) {
                if let Some(existing_error) = &mut accumulated_error {
                    existing_error.combine(error);
                } else {
                    accumulated_error = Some(error);
                }
            }
        }
    }

    if let Some(error) = accumulated_error {
        return Err(error);
    }

    Ok(())
}

// =============================================================================
// Function Extraction
// =============================================================================

/// Trait to abstract over method-like items.
pub(crate) trait HasAttributes {
    /// Returns the attributes on this item.
    fn attrs(&self) -> &[syn::Attribute];
}

/// Trait to access the function signature.
pub(crate) trait HasSignature {
    /// Returns the function signature.
    fn signature(&self) -> &syn::Signature;
}

impl HasAttributes for syn::ImplItemFn {
    fn attrs(&self) -> &[syn::Attribute] {
        &self.attrs
    }
}

impl HasSignature for syn::ImplItemFn {
    fn signature(&self) -> &syn::Signature {
        &self.sig
    }
}

/// Extracts function information based on entry point attributes.
///
/// This function examines the attributes on a function and categorizes it into:
/// - Private functions (`#[private]`)
/// - Entry functions (`#[view]`, `#[owner]`, `#[public]`)
/// - Install functions (`#[install]`)
/// - Deploy functions (`#[deploy]`)
/// - Installation request functions (`#[installation_request]`)
///
/// Functions without these attributes are ignored.
///
/// # Arguments
///
/// * `func` - The function to analyze (implements `HasAttributes` + `HasSignature`)
/// * `private_functions` - Collector for private functions
/// * `entry_functions` - Collector for entry functions
/// * `install_functions` - Collector for install functions
/// * `deploy_functions` - Collector for deploy functions
/// * `installation_request_function` - Collector for installation request function (at most one)
///
/// # Errors
///
/// Returns a compile error if:
/// - Multiple mutually-exclusive entry-point attributes are present
/// - Gas configuration is invalid
/// - Install function has invalid first parameter
/// - Install/deploy function doesn't return `Result<Self>`
/// - Installation request function has invalid signature
pub(crate) fn extract_function_info<T>(
    func: &T,
    private_functions: &mut Vec<FunctionInfo>,
    entry_functions: &mut Vec<FunctionInfo>,
    install_functions: &mut Vec<FunctionInfo>,
    deploy_functions: &mut Vec<FunctionInfo>,
    installation_request_function: &mut Option<FunctionInfo>,
) -> Result<(), syn::Error>
where
    T: HasAttributes + HasSignature,
{
    // Validate no conflicting entry-point attributes
    validate_no_conflicting_entry_point_attrs(func.attrs(), &func.signature().ident)?;

    let inputs: Vec<FnArg> = func.signature().inputs.iter().cloned().collect();
    let self_kind = detect_self_kind(&inputs)?;

    if has_target_attribute(func.attrs(), PRIVATE) {
        let (min_gas, max_gas) = extract_and_validate_gas_config(func.attrs(), PRIVATE)?;
        private_functions.push(
            FunctionInfo::builder()
                .name(func.signature().ident.clone())
                .inputs(inputs)
                .output(func.signature().output.clone())
                .is_async(is_method_async(func.signature()))
                .attribute_kind(PRIVATE.to_string())
                .maybe_min_gas(min_gas)
                .maybe_max_gas(max_gas)
                .self_kind(self_kind)
                .build(),
        );
    } else if has_target_attribute(func.attrs(), INSTALL) {
        let (min_gas, max_gas) = extract_and_validate_gas_config(func.attrs(), INSTALL)?;

        // Note: Install first param validation is now done in validate_component_lifecycle
        // where we have access to the root component's installation_request return type
        validate_install_deploy_return_type(
            &func.signature().ident,
            &func.signature().output,
            INSTALL,
        )?;

        install_functions.push(
            FunctionInfo::builder()
                .name(func.signature().ident.clone())
                .inputs(inputs)
                .output(func.signature().output.clone())
                .is_async(is_method_async(func.signature()))
                .attribute_kind(INSTALL.to_string())
                .maybe_min_gas(min_gas)
                .maybe_max_gas(max_gas)
                .self_kind(self_kind)
                .build(),
        );
    } else if has_target_attribute(func.attrs(), INSTALLATION_REQUEST) {
        // Validate that only one installation_request function exists
        if installation_request_function.is_some() {
            return Err(syn::Error::new(
                func.signature().ident.span(),
                "Multiple functions with #[installation_request] found. \
                Only one installation_request function is allowed per component."
                    .to_string(),
            ));
        }

        let (min_gas, max_gas) =
            extract_and_validate_gas_config(func.attrs(), INSTALLATION_REQUEST)?;

        // Validate installation_request signature
        crate::contract_macro::validation::validate_installation_request_signature(
            func.signature(),
        )?;

        *installation_request_function = Some(
            FunctionInfo::builder()
                .name(func.signature().ident.clone())
                .inputs(inputs)
                .output(func.signature().output.clone())
                .is_async(is_method_async(func.signature()))
                .attribute_kind(INSTALLATION_REQUEST.to_string())
                .maybe_min_gas(min_gas)
                .maybe_max_gas(max_gas)
                .self_kind(self_kind)
                .build(),
        );
    } else if has_target_attribute(func.attrs(), DEPLOY) {
        let (min_gas, max_gas) = extract_and_validate_gas_config(func.attrs(), DEPLOY)?;

        validate_install_deploy_return_type(
            &func.signature().ident,
            &func.signature().output,
            DEPLOY,
        )?;

        deploy_functions.push(
            FunctionInfo::builder()
                .name(func.signature().ident.clone())
                .inputs(inputs)
                .output(func.signature().output.clone())
                .is_async(is_method_async(func.signature()))
                .attribute_kind(DEPLOY.to_string())
                .maybe_min_gas(min_gas)
                .maybe_max_gas(max_gas)
                .self_kind(self_kind)
                .build(),
        );
    } else if has_target_attribute(func.attrs(), VIEW)
        || has_target_attribute(func.attrs(), PUBLIC)
        || has_target_attribute(func.attrs(), OWNER)
    {
        let attribute_kind = if has_target_attribute(func.attrs(), VIEW) {
            VIEW
        } else if has_target_attribute(func.attrs(), OWNER) {
            OWNER
        } else {
            PUBLIC
        };

        let (min_gas, max_gas) = extract_and_validate_gas_config(func.attrs(), attribute_kind)?;

        entry_functions.push(
            FunctionInfo::builder()
                .name(func.signature().ident.clone())
                .inputs(inputs)
                .output(func.signature().output.clone())
                .is_async(is_method_async(func.signature()))
                .attribute_kind(attribute_kind.to_string())
                .maybe_min_gas(min_gas)
                .maybe_max_gas(max_gas)
                .self_kind(self_kind)
                .build(),
        );
    }

    Ok(())
}

// =============================================================================
// Entry-Point Attribute Validation
// =============================================================================

/// All entry-point attributes that are mutually exclusive.
const ENTRY_POINT_ATTRS: &[&str] = &[
    PRIVATE,
    INSTALL,
    INSTALLATION_REQUEST,
    DEPLOY,
    VIEW,
    PUBLIC,
    OWNER,
];

/// Validates that a function doesn't have multiple conflicting entry-point attributes.
///
/// Entry-point attributes (`#[private]`, `#[install]`, `#[installation_request]`, `#[deploy]`,
/// `#[view]`, `#[public]`, `#[owner]`) are mutually exclusive. A function can have at most one of these.
///
/// # Arguments
///
/// * `attrs` - The function's attributes
/// * `func_name` - The function identifier for error messages
///
/// # Errors
///
/// Returns a compile error if multiple entry-point attributes are found.
fn validate_no_conflicting_entry_point_attrs(
    attrs: &[syn::Attribute],
    func_name: &syn::Ident,
) -> Result<(), syn::Error> {
    let found_attrs: Vec<&str> = ENTRY_POINT_ATTRS
        .iter()
        .filter(|attr_name| has_target_attribute(attrs, attr_name))
        .copied()
        .collect();

    if found_attrs.len() > 1 {
        let attr_list = found_attrs
            .iter()
            .map(|a| format!("#[{a}]"))
            .collect::<Vec<_>>()
            .join(", ");
        return Err(syn::Error::new(
            func_name.span(),
            format!(
                "Function `{func_name}` has multiple conflicting entry-point attributes: {attr_list}. \
                A function can have at most one of: #[private], #[install], #[installation_request], #[deploy], #[view], #[public], #[owner]."
            ),
        ));
    }

    Ok(())
}

fn has_entrypoint_attr(attrs: &[syn::Attribute]) -> bool {
    ENTRY_POINT_ATTRS
        .iter()
        .any(|attr_name| has_target_attribute(attrs, attr_name))
}

fn entrypoint_attr_list() -> &'static str {
    "#[private], #[install], #[installation_request], #[deploy], #[view], #[public], #[owner]"
}

/// Validates that entrypoint methods are part of the explicit public contract surface.
///
/// If a method is tagged as an entrypoint, require `pub` so the Rust visibility matches the
/// generated ABI/client surface.
fn validate_entrypoint_method_is_public(method: &syn::ImplItemFn) -> Result<(), syn::Error> {
    if !has_entrypoint_attr(&method.attrs) || matches!(method.vis, Visibility::Public(_)) {
        return Ok(());
    }

    Err(syn::Error::new(
        method.sig.ident.span(),
        format!(
            "Entrypoint method `{}` inside a #[contract] component impl must be declared `pub`. \
             Methods tagged with {} are part of the contract-facing surface.",
            method.sig.ident,
            entrypoint_attr_list()
        ),
    ))
}

/// Validates that public methods in component impl blocks are explicitly classified.
///
/// Public methods without a Genie entrypoint attribute are easy to mistake for exported ABI
/// methods, but the contract macro would silently ignore them. Require an explicit entrypoint
/// attribute or an explicit opt-out to make intent clear.
fn validate_public_method_has_entrypoint_attr(method: &syn::ImplItemFn) -> Result<(), syn::Error> {
    if !matches!(method.vis, Visibility::Public(_)) {
        return Ok(());
    }

    if has_target_attribute(&method.attrs, ALLOW_PUB_ON_NON_ENTRYPOINT) {
        return Ok(());
    }

    if has_entrypoint_attr(&method.attrs) {
        return Ok(());
    }

    Err(syn::Error::new(
        method.sig.ident.span(),
        format!(
            "Public method `{}` inside a #[contract] component impl must declare one of \
             #[view], #[public], #[private], #[owner], #[deploy], #[install], or \
             #[installation_request]. If this is intentionally a non-entrypoint helper, mark it \
             with #[genie::allow_pub_on_non_entrypoint].",
            method.sig.ident
        ),
    ))
}

// =============================================================================
// Self Kind Detection
// =============================================================================

/// Detects how a method receives `self` from its parameters.
///
/// # Arguments
///
/// * `inputs` - The function's input parameters
///
/// # Returns
///
/// - `SelfKind::None` if no self parameter
/// - `SelfKind::Ref` for `&self`
/// - `SelfKind::RefMut` for `&mut self`
///
/// # Errors
///
/// Returns a compile error if by-value `self` is used, as this would cause
/// undefined behavior with the self-pointer pattern used for async methods.
pub(crate) fn detect_self_kind(inputs: &[FnArg]) -> Result<SelfKind, syn::Error> {
    if let Some(FnArg::Receiver(receiver)) = inputs.first() {
        if receiver.reference.is_some() {
            if receiver.mutability.is_some() {
                return Ok(SelfKind::RefMut);
            }
            return Ok(SelfKind::Ref);
        }
        return Err(syn::Error::new_spanned(
            receiver,
            "By-value `self` is not allowed for component methods. \
             Use `&self` for read-only methods or `&mut self` for methods that modify state.",
        ));
    }
    Ok(SelfKind::None)
}

// =============================================================================
// Struct Field Extraction
// =============================================================================

/// Extracts fields from a struct definition for storage management.
///
/// The macro uses whole-struct storage optimization, loading and saving
/// the entire component struct atomically. This function extracts field
/// information to determine if the struct has fields to manage.
///
/// # Arguments
///
/// * `item_struct` - The struct definition
///
/// # Returns
///
/// A vector of [`StructField`] for named structs, empty for unit structs.
///
/// # Errors
///
/// Returns a compile error if the struct is a tuple struct, which is not
/// supported as a component type.
pub(crate) fn extract_struct_fields(
    item_struct: &ItemStruct,
) -> Result<Vec<StructField>, syn::Error> {
    match &item_struct.fields {
        syn::Fields::Named(fields) => Ok(fields
            .named
            .iter()
            .filter_map(|field| {
                field.ident.as_ref().map(|name| StructField {
                    name: name.clone(),
                    ty: field.ty.clone(),
                })
            })
            .collect()),
        syn::Fields::Unnamed(_) => Err(syn::Error::new_spanned(
            item_struct,
            format!(
                "Tuple structs are not supported as component types. \
                 Use a named struct instead:\n\n\
                 Instead of: pub struct {}(...);\n\
                 Use:        pub struct {} {{ field: Type, ... }}",
                item_struct.ident, item_struct.ident
            ),
        )),
        syn::Fields::Unit => Ok(Vec::new()),
    }
}

/// Checks if a struct is a unit struct (`struct X;`).
pub(crate) fn is_unit_struct(item_struct: &ItemStruct) -> bool {
    matches!(item_struct.fields, syn::Fields::Unit)
}

// =============================================================================
// Error Type Detection
// =============================================================================

/// Checks if an attribute is the `#[error_type]` attribute.
///
/// Supports both bare `#[error_type]` and namespaced `#[genie::error_type]`.
fn has_error_type_attribute(attrs: &[syn::Attribute]) -> bool {
    attrs
        .iter()
        .any(|attr| attribute_matches(attr, "error_type"))
}

// =============================================================================
// Type Manifest Reading (shared by error_types and event_types)
// =============================================================================

/// Manifest structure for reading type names from genie generated files.
/// Supports both `error_types` and `event_types` field names via serde aliases.
#[derive(serde::Deserialize)]
struct TypeManifest {
    #[serde(alias = "error_types", alias = "event_types")]
    type_names: Vec<String>,
}

/// Reads type names from a genie manifest file.
///
/// # Arguments
///
/// * `env_var` - Environment variable containing the manifest file path
/// * `kind` - Description of the type kind for error messages (e.g., "errors", "events")
///
/// # Returns
///
/// A vector of type identifiers, or empty if no manifest exists.
///
/// # Errors
///
/// Returns a compile error if the manifest exists but cannot be read or parsed.
fn read_types_from_manifest(env_var: &str, kind: &str) -> Result<Vec<syn::Ident>, syn::Error> {
    let manifest_path = match std::env::var(env_var) {
        Ok(path) => path,
        Err(_) => return Ok(Vec::new()),
    };

    let content = match std::fs::read_to_string(&manifest_path) {
        Ok(c) => c,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => {
            return Err(syn::Error::new(
                Span::call_site(),
                format!("[gen-macros] failed to read {kind} manifest '{manifest_path}': {e}"),
            ));
        }
    };

    let manifest: TypeManifest = match serde_json::from_str(&content) {
        Ok(m) => m,
        Err(e) => {
            return Err(syn::Error::new(
                Span::call_site(),
                format!("[gen-macros] failed to parse {kind} manifest '{manifest_path}': {e}"),
            ));
        }
    };

    Ok(manifest
        .type_names
        .into_iter()
        .map(|name| syn::Ident::new(&name, Span::call_site()))
        .collect())
}

/// Reads error types from the genie manifest file.
///
/// Error types are discovered by genie during the build process and
/// written to a manifest file. This function reads that manifest to get
/// the list of error type identifiers.
///
/// # Returns
///
/// A vector of error type identifiers, or empty if no manifest exists.
///
/// # Errors
///
/// Returns a compile error if the manifest exists but cannot be read or parsed.
pub(crate) fn read_error_types_from_manifest() -> Result<Vec<syn::Ident>, syn::Error> {
    read_types_from_manifest(gen_contract_common::GENIE_ERRORS_FILE_ENV, "errors")
}

/// Reads event type names from the genie events manifest.
///
/// genie scans source files for `#[event_type]` attributes and writes
/// a manifest file with the discovered event type names. This function reads
/// that manifest and returns the event type names as identifiers.
///
/// # Returns
///
/// Returns an empty `Vec` if the manifest environment variable is not set
/// (e.g., during `cargo check` or IDE analysis) or if the manifest file doesn't exist.
///
/// # Errors
///
/// Returns a compile error if the manifest exists but cannot be read or parsed.
pub(crate) fn read_event_types_from_manifest() -> Result<Vec<syn::Ident>, syn::Error> {
    read_types_from_manifest(gen_contract_common::GENIE_EVENTS_FILE_ENV, "events")
}
