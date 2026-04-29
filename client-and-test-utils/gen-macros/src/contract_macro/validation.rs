//! Validation rules for the contract macro.
//!
//! This module is responsible for Phase 2 of the contract macro pipeline:
//! validating the parsed contract structure before code generation.
//!
//! # Validation Categories
//!
//! | Category                | Description                                           |
//! |-------------------------|-------------------------------------------------------|
//! | Contract structure      | Root component exists, component count limits         |
//! | Install parameters      | First param matches installation_request return type  |
//! | Return types            | Deploy/install return `Result<Self>`                  |
//! | Gas configuration       | No conflicts, min <= max                              |
//! | Component constraints   | Deploy for root, install for non-root                 |
//!
//! # Error Messages
//!
//! All validation errors include:
//! - Clear description of what's wrong
//! - Expected pattern/syntax
//! - What was actually found
//! - Hints for fixing the issue

use crate::abi::ast_utils::type_to_string;
use crate::attribute_names::{GAS, MAX_GAS, MIN_GAS, ROOT_MODULE_NAME};
use ecalls::types::{DEPLOY_FUNC, INSTALL_FUNC};
use proc_macro2::Span;
use syn::spanned::Spanned;
use syn::{FnArg, PatType, ReturnType, Type};

use super::generation::helpers::{attribute_matches, pascal_ident_with_suffix};
use super::types::{FunctionInfo, ParsedContract};

// =============================================================================
// Constants
// =============================================================================

/// Maximum number of non-root components allowed.
/// Limited by u8 discriminant in the Components enum.
/// Role 0 is reserved for root, leaving 1-255 for user components.
pub(crate) const MAX_NON_ROOT_COMPONENTS: usize = 255;

/// Error message for missing role assignment (internal bug).
pub(crate) const ROLE_ASSIGNMENT_MISSING_MSG: &str =
    "Role assignment missing for component - this is a bug in gen-contract-common";

/// Method names reserved for generated router builder helpers.
const RESERVED_ROUTER_BUILDER_METHOD_NAMES: &[&str] = &[
    "with_options",
    "with_delegated_access",
    "with_delegated_owner",
];

// =============================================================================
// Main Contract Validation
// =============================================================================

/// Validates the entire parsed contract structure.
///
/// This is the main entry point for Phase 2 (validation) of the contract macro pipeline.
/// It performs comprehensive validation to ensure the contract is well-formed before
/// code generation.
///
/// # Validation Rules
///
/// 1. **Root component exists**: Every contract must have a `root` module
/// 2. **Component count**: At most 255 non-root components (u8 discriminant limit)
/// 3. **Root constraints**:
///    - Must have exactly one `#[deploy]` function
///    - Cannot have `#[install]` functions
///    - Must have `#[installation_request]` function if contract has non-root components
///    - If `#[installation_request]` function exists, must have both `Role` and `Metadata` types extracted
/// 4. **Non-root constraints**:
///    - Must have exactly one `#[install]` function
///    - Cannot have `#[deploy]` functions
///    - Cannot have `#[installation_request]` functions (only root components can handle installation requests)
///
/// # Arguments
///
/// * `contract` - The parsed contract to validate
///
/// # Errors
///
/// Returns a compile error with a descriptive message if validation fails.
pub(crate) fn validate_contract(contract: &ParsedContract) -> Result<(), syn::Error> {
    // Validate root component exists
    let has_root = contract.components.iter().any(|c| c.is_root);
    if !has_root {
        return Err(syn::Error::new(
            contract.original_module.ident.span(),
            format!(
                "Contract '{}' must have at least one submodule named '{}'. \
                Every contract requires a root component to manage the contract state.",
                contract.name, ROOT_MODULE_NAME
            ),
        ));
    }

    // Validate component count
    let non_root_count = contract.components.iter().filter(|c| !c.is_root).count();
    if non_root_count > MAX_NON_ROOT_COMPONENTS {
        return Err(syn::Error::new(
            contract.original_module.ident.span(),
            format!(
                "Too many non-root components: {non_root_count}. \
                Maximum allowed is {MAX_NON_ROOT_COMPONENTS} due to u8 discriminant limitation."
            ),
        ));
    }

    // Get root component installation_request return value type for validating install functions
    let root_installation_return_type = contract
        .components
        .iter()
        .find(|c| c.is_root)
        .and_then(|root| root.root_installation_return_type.as_deref());

    // Validate each component's lifecycle methods
    let has_non_root_components = non_root_count > 0;
    for component in &contract.components {
        validate_reserved_router_method_names(component)?;
        validate_component_lifecycle(
            component,
            &contract.original_module.ident,
            root_installation_return_type,
            has_non_root_components,
        )?;
    }

    // Validate that root component has installation_request if there are non-root components
    if non_root_count > 0 {
        if let Some(root_component) = contract.components.iter().find(|c| c.is_root) {
            if root_component.installation_request_function.is_none() {
                return Err(syn::Error::new(
                    contract.original_module.ident.span(),
                    format!(
                        "Contract '{}' has {non_root_count} non-root component(s) but the root component \
                        does not define an #[installation_request] function.\n\
                        \n\
                        When a contract has non-root components, the root component must define an \
                        #[installation_request] function to handle component installation requests.\n\
                        \n\
                        Add an #[installation_request] function to the root component:\n\
                        ```rust\n\
                        #[installation_request]\n\
                        pub async fn installation_request(\n\
                            &mut self,\n\
                            _component_type: YourComponentsEnum,\n\
                        ) -> Result<T> {{\n\
                            // Handle installation logic\n\
                        }}\n\
                        ```",
                        contract.name
                    ),
                ));
            }
        } else {
            return Err(syn::Error::new(
                contract.original_module.ident.span(),
                format!(
                    "Contract '{}' has {non_root_count} non-root component(s) but no root component \
                    was found.\n\
                    \n\
                    A contract must define exactly one root component to coordinate installation.",
                    contract.name
                ),
            ));
        }
    }

    Ok(())
}

fn validate_reserved_router_method_names(
    component: &super::types::ComponentInfo,
) -> Result<(), syn::Error> {
    for func in component
        .entry_functions
        .iter()
        .chain(component.private_functions.iter())
    {
        let func_name = func.name.to_string();
        if RESERVED_ROUTER_BUILDER_METHOD_NAMES.contains(&func_name.as_str()) {
            return Err(syn::Error::new(
                func.name.span(),
                format!(
                    "Function name `{func_name}` in component `{}` is reserved by generated router builders. \
                    Generated routers already define `{}` methods automatically, so entry and private methods must use different names.",
                    component.name,
                    RESERVED_ROUTER_BUILDER_METHOD_NAMES.join("`, `")
                ),
            ));
        }
    }

    Ok(())
}

/// Validates a component's lifecycle methods (deploy/install/installation_request).
///
/// # Root Component Rules
/// - Must have exactly one `#[deploy]` function named `deploy`
/// - Cannot have any `#[install]` functions
/// - If `#[installation_request]` function exists, must have component type and return value types extracted
/// - `#[installation_request]` component_type must be:
///   - `RootComponent` when there are no non-root components
///   - `{ContractName}Components` when non-root components exist
///
/// # Non-Root Component Rules
/// - Must have exactly one `#[install]` function named `install`
/// - Cannot have any `#[deploy]` functions
/// - Cannot have `#[installation_request]` functions (only root components can handle installation requests)
/// - Install function's first parameter must match the root's `installation_request` return type:
///   - `()` when the root return type is unit
///   - `{T}` or `super::root::{T}` otherwise
fn validate_component_lifecycle(
    component: &super::types::ComponentInfo,
    contract_ident: &syn::Ident,
    root_installation_return_type: Option<&str>,
    has_non_root_components: bool,
) -> Result<(), syn::Error> {
    if component.is_root {
        // Root component validation
        if !component.install_functions.is_empty() {
            return Err(syn::Error::new(
                contract_ident.span(),
                "Root component cannot define #[install] functions; use #[deploy] on root only",
            ));
        }
        if component.deploy_functions.len() != 1 {
            return Err(syn::Error::new(
                contract_ident.span(),
                "Root component must define exactly one #[deploy] function named `deploy`",
            ));
        }
        // Verify deploy function is named "deploy"
        let deploy_func = &component.deploy_functions[0];
        if deploy_func.name != DEPLOY_FUNC {
            return Err(syn::Error::new(
                contract_ident.span(),
                format!(
                    "Root component's #[deploy] function must be named `{DEPLOY_FUNC}`, found `{}`",
                    deploy_func.name
                ),
            ));
        }

        // Validate installation_request function if it exists
        if let Some(ref installation_request_func) = component.installation_request_function {
            // Ensure ComponentType is extracted and enforced
            if component.root_role_type.is_none() {
                return Err(syn::Error::new(
                    installation_request_func.name.span(),
                    format!(
                        "Root component's #[installation_request] function '{}' must have a ComponentType. \
                        The ComponentType is extracted from the second parameter (after &mut self). \
                        Expected signature: pub async fn {}(&mut self, _component_type: YourComponentEnum, ...) -> Result<T>",
                        installation_request_func.name, installation_request_func.name
                    ),
                ));
            }

            let expected_component_type = if has_non_root_components {
                pascal_ident_with_suffix(&contract_ident.to_string(), "Components").to_string()
            } else {
                "RootComponent".to_string()
            };
            validate_installation_request_component_type(
                installation_request_func,
                &expected_component_type,
            )?;

            // Ensure return value type is extracted and enforced
            if component.root_installation_return_type.is_none() {
                return Err(syn::Error::new(
                    installation_request_func.name.span(),
                    format!(
                        "Root component's #[installation_request] function '{}' must return Result<T>. \
                    The success type `T` is extracted from the return type. \
                    Expected signature: pub async fn {}(&mut self, _component_type: YourComponentEnum, ...) -> Result<T>",
                        installation_request_func.name, installation_request_func.name
                    ),
                ));
            }
        }
    } else {
        // Non-root component validation
        if !component.deploy_functions.is_empty() {
            return Err(syn::Error::new(
                contract_ident.span(),
                format!(
                    "Non-root component '{}' cannot define #[deploy] functions; \
                    use #[install] for non-root components. \
                    Only the root component can have a #[deploy] function.",
                    component.name
                ),
            ));
        }
        if component.install_functions.len() != 1 {
            return Err(syn::Error::new(
                contract_ident.span(),
                format!(
                    "Non-root component '{}' must define exactly one #[install] function named `install`",
                    component.name
                ),
            ));
        }
        // Verify install function is named "install"
        let install_func = &component.install_functions[0];
        if install_func.name != INSTALL_FUNC {
            return Err(syn::Error::new(
                contract_ident.span(),
                format!(
                    "Non-root component '{}': #[install] function must be named `{INSTALL_FUNC}`, found `{}`",
                    component.name, install_func.name
                ),
            ));
        }

        // Validate install function's first parameter uses the installation_request return type
        if let Some(installation_return_type) = root_installation_return_type {
            // Special case: if return value type is `()`, the first param can be omitted or be `()`
            if installation_return_type == "()" {
                // For unit type, the install function can either:
                // 1. Have no parameters (omit the unit type entirely) - preferred
                // 2. Have `()` as the first parameter - backwards compatible
                if let Some(FnArg::Typed(pt)) = install_func.inputs.first() {
                    // If there's a first parameter, it must be `()`
                    let is_unit_type =
                        matches!(&*pt.ty, Type::Tuple(tuple) if tuple.elems.is_empty());
                    if !is_unit_type {
                        let ty_str =
                            type_to_string(&pt.ty).unwrap_or_else(|_| String::from("unknown"));
                        return Err(syn::Error::new_spanned(
                            &pt.ty,
                            format!(
                                "#[install] function '{}': when installation_request returns `()`, \
                                the first parameter must be omitted or be `()`. Found: {}",
                                install_func.name, ty_str
                            ),
                        ));
                    }
                }
                // If no first parameter exists, that's fine - the unit type can be omitted
            } else {
                validate_install_first_param_return_value(
                    &install_func.name,
                    &install_func.inputs,
                    installation_return_type,
                )?;
            }
        } else {
            return Err(syn::Error::new(
                contract_ident.span(),
                format!(
                    "Non-root component '{}' has #[install] function but root component does not define \
                    #[installation_request] function with a return type. The install function's first \
                    parameter must be `super::root::{{T}}` where `T` is the success type of the root's \
                    installation_request return `Result<T>`.",
                    component.name
                ),
            ));
        }

        // Non-root components cannot have installation_request functions
        if component.installation_request_function.is_some() {
            return Err(syn::Error::new(
                contract_ident.span(),
                format!(
                    "Non-root component '{}' cannot define #[installation_request] functions. \
                    Only root components can handle installation requests.",
                    component.name
                ),
            ));
        }
    }

    Ok(())
}

// =============================================================================
// Install First-Param Validation
// =============================================================================

/// Validates that the first parameter of an install function is the correct return value type.
///
/// The expected patterns are:
/// - `super::root::{T}` (fully qualified path)
/// - `{T}` (short form - the macro will auto-generate `use super::root::{T};`)
///
/// Where `{T}` is the success type of the root component's `installation_request` return `Result<T>`.
/// This can be any type (Metadata, ClobSystemConfig, BalanceManagerInstallConfig, (), etc.).
///
/// # Validation Rules
///
/// 1. The install function must have at least one parameter
/// 2. The first parameter cannot be `self`
/// 3. The type must be a path type (not a reference, tuple, etc.)
/// 4. The type must be either:
///    - `super::root::{expected_return_type}` (3 segments: super, root, type_name)
///    - `{expected_return_type}` (1 segment: just the type name)
///
/// # Arguments
///
/// * `func_name` - The function identifier for error messages
/// * `inputs` - The function's input parameters
/// * `expected_return_type` - The expected return type name (e.g., "Metadata")
///
/// # Errors
///
/// Returns a compile error if any validation rule is violated.
pub(crate) fn validate_install_first_param_return_value(
    func_name: &syn::Ident,
    inputs: &[FnArg],
    expected_return_type: &str,
) -> Result<(), syn::Error> {
    let first_param = inputs.first().ok_or_else(|| {
        syn::Error::new(
            func_name.span(),
            err_install_missing_param_return_value(func_name, expected_return_type),
        )
    })?;

    let pat_type = match first_param {
        FnArg::Typed(pt) => pt,
        FnArg::Receiver(_) => {
            return Err(syn::Error::new(
                func_name.span(),
                err_install_self_param_return_value(func_name, expected_return_type),
            ));
        }
    };

    let ty = pat_type.ty.as_ref();
    if !matches!(ty, Type::Path(_)) {
        return Err(syn::Error::new_spanned(
            ty,
            err_install_non_path_type_return_value(func_name, expected_return_type),
        ));
    }

    let type_str = type_to_string(ty).unwrap_or_else(|_| String::from("unknown type"));
    let without_generics = type_str
        .split_once('<')
        .map(|(base, _)| base)
        .unwrap_or(type_str.as_str())
        .trim();
    let base_ident = without_generics
        .rsplit("::")
        .next()
        .unwrap_or(without_generics)
        .trim();

    let normalized_expected = expected_return_type
        .split_once('<')
        .map(|(base, _)| base)
        .unwrap_or(expected_return_type)
        .rsplit("::")
        .next()
        .unwrap_or(expected_return_type)
        .trim();

    if base_ident != normalized_expected {
        let expected_path = format!("super::root::{expected_return_type}");
        return Err(syn::Error::new_spanned(
            ty,
            err_install_wrong_return_value_type(func_name, &type_str, &expected_path),
        ));
    }

    Ok(())
}

// =============================================================================
// Install/Deploy Return Type Validation
// =============================================================================

/// Validates that an install or deploy function returns `Result<Self>`.
///
/// This is required so the macro can automatically save all struct fields
/// to storage after the initialization completes.
///
/// # Arguments
///
/// * `func_name` - The function identifier for error messages
/// * `output` - The function's return type
/// * `attr_name` - Either "install" or "deploy" for error messages
///
/// # Errors
///
/// Returns a compile error if:
/// - The function has no return type
/// - The return type is not `Result<Self>` (or `Result<Self, E>`)
pub(crate) fn validate_install_deploy_return_type(
    func_name: &syn::Ident,
    output: &ReturnType,
    attr_name: &str,
) -> Result<(), syn::Error> {
    let ty = match output {
        ReturnType::Default => {
            return Err(syn::Error::new(
                func_name.span(),
                err_install_missing_return_type(func_name, attr_name),
            ));
        }
        ReturnType::Type(_, ty) => ty,
    };

    // Check if it's Result<Self> or Result<Self, E>
    if let Type::Path(type_path) = ty.as_ref()
        && let Some(segment) = type_path.path.segments.last()
        && segment.ident == "Result"
        && let syn::PathArguments::AngleBracketed(args) = &segment.arguments
        && let Some(syn::GenericArgument::Type(inner_ty)) = args.args.first()
        && let Type::Path(inner_path) = inner_ty
        && let Some(inner_seg) = inner_path.path.segments.last()
        && inner_seg.ident == "Self"
    {
        return Ok(());
    }

    let found = type_to_string(ty).unwrap_or_else(|_| "unknown type".to_string());
    Err(syn::Error::new_spanned(
        ty,
        err_install_wrong_return_type(func_name, attr_name, &found),
    ))
}

// =============================================================================
// Installation Request Validation
// =============================================================================

/// Validates installation_request function signature.
///
/// The function must:
/// - Be async
/// - Have `&mut self` as the first parameter
/// - Have `component_type: RoleType` as the second parameter
/// - Return `Result<T>`
///
/// # Arguments
///
/// * `sig` - The function signature to validate
///
/// # Errors
///
/// Returns a compile error if the signature doesn't match the required pattern.
pub(crate) fn validate_installation_request_signature(
    sig: &syn::Signature,
) -> Result<(), syn::Error> {
    use crate::utils::is_method_async;

    // Must be async
    if !is_method_async(sig) {
        return Err(syn::Error::new(
            sig.ident.span(),
            "installation_request must be async",
        ));
    }

    // Must have exactly 2 parameters: &mut self and role
    let inputs = &sig.inputs;
    if inputs.len() != 2 {
        return Err(installation_request_param_count_error(&sig.ident));
    }

    // Validate &mut self as first parameter
    if let Some(FnArg::Receiver(receiver)) = inputs.first() {
        if receiver.reference.is_none() {
            return Err(syn::Error::new(
                sig.ident.span(),
                "installation_request must have &mut self as first parameter (not by-value self)",
            ));
        }
        if receiver.mutability.is_none() {
            return Err(syn::Error::new(
                sig.ident.span(),
                "installation_request must have &mut self as first parameter (not &self)",
            ));
        }
    } else {
        return Err(syn::Error::new(
            sig.ident.span(),
            "installation_request must have &mut self as first parameter",
        ));
    }

    // Validate return type is Result<T>
    match &sig.output {
        ReturnType::Default => {
            return Err(syn::Error::new(
                sig.ident.span(),
                "installation_request must return Result<T>",
            ));
        }
        ReturnType::Type(_, ty) => {
            if let Type::Path(type_path) = ty.as_ref()
                && let Some(segment) = type_path.path.segments.last()
                && segment.ident == "Result"
            {
                // Valid Result return type
            } else {
                return Err(syn::Error::new(
                    sig.ident.span(),
                    "installation_request must return Result<T>",
                ));
            }
        }
    }

    Ok(())
}

/// Extracts the ComponentType from an installation_request function signature.
///
/// The ComponentType is the type of the second parameter (after &mut self).
///
/// # Arguments
///
/// * `inputs` - The function's input parameters
///
/// # Returns
///
/// The ComponentType as a string, or an error if not found.
pub(crate) fn extract_role_type_from_installation_request(
    inputs: &[FnArg],
    func_name: &syn::Ident,
) -> Result<String, syn::Error> {
    if inputs.len() != 2 {
        return Err(installation_request_param_count_error(func_name));
    }

    // Get the second parameter (component_type)
    if let Some(FnArg::Typed(PatType { ty, .. })) = inputs.get(1) {
        type_to_string(ty).map_err(|e| {
            syn::Error::new(
                ty.span(),
                format!("Failed to extract ComponentType from installation_request: {e}"),
            )
        })
    } else {
        Err(syn::Error::new(
            Span::call_site(),
            "installation_request second parameter must be a typed parameter (component_type)",
        ))
    }
}

fn installation_request_param_count_error(func_name: &syn::Ident) -> syn::Error {
    syn::Error::new(
        func_name.span(),
        "installation_request must have exactly two parameters: &mut self and component_type",
    )
}

/// Validates that the installation_request component_type parameter matches the components enum.
///
/// The expected patterns are:
/// - `{ContractName}Components` (direct)
/// - `super::{ContractName}Components` (from root module)
///
/// # Arguments
///
/// * `installation_request_func` - The installation_request function info
/// * `expected_type_name` - The expected components enum name (e.g., "FungibleTokenComponents")
///
/// # Errors
///
/// Returns a compile error if the parameter type does not match the expected components enum.
fn validate_installation_request_component_type(
    installation_request_func: &FunctionInfo,
    expected_type_name: &str,
) -> Result<(), syn::Error> {
    let Some(FnArg::Typed(PatType { ty, .. })) = installation_request_func.inputs.get(1) else {
        return Err(syn::Error::new(
            installation_request_func.name.span(),
            "installation_request must have a component_type parameter after &mut self",
        ));
    };

    let Type::Path(type_path) = ty.as_ref() else {
        let found = type_to_string(ty).unwrap_or_else(|_| "unknown type".to_string());
        return Err(syn::Error::new_spanned(
            ty,
            format!(
                "installation_request component_type parameter must be `{expected_type_name}`, found `{found}`"
            ),
        ));
    };

    let segments: Vec<String> = type_path
        .path
        .segments
        .iter()
        .map(|segment| segment.ident.to_string())
        .collect();

    let matches_direct = segments.len() == 1 && segments[0] == expected_type_name;
    let matches_super =
        segments.len() == 2 && segments[0] == "super" && segments[1] == expected_type_name;

    if matches_direct || matches_super {
        Ok(())
    } else {
        let found = type_to_string(ty).unwrap_or_else(|_| "unknown type".to_string());
        Err(syn::Error::new_spanned(
            ty,
            format!(
                "installation_request component_type parameter must be `{expected_type_name}`, found `{found}`"
            ),
        ))
    }
}

/// Extracts the return value type from an installation_request function signature.
///
/// This extracts the inner type of Result<T> (the return type of installation_request).
/// The return type can be any type (Metadata, ClobSystemConfig, (), etc.) - it's not limited to "Metadata".
///
/// # Arguments
///
/// * `output` - The function's return type
///
/// # Returns
///
/// The return value type as a string, or an error if not found.
pub(crate) fn extract_return_value_type_from_installation_request(
    output: &ReturnType,
) -> Result<String, syn::Error> {
    let ty = match output {
        ReturnType::Default => {
            return Err(syn::Error::new(
                Span::call_site(),
                "installation_request must have a return type",
            ));
        }
        ReturnType::Type(_, ty) => ty,
    };

    // Extract the inner type from Result<T> or Result<T, E>
    if let Type::Path(type_path) = ty.as_ref()
        && let Some(segment) = type_path.path.segments.last()
        && segment.ident == "Result"
        && let syn::PathArguments::AngleBracketed(args) = &segment.arguments
        && let Some(syn::GenericArgument::Type(inner_ty)) = args.args.first()
    {
        type_to_string(inner_ty).map_err(|e| {
            syn::Error::new(
                inner_ty.span(),
                format!(
                    "Failed to extract return value type from installation_request return type: {e}"
                ),
            )
        })
    } else {
        Err(syn::Error::new(
            ty.span(),
            "installation_request must return Result<T>",
        ))
    }
}

// =============================================================================
// Gas Configuration Validation
// =============================================================================

/// Extracts and validates gas configuration from function attributes.
///
/// Gas limits can be specified in two ways:
/// 1. Inline: `#[view(min_gas = 100, max_gas = 1000)]`
/// 2. Standalone: `#[gas(min_gas = 100, max_gas = 1000)]`
///
/// Both methods support namespaced attributes (e.g., `#[genie::view(...)]`).
///
/// # Validation Rules
///
/// - Cannot use both inline and standalone gas configuration
/// - If both min_gas and max_gas are specified, min_gas <= max_gas
///
/// # Arguments
///
/// * `attrs` - The function's attributes
/// * `entry_point_attr` - The entry point attribute name (e.g., "view", "owner")
///
/// # Returns
///
/// A tuple of (min_gas, max_gas), where each is `Option<u128>`.
///
/// # Errors
///
/// Returns a compile error if validation fails.
pub(crate) fn extract_and_validate_gas_config(
    attrs: &[syn::Attribute],
    entry_point_attr: &str,
) -> Result<(Option<u128>, Option<u128>), syn::Error> {
    let mut inline_min_gas = None;
    let mut inline_max_gas = None;
    let mut standalone_min_gas = None;
    let mut standalone_max_gas = None;

    // Collect matching entry point attributes to detect duplicates
    let inline_attrs: Vec<_> = attrs
        .iter()
        .filter(|attr| attribute_matches(attr, entry_point_attr))
        .collect();

    if inline_attrs.len() > 1 {
        return Err(syn::Error::new(
            Span::call_site(),
            format!(
                "Duplicate #[{entry_point_attr}] attribute found. Only one is allowed per function."
            ),
        ));
    }

    // Extract gas config from the entry point attribute
    if let Some(attr) = inline_attrs.first() {
        let (attr_min, attr_max) = parse_gas_config_from_meta(&attr.meta)?;
        inline_min_gas = attr_min;
        inline_max_gas = attr_max;
    }

    // Collect standalone gas attributes to detect duplicates
    let standalone_attrs: Vec<_> = attrs
        .iter()
        .filter(|attr| attribute_matches(attr, GAS))
        .collect();

    if standalone_attrs.len() > 1 {
        return Err(syn::Error::new(
            Span::call_site(),
            "Duplicate #[gas] attribute found. Only one is allowed per function.".to_string(),
        ));
    }

    // Extract gas config from standalone #[gas(...)] attribute
    if let Some(attr) = standalone_attrs.first() {
        let (attr_min, attr_max) = parse_gas_config_from_meta(&attr.meta)?;
        standalone_min_gas = attr_min;
        standalone_max_gas = attr_max;
    }

    // Check for conflicting attributes
    let has_inline = inline_min_gas.is_some() || inline_max_gas.is_some();
    let has_standalone = standalone_min_gas.is_some() || standalone_max_gas.is_some();

    if has_inline && has_standalone {
        return Err(syn::Error::new(
            Span::call_site(),
            format!(
                "Cannot use both inline gas configuration (#[{entry_point_attr}(min_gas=..., max_gas=...)]) \
                and separate #[gas(...)] attribute. Please use only one method."
            ),
        ));
    }

    // Use whichever config was provided
    let (min_gas, max_gas) = if has_inline {
        (inline_min_gas, inline_max_gas)
    } else {
        (standalone_min_gas, standalone_max_gas)
    };

    // Validate min <= max when both are present
    if let (Some(min), Some(max)) = (min_gas, max_gas)
        && min > max
    {
        return Err(syn::Error::new(
            Span::call_site(),
            format!(
                "Invalid gas configuration: min_gas ({min}) cannot be greater than max_gas ({max})"
            ),
        ));
    }

    Ok((min_gas, max_gas))
}

/// Parses gas configuration from an attribute's meta.
fn parse_gas_config_from_meta(
    meta: &syn::Meta,
) -> Result<(Option<u128>, Option<u128>), syn::Error> {
    let mut min_gas = None;
    let mut max_gas = None;

    if let syn::Meta::List(meta_list) = meta {
        meta_list.parse_nested_meta(|nested_meta| {
            if nested_meta.path.is_ident(MIN_GAS) {
                let value: syn::LitInt = nested_meta.value()?.parse()?;
                min_gas = Some(value.base10_parse::<u128>()?);
            } else if nested_meta.path.is_ident(MAX_GAS) {
                let value: syn::LitInt = nested_meta.value()?.parse()?;
                max_gas = Some(value.base10_parse::<u128>()?);
            }
            // Ignore other parameters
            Ok(())
        })?;
    }

    Ok((min_gas, max_gas))
}

// =============================================================================
// Error Message Generators
// =============================================================================

fn err_install_missing_return_type(func_name: &syn::Ident, attr_name: &str) -> String {
    format!(
        "#[{attr_name}] function '{func_name}' must return `Result<Self>`.\n\
         Expected: pub async fn {func_name}(...) -> Result<Self>\n\
         Found: no return type specified"
    )
}

fn err_install_wrong_return_type(func_name: &syn::Ident, attr_name: &str, found: &str) -> String {
    format!(
        "#[{attr_name}] function '{func_name}' must return `Result<Self>`.\n\
         Expected: pub async fn {func_name}(...) -> Result<Self>\n\
         Found: {found}\n\
         Hint: The #[{attr_name}] attribute requires returning Self so the macro can \
         automatically save all struct fields to storage after initialization."
    )
}

fn err_install_missing_param_return_value(func_name: &syn::Ident, return_type: &str) -> String {
    format!(
        "#[install] function '{func_name}' must have at least one parameter: \
         the installation request return value type.\n\
         Expected signature: pub async fn install(\n    \
            _return_value: {return_type},\n    \
             // ... additional parameters\n\
         ) -> Result<Self>\n\
        Note: You can use either `{return_type}` or `super::root::{return_type}`. \
         The macro will auto-generate the `use` statement for the short form."
    )
}

fn err_install_self_param_return_value(func_name: &syn::Ident, return_type: &str) -> String {
    format!(
        "#[install] function '{func_name}' cannot have `self` as the first parameter.\n\
         The first parameter must be the installation request return value type.\n\
        Expected: _return_value: {return_type} (or super::root::{return_type})"
    )
}

fn err_install_non_path_type_return_value(func_name: &syn::Ident, return_type: &str) -> String {
    format!(
        "#[install] function '{func_name}': first parameter must be of type \
        `{return_type}` or `super::root::{return_type}`.\n\
         Found a non-path type instead."
    )
}

fn err_install_wrong_return_value_type(
    func_name: &syn::Ident,
    found: &str,
    expected: &str,
) -> String {
    let type_name = expected.strip_prefix("super::root::").unwrap_or(expected);
    format!(
        "#[install] function '{func_name}': first parameter must be `{expected}` or `{type_name}`.\n\
         Found: {found}\n\
         The return value type is automatically detected from the root component's \
         installation_request return type. You can use either the fully qualified path \
         `{expected}` or just the type name `{type_name}`."
    )
}
