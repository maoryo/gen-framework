//! Shared type definitions for the contract macro system.
//!
//! This module contains all the core data structures used throughout the contract
//! macro pipeline: parsing, validation, and code generation phases.
//!
//! # Type Overview
//!
//! ```text
//! ┌─────────────────────────────────────────────────────────────────┐
//! │                         ParsedContract                          │
//! │  ┌─────────────────────────────────────────────────────────┐    │
//! │  │                    ComponentInfo (per module)           │    │
//! │  │  ┌────────────────┐  ┌────────────────┐                 │    │
//! │  │  │ FunctionInfo   │  │ FunctionInfo   │  ...            │    │
//! │  │  │ - name         │  │ - name         │                 │    │
//! │  │  │ - inputs       │  │ - inputs       │                 │    │
//! │  │  │ - output       │  │ - output       │                 │    │
//! │  │  │ - self_kind    │  │ - self_kind    │                 │    │
//! │  │  └────────────────┘  └────────────────┘                 │    │
//! │  │  ┌────────────────┐                                     │    │
//! │  │  │ StructField    │  (for storage management)           │    │
//! │  │  └────────────────┘                                     │    │
//! │  └─────────────────────────────────────────────────────────┘    │
//! └─────────────────────────────────────────────────────────────────┘
//! ```

use std::collections::HashMap;

use bon::Builder;
use syn::{FnArg, ItemEnum, ItemMod, ItemStruct, ItemType, ItemUse, ReturnType, Type};

// =============================================================================
// SelfKind - Method Receiver Classification
// =============================================================================

/// Represents how a method receives `self`.
///
/// This classification determines:
/// - Whether storage needs to be loaded before method execution
/// - Whether storage needs to be saved after method execution
/// - The type of method call (static vs instance)
///
/// # Variants
///
/// - `None`: Static-like method with no `self` parameter
/// - `Ref`: Immutable borrow (`&self`) - storage loaded but not saved after
/// - `RefMut`: Mutable borrow (`&mut self`) - storage loaded AND saved after
///
/// # Example
///
/// ```ignore
/// impl MyComponent {
///     fn static_method() -> Result<()> { ... }        // SelfKind::None
///     fn readonly(&self) -> Result<u64> { ... }       // SelfKind::Ref
///     fn mutating(&mut self) -> Result<()> { ... }    // SelfKind::RefMut
/// }
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SelfKind {
    /// No self parameter (static-like method).
    /// No storage loading or saving required.
    None,

    /// `&self` - immutable reference.
    /// Storage is loaded before execution but not saved after.
    Ref,

    /// `&mut self` - mutable reference.
    /// Storage is loaded before AND saved after execution.
    RefMut,
}

// =============================================================================
// StructField - Component Storage Field
// =============================================================================

/// Represents a field in the component struct for storage management.
///
/// With whole-struct storage optimization, the macro loads and saves
/// the entire component struct atomically rather than individual fields.
/// This type tracks field information for distinguishing unit structs
/// from structs with fields.
///
/// # Fields
///
/// - `name`: The field identifier (e.g., `balance`)
/// - `ty`: The field's Rust type (e.g., `u64`, `TokenStore`)
///
/// # Example
///
/// For a component struct:
/// ```ignore
/// pub struct FungibleTokenHolder {
///     token_store: TokenStore,
///     holder_metadata: HolderMetaData,
/// }
/// ```
///
/// This would produce two `StructField` entries.
#[derive(Clone, Debug)]
pub(crate) struct StructField {
    /// The field identifier.
    pub name: syn::Ident,

    /// The field's Rust type.
    pub ty: Type,
}

// =============================================================================
// FunctionInfo - Method Metadata
// =============================================================================

/// Information about a function extracted for code generation.
///
/// This struct captures all metadata needed to generate entry point wrappers,
/// router methods, and ABI entries for a single function.
///
/// # Fields
///
/// - `name`: Function identifier
/// - `inputs`: All function parameters including `self`
/// - `output`: Return type (usually `Result<T>`)
/// - `is_async`: Whether the function is `async`
/// - `attribute_kind`: The entry point attribute (`view`, `owner`, `public`, `private`, `deploy`, `install`)
/// - `min_gas`/`max_gas`: Optional gas limits
/// - `self_kind`: How the method receives `self`
///
/// # Attribute Kinds
///
/// | Attribute   | Description                                    |
/// |-------------|------------------------------------------------|
/// | `view`      | Read-only, public access                       |
/// | `owner`     | Restricted to component owner                  |
/// | `public`    | Public access, may mutate state                |
/// | `private`   | Internal contract calls only                   |
/// | `deploy`    | Root component deployment (root only)          |
/// | `install`   | Non-root component installation                |
#[derive(Clone, Debug, Builder)]
pub(crate) struct FunctionInfo {
    /// The function identifier (e.g., `transfer`, `get_balance`).
    pub name: syn::Ident,

    /// All function parameters including `self` (if present).
    pub inputs: Vec<FnArg>,

    /// The function's return type (typically `Result<T>`).
    pub output: ReturnType,

    /// Whether this function is async.
    pub is_async: bool,

    /// The specific attribute kind (`view`, `owner`, `public`, `private`, `deploy`, `install`).
    pub attribute_kind: Option<String>,

    /// Minimum gas limit (optional, from `#[gas(min_gas = N)]`).
    pub min_gas: Option<u128>,

    /// Maximum gas limit (optional, from `#[gas(max_gas = N)]`).
    pub max_gas: Option<u128>,

    /// How the method receives self (`None`, `&self`, or `&mut self`).
    pub self_kind: SelfKind,
}

// =============================================================================
// ComponentInfo - Per-Module Metadata
// =============================================================================

/// Complete information about a component extracted from a module.
///
/// This is the primary data structure produced by the parsing phase.
/// It contains everything needed to generate:
/// - Entry point wrappers
/// - Router structures
/// - Installers
/// - ABI metadata
///
/// # Component Types
///
/// | Type     | Module Name | Entry points                               |
/// |----------|-------------|--------------------------------------------|
/// | Root     | `root`      | `#[deploy]`, optional `#[installation_request]` |
/// | Non-root | Any other   | `#[install]`                               |
///
/// # Fields Overview
///
/// | Category           | Fields                                            |
/// |--------------------|---------------------------------------------------|
/// | Identity           | `name`, `is_root`, `struct_name`                  |
/// | Functions          | `entry_functions`, `private_functions`, etc.      |
/// | Root return type   | `root_role_type`, `root_installation_return_type` |
/// | Type definitions   | `struct_definitions`, `enum_definitions`, `type_alias_definitions` |
/// | Storage            | `struct_fields`, `is_unit_struct`                 |
#[derive(Clone, Debug)]
pub(crate) struct ComponentInfo {
    /// Module name (e.g., `"root"`, `"holder"`, `"issuer"`).
    pub name: String,

    /// Whether this is the root component (module name is `"root"`).
    pub is_root: bool,

    /// Name of the main component struct (e.g., `"FungibleTokenRoot"`).
    pub struct_name: String,

    /// Public entry point functions (`#[view]`, `#[owner]`, `#[public]`).
    pub entry_functions: Vec<FunctionInfo>,

    /// Private functions (`#[private]`) for internal contract calls.
    pub private_functions: Vec<FunctionInfo>,

    /// Installation functions (`#[install]`) - exactly one for non-root.
    pub install_functions: Vec<FunctionInfo>,

    /// Deployment functions (`#[deploy]`) - exactly one for root.
    pub deploy_functions: Vec<FunctionInfo>,

    /// Installation request function (`#[installation_request]`) - at most one for root.
    pub installation_request_function: Option<FunctionInfo>,

    /// Component type extracted from `#[installation_request]` (root components only).
    /// Example: `"FungibleTokenComponents"`
    pub root_role_type: Option<String>,

    /// Return type extracted from `#[installation_request]` (root only).
    /// Example: `"Metadata"`
    pub root_installation_return_type: Option<String>,

    /// Error type enum marked with `#[error_type]` (at most one per component).
    #[expect(dead_code)]
    pub error_type_name: Option<String>,

    /// Local struct definitions declared within the module.
    /// Used for ABI type resolution.
    pub struct_definitions: HashMap<String, ItemStruct>,

    /// Local enum definitions declared within the module.
    /// Used for ABI type resolution.
    pub enum_definitions: HashMap<String, ItemEnum>,

    /// Local type alias definitions declared within the module.
    /// Used for ABI type resolution.
    pub type_alias_definitions: HashMap<String, ItemType>,

    /// Use statements declared directly in the module.
    /// Used for ABI type resolution.
    pub imports: Vec<ItemUse>,

    /// Fields of the main component struct (for storage loading/saving).
    pub struct_fields: Vec<StructField>,

    /// Whether the component struct is a unit struct (`struct X;`).
    pub is_unit_struct: bool,
}

// =============================================================================
// ParsedContract - Top-Level Container
// =============================================================================

/// Complete parsed representation of a contract module.
///
/// This struct contains all information extracted from a `#[contract]` module,
/// ready for validation and code generation phases.
///
/// # Structure
///
/// ```text
/// #[contract]
/// pub mod my_contract {        <- ParsedContract
///     pub mod root { ... }     <- ComponentInfo (is_root = true)
///     pub mod holder { ... }   <- ComponentInfo (is_root = false)
///     pub mod issuer { ... }   <- ComponentInfo (is_root = false)
/// }
/// ```
///
/// # Fields
///
/// - `name`: Contract name derived from module identifier
/// - `original_module`: The original `ItemMod` for preserving attributes
/// - `components`: All extracted component information
/// - `error_types`: Error type identifiers from genie manifest
/// - `event_types`: Event type identifiers from genie manifest
#[derive(Clone)]
pub(crate) struct ParsedContract {
    /// Contract name (from module identifier, e.g., `"fungible_token"`).
    pub name: String,

    /// The original module AST (for preserving attributes and structure).
    pub original_module: ItemMod,

    /// All component information extracted from submodules.
    pub components: Vec<ComponentInfo>,

    /// Error type identifiers discovered by genie.
    pub error_types: Vec<syn::Ident>,

    /// Event type identifiers discovered by genie.
    pub event_types: Vec<syn::Ident>,
}
