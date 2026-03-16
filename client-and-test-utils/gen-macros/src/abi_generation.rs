//! ABI generation for smart contract entry points
//!
//! # Overview
//!
//! This module generates JSON ABI (Application Binary Interface) files that capture all entry points
//! in a contract module. The ABI serves as a machine-readable contract specification that describes
//! how to interact with smart contracts, including their methods, parameters, return types, and
//! access restrictions.
//!
//! # What is Generated
//!
//! For each contract module (identified by contract name and module name), the generator produces
//! a JSON file containing:
//!
//! - **Contract metadata**: Contract name, module name, role index, and contract version
//! - **Method signatures**: Complete function signatures for all entry points
//! - **Parameter types**: Names and types of all function parameters
//! - **Return types**: Return value types (unwrapped from Result<T>)
//! - **Method kinds**: Access control classifications (view, owner, public, private, deploy, install, installation_request)
//! - **Async indicators**: Whether each method is async
//!
//! # Entry Point Categories
//!
//! The ABI generator processes several categories of functions:
//!
//! 1. **Entry functions** (`#[view]`, `#[owner]`, `#[public]`): User-callable methods
//! 2. **Private functions** (`#[private]`): Methods restricted to root component
//! 3. **Install functions** (`#[install]`): Module installation handlers
//! 4. **Deploy functions** (`#[deploy]`): Contract deployment handlers
//! 5. **Installation request** (auto-generated): For system components managing other roles
//!
//! # Type Processing
//!
//! The generator extracts type information from Rust function signatures with these rules:
//!
//! - **Result unwrapping**: All contract methods must return `Result<T>`. The ABI captures only
//!   the success type `T`, not the error type.
//! - **Tuple handling**: Return tuples `(A, B, C)` are represented as `vec![AbiParam::new("return_0", A), AbiParam::new("return_1", B), AbiParam::new("return_2", C)]`.
//! - **Unit type**: `()` is represented as an empty vector `vec![]`.
//! - **Single returns**: Non-tuple returns like `Result<String>` store the concrete value type directly `vec![AbiParam::new("return", String)]`.
//! - **Reference stripping**: References (`&T`, `&mut T`) are stripped to their base type `T`
//! - **Generic types**: Fully supported (e.g., `Option<T>`, `Vec<String>`, `Result<Option<u64>>`)
//! - **Self parameters**: Skipped in parameter lists
//!
//! # Type Restrictions
//!
//! To ensure ABI portability across language boundaries, certain Rust type features are disallowed:
//!
//! - **Lifetimes**: Types like `Foo<'a>` or `Bar<'a, String>` are rejected
//! - **Const generics**: Types like `[u8; N]` with const parameters are rejected
//! - **Implicit returns**: Methods must have explicit `-> Result<T>` return type
//!
//! # Import Resolution
//!
//! User-defined structs referenced in entry points must be imported with `use crate::...`
//! paths. Cross-crate imports are not yet supported; referencing a type from another workspace
//! crate will emit a compile-time error explaining the limitation.
//!
//! # File Output
//!
//! ABI files are written to the directory specified by the `GENIE_ABI_DIR` environment variable,
//! which is set by `genie` during contract builds. The files use the naming convention:
//! `{contract_name}_{module_name}.abi.json`
//!
//! If `GENIE_ABI_DIR` is not set (e.g., during `cargo check` or `cargo clippy`), ABI generation
//! is silently skipped, allowing these tools to work without requiring a full contract build.
//!
//! # Binary Embedding
//!
//! When the ABI JSON is embedded into contract object files, it includes a 24-byte header for
//! version management and validation:
//!
//! - **ABI_MAGIC** (8 bytes): Magic number `0x4745_4E41_4249_3031` ("GenAbi01")
//! - **ABI_VERSION** (8 bytes): Version identifier (currently 1)
//! - **JSON_LENGTH** (8 bytes): Length of the JSON payload in bytes
//! - **JSON data**: The actual ABI JSON content
//!
//! This header format enables:
//! - Fast validation without parsing JSON
//! - Version detection for backward compatibility
//! - Easy evolution of the ABI format in future versions
//!
//! The constants for the header are defined in `gen-permissions::json_embedding::abi::v1`.
//!
//! # Example ABI Output
//!
//! ```json
//! {
//!   "contract_name": "fungible_token",
//!   "module_name": "holder",
//!   "component_type_index": 2,
//!   "contract_version": "1.0.0",
//!   "methods": [
//!     {
//!       "name": "transfer",
//!       "access_modifier": "owner",
//!       "params": [
//!         {"name": "to", "type": { "named": "GenObjectId" }},
//!         {"name": "amount", "type": { "primitive": "u64" }}
//!       ],
//!       "returns": [],
//!       "is_async": true
//!     }
//!   ]
//! }
//! ```
//!
//! # Integration
//!
//! ABI generation is automatically invoked by the `#[contract]` macro during compilation.
//! The macro extracts all necessary metadata from the annotated module and calls
//! `generate_module_abi()` and `write_abi_to_target()` to produce the ABI file.

use crate::abi::ast_utils::{
    extract_array_length, extract_doc_lines, type_error, type_to_string, unwrap_result_type,
};
use crate::attribute_names::{
    DEFAULT_ROLE_ABI_TYPE, DEPLOY, INSTALL, INSTALLATION_REQUEST, PRIVATE, SELF_REFS_MODULE_NAME,
};
use crate::contract_macro::types::{FunctionInfo, StructField};
use gen_contract_common::LOCAL_PATH_KEYWORDS;
pub(crate) use gen_contract_common::UnresolvedAbiType;
use gen_contract_metadata::abi::GENIE_SELF_STORAGE_KEY;
use gen_contract_metadata::abi::abi_v1::{
    AbiEnumDef, AbiImportedDef, AbiMethodValueType, AbiSelfStorageSchema, AbiStructDef,
    AbiStructField, AbiTypeDefinition, AbiValueType, AbiVariant, AbiVariantFields,
    CONTRACT_REF_SEPARATOR, PrimitiveType, SystemPath, VariantName,
};
use gen_contract_metadata::access_modifiers::AccessModifier;
use gen_system_types::SystemType;
use indexmap::IndexMap;
use proc_macro2::Span;
use std::collections::{HashMap, HashSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use syn::{
    Error, FnArg, GenericArgument, Item, ItemEnum, ItemStruct, ItemType, ItemUse, PatType,
    PathArguments, PathSegment, ReturnType, Type, TypeArray, TypePath, UseTree, spanned::Spanned,
};

// Re-export ABI types from gen-permissions for use within this crate
pub(crate) use gen_contract_metadata::abi::abi_v1::{
    AbiContract, AbiContractRefDef, AbiMethod, AbiParam,
};

pub(crate) use crate::abi::abi_writer::write_abi_to_target;

/// Distinguishes between error types (enums) and event types (structs) for ABI resolution.
#[derive(Clone, Copy)]
enum AbiTypeKind {
    /// Error types are enums marked with `#[error_type]`
    Error,
    /// Event types are structs marked with `#[event_type]`
    Event,
}

/// Map attribute kind to AccessModifier enum
/// Method names (deploy, install, installation_request) are converted to RuntimeOnly
fn attribute_kind_to_access_modifier(kind: &str, span: Span) -> Result<AccessModifier, Error> {
    // Method names that should map to RuntimeOnly
    match kind {
        DEPLOY | INSTALL | INSTALLATION_REQUEST => Ok(AccessModifier::RuntimeOnly),
        _ => kind
            .try_into()
            .map_err(|_| Error::new(span, format!("Unsupported attribute kind: {kind}"))),
    }
}

#[derive(Debug, Clone)]
struct ImportEntry {
    segments: Vec<String>,
    source_ident: String,
}

/// Result of resolving a crate-local import to its source file and identifier.
///
/// Contains the parsed source file, the original identifier name in that file,
/// and the resolved file path for error reporting.
struct ResolvedCrateImport {
    /// Parsed AST of the resolved source file
    parsed_file: syn::File,
    /// Original identifier in the source file (may differ from alias used in import)
    source_ident: String,
    /// Resolved file path of the module containing the definition
    module_file: PathBuf,
    /// Remaining nested inline module path inside `module_file` to reach the type scope.
    module_scope_segments: Vec<String>,
}

impl ResolvedCrateImport {
    fn scoped_items(&self, span: Span) -> Result<&[Item], Error> {
        find_module_scope_items(&self.parsed_file.items, &self.module_scope_segments).ok_or_else(
            || {
                Error::new(
                    span,
                    format!(
                        "Unable to locate nested module '{}' in {}",
                        self.module_scope_segments.join(CONTRACT_REF_SEPARATOR),
                        self.module_file.display()
                    ),
                )
            },
        )
    }
}

/// Variant definition for the contract components enum metadata
#[derive(Clone, Debug)]
pub(crate) struct ComponentsEnumVariant {
    pub name: String,
}

/// Metadata describing the contract-level components enum
#[derive(Clone, Debug)]
pub(crate) struct ComponentsEnumMetadata {
    pub name: String,
    pub variants: Vec<ComponentsEnumVariant>,
}

/// Collects user-defined, imported, and collection wrapper types referenced by ABI method signatures.
pub(crate) struct TypeCollector<'a> {
    struct_map: &'a HashMap<String, ItemStruct>,
    enum_map: &'a HashMap<String, ItemEnum>,
    definitions: IndexMap<String, AbiTypeDefinition>,
    import_map: HashMap<String, ImportEntry>,
    discovered_structs: HashMap<String, ItemStruct>,
    discovered_enums: HashMap<String, ItemEnum>,
    discovered_type_aliases: HashMap<String, ItemType>,
    local_type_aliases: HashMap<String, ItemType>,
    resolving_type_aliases: HashSet<String>,
    component_type_names: &'a HashSet<String>,
    contract_components_enum: Option<ComponentsEnumMetadata>,
    system_installation_return_type: Option<String>,
    /// Self-reference types for components within this contract, keyed by PascalCase type name.
    /// Maps type name (e.g., "Holder") to component type index.
    self_ref_types: HashMap<String, u32>,
    /// External types that could not be resolved at macro expansion time.
    /// Populated by `handle_named_type` when a type falls through all local resolution paths.
    unresolved_types: Vec<UnresolvedAbiType>,
}

impl<'a> TypeCollector<'a> {
    fn is_local_module_path(segments: &[String]) -> bool {
        segments
            .first()
            .is_some_and(|s| LOCAL_PATH_KEYWORDS.contains(&s.as_str()))
    }

    /// Returns true when `segments[..=self_refs_pos]` denotes this contract's own self_refs module.
    ///
    /// Local self-ref paths are one of:
    /// - `self_refs::Type`
    /// - `super::self_refs::Type`
    /// - `self::self_refs::Type`
    /// - `crate::...::self_refs::Type`
    ///
    /// External paths such as `fungible_token::self_refs::Holder` are NOT local.
    fn is_local_self_ref_scope(segments: &[String], self_refs_pos: usize) -> bool {
        if self_refs_pos == 0 {
            return true;
        }

        Self::is_local_module_path(segments)
    }

    pub(crate) fn new(
        struct_map: &'a HashMap<String, ItemStruct>,
        enum_map: &'a HashMap<String, ItemEnum>,
        imports: &'a [ItemUse],
        component_type_names: &'a HashSet<String>,
        contract_components_enum: Option<ComponentsEnumMetadata>,
    ) -> Result<Self, Error> {
        Ok(Self {
            struct_map,
            enum_map,
            definitions: IndexMap::new(),
            import_map: build_import_map(imports)?,
            discovered_structs: HashMap::new(),
            discovered_enums: HashMap::new(),
            discovered_type_aliases: HashMap::new(),
            local_type_aliases: HashMap::new(),
            resolving_type_aliases: HashSet::new(),
            component_type_names,
            contract_components_enum,
            system_installation_return_type: None,
            self_ref_types: HashMap::new(),
            unresolved_types: Vec::new(),
        })
    }

    /// Set the self-reference types for components within this contract.
    ///
    /// Maps PascalCase type names (e.g., "Root", "Holder") to their component type indices.
    pub(crate) fn set_self_ref_types(&mut self, self_refs: HashMap<String, u32>) {
        self.self_ref_types = self_refs;
    }

    pub(crate) fn set_local_type_alias_definitions(
        &mut self,
        type_aliases: &HashMap<String, ItemType>,
    ) {
        self.local_type_aliases = type_aliases.clone();
    }

    pub(crate) fn set_system_installation_return_type(&mut self, return_type: Option<String>) {
        self.system_installation_return_type = return_type;
    }

    pub(crate) fn resolve_value_type(&mut self, ty: &Type) -> Result<AbiValueType, Error> {
        match ty {
            Type::Path(type_path) => self.resolve_path_type(type_path),
            Type::Reference(type_ref) => self.resolve_value_type(&type_ref.elem),
            Type::Tuple(tuple) => {
                let mut elements = Vec::with_capacity(tuple.elems.len());
                for elem in &tuple.elems {
                    elements.push(self.resolve_value_type(elem)?);
                }
                Ok(AbiValueType::tuple(elements))
            }
            Type::Array(array) => self.register_array_type(array),
            Type::Slice(slice) => {
                let inner = self.resolve_value_type(&slice.elem)?;
                Ok(AbiValueType::vector(inner))
            }
            Type::Group(group) => self.resolve_value_type(&group.elem),
            Type::Paren(paren) => self.resolve_value_type(&paren.elem),
            unsupported => Err(Error::new(
                unsupported.span(),
                format!("Unsupported ABI type: {unsupported:?}"),
            )),
        }
    }

    /// Returns true if `segments` points to a foreign `self_refs::Type` path.
    ///
    /// Example: `fungible_token::self_refs::Holder` or aliased
    /// `ft_self_refs::Holder` after import expansion.
    fn is_foreign_self_ref_segments(segments: &[String]) -> bool {
        let Some(self_refs_pos) = segments.iter().position(|s| s == SELF_REFS_MODULE_NAME) else {
            return false;
        };

        // Must end at `...::self_refs::Type`.
        let Some(type_name_pos) = self_refs_pos.checked_add(1) else {
            return false;
        };
        let Some(last_index) = segments.len().checked_sub(1) else {
            return false;
        };
        if type_name_pos != last_index {
            return false;
        }

        !Self::is_local_self_ref_scope(segments, self_refs_pos)
    }

    pub(crate) fn resolve_method_value_type(
        &mut self,
        ty: &Type,
    ) -> Result<AbiMethodValueType, Error> {
        if Self::is_result_type(ty) {
            // Result<T, E> / CallbackResult<T> are allowed as method parameters
            // (e.g. callback parameters). We resolve inner type args structurally
            // and emit an Imported type with type_args, avoiding string-based parsing.
            return self.resolve_result_type_as_imported(ty);
        }

        let value_type = self.resolve_value_type(ty)?;
        Self::convert_method_value_type(value_type, ty.span())
    }

    /// Resolve a `Result<T, E>` or `CallbackResult<T>` type into an `Imported`
    /// ABI type with structured type arguments.
    ///
    /// Inner types are resolved and registered in the type collector. Nested
    /// Result types are rejected. The outer type name is mapped to the
    /// corresponding system type path (`genie::CallbackResult` or
    /// `genie::GenieResult`).
    fn resolve_result_type_as_imported(&mut self, ty: &Type) -> Result<AbiMethodValueType, Error> {
        let Type::Path(type_path) = ty else {
            return Err(Error::new(ty.span(), "Expected Result to be a type path"));
        };

        let Some(segment) = type_path.path.segments.last() else {
            return Err(Error::new(
                ty.span(),
                "Result type path must contain segments",
            ));
        };

        let PathArguments::AngleBracketed(args) = &segment.arguments else {
            return Err(Error::new(
                ty.span(),
                "Result<T, E> must have type arguments",
            ));
        };

        // Resolve inner type args structurally as AbiMethodValueType
        let mut type_args = Vec::new();
        for arg in &args.args {
            if let GenericArgument::Type(inner_ty) = arg {
                if Self::is_result_type(inner_ty) {
                    return Err(Error::new(
                        inner_ty.span(),
                        "Nested Result<> types are not supported",
                    ));
                }
                let resolved = self.resolve_value_type(inner_ty)?;
                let method_type = Self::convert_method_value_type(resolved, inner_ty.span())?;
                type_args.push(method_type);
            }
        }

        // Map outer ident to system type path
        let outer_ident = &segment.ident;
        let system_type = if outer_ident == "CallbackResult" {
            SystemType::CallbackResult
        } else {
            SystemType::GenieResult
        };

        let imported = AbiImportedDef::builder()
            .path(SystemPath::from(system_type.path()))
            .layout(Box::new(AbiValueType::tuple(Vec::new())))
            .type_args(type_args)
            .build();

        Ok(AbiMethodValueType::Imported(imported))
    }

    fn convert_method_value_type(
        value_type: AbiValueType,
        span: Span,
    ) -> Result<AbiMethodValueType, Error> {
        AbiMethodValueType::try_from(value_type).map_err(|err| Error::new(span, err.to_string()))
    }

    fn is_result_type(ty: &Type) -> bool {
        match ty {
            Type::Path(type_path) => {
                if type_path.path.segments.is_empty() {
                    return false;
                }
                type_path.path.segments.last().is_some_and(|segment| {
                    segment.ident == "Result" || segment.ident == "CallbackResult"
                })
            }
            _ => false,
        }
    }

    pub(crate) fn into_definitions_and_unresolved(
        self,
    ) -> (Vec<AbiTypeDefinition>, Vec<UnresolvedAbiType>) {
        let mut defs: Vec<_> = self.definitions.into_iter().map(|(_, def)| def).collect();
        defs.sort_by(|a, b| a.name.as_ref().cmp(b.name.as_ref()));
        let mut unresolved = self.unresolved_types;
        unresolved.sort_by(|a, b| a.abi_name().cmp(b.abi_name()));
        (defs, unresolved)
    }

    /// Resolve the provided `TypePath` by unwrapping collection wrappers, recording local struct
    /// definitions, and mapping system imports to their `SystemPath` + layout pairs.
    ///
    /// Examples:
    /// - `Vec<Player>` registers a `collection` definition and recurses into `Player`.
    /// - `Player` looks up the struct definition from the component module and records its fields.
    /// - `Amount` is mapped to the system allow list and recorded as an imported type.
    fn resolve_path_type(&mut self, type_path: &TypePath) -> Result<AbiValueType, Error> {
        // Qualified paths are not supported in ABI types.
        if type_path.qself.is_some() {
            return Err(Error::new(
                type_path.span(),
                "Qualified type paths are not supported in ABI functions",
            ));
        }

        if type_path.path.segments.is_empty() {
            return Err(Error::new(
                type_path.span(),
                "Type path without segments cannot be resolved",
            ));
        }

        let segment = type_path.path.segments.last().ok_or_else(|| {
            Error::new(
                type_path.span(),
                "Type path without segments cannot be resolved",
            )
        })?;
        let ident = segment.ident.to_string();

        if let PathArguments::AngleBracketed(args) = &segment.arguments {
            let has_non_type_args = args
                .args
                .iter()
                .any(|arg| !matches!(arg, GenericArgument::Type(_)));
            if has_non_type_args {
                return Err(Error::new(
                    segment.ident.span(),
                    format!(
                        "Lifetimes and const generics are not supported in ABI types: {ident}<...>"
                    ),
                ));
            }
        }

        if ident == "Result" {
            return Err(Error::new(
                segment.ident.span(),
                "Result<T, E> is not supported inside ABI type definitions. Encode the success/error semantics using structs or enums instead.",
            ));
        }

        let resolved_path = self.resolve_type_path(type_path);
        if resolved_path.as_deref() == Some("bytes::Bytes") {
            return Ok(AbiValueType::vector(AbiValueType::primitive(
                PrimitiveType::U8,
            )));
        }

        match ident.as_str() {
            "Box" => self.handle_box(segment),
            "Vec" | "VecDeque" => self.handle_vec(segment),
            "Bytes" => Ok(AbiValueType::vector(AbiValueType::primitive(
                PrimitiveType::U8,
            ))),
            "Option" => self.handle_option(type_path),
            "IndexMap" | "HashMap" | "BTreeMap" => self.handle_map(segment),
            "IndexSet" | "HashSet" | "BTreeSet" => self.handle_set(segment),
            _ => self.handle_named_type(&ident, segment.ident.span(), type_path),
        }
    }

    // Box<T> is transparent and emits the inner type directly
    fn handle_box(&mut self, segment: &PathSegment) -> Result<AbiValueType, Error> {
        let inner_ty = get_single_type_arg(segment)?;
        self.resolve_value_type(inner_ty)
    }

    // Vec<T> is transparent and emits the inner type as a vector directly
    fn handle_vec(&mut self, segment: &PathSegment) -> Result<AbiValueType, Error> {
        let inner_ty = get_single_type_arg(segment)?;
        let inner_value = self.resolve_value_type(inner_ty)?;
        Ok(AbiValueType::vector(inner_value))
    }

    // IndexMap<K, V>, HashMap<K, V>, BTreeMap<K, V>
    // emits a map type with key and value types
    fn handle_map(&mut self, segment: &PathSegment) -> Result<AbiValueType, Error> {
        let (key_ty, value_ty) = get_two_type_args(segment)?;
        let key_value = self.resolve_value_type(key_ty)?;
        let value_value = self.resolve_value_type(value_ty)?;
        Ok(AbiValueType::map(key_value, value_value))
    }

    // IndexSet<T>, HashSet<T>, BTreeSet<T>
    // emits a set type with the element type
    fn handle_set(&mut self, segment: &PathSegment) -> Result<AbiValueType, Error> {
        let inner_ty = get_single_type_arg(segment)?;
        let inner_value = self.resolve_value_type(inner_ty)?;
        Ok(AbiValueType::set(inner_value))
    }

    // Option<T> creates a type definition and emits the inner type wrapped in Option
    fn handle_option(&mut self, type_path: &TypePath) -> Result<AbiValueType, Error> {
        let Some(segment) = type_path.path.segments.last() else {
            return Err(Error::new(
                type_path.span(),
                "Option type path must contain segments",
            ));
        };

        let inner_ty = get_single_type_arg(segment)?;
        let inner_value = self.resolve_value_type(inner_ty)?;
        let outer_name = type_to_string(&Type::Path(type_path.clone()))?;
        Ok(self.register_option_type(outer_name, inner_value))
    }

    fn handle_named_type(
        &mut self,
        ident: &str,
        span: Span,
        type_path: &TypePath,
    ) -> Result<AbiValueType, Error> {
        if let Ok(primitive) = PrimitiveType::try_from(ident) {
            return Ok(AbiValueType::primitive(primitive));
        }

        // Check if this is a self-reference type (e.g., self_refs::Holder)
        if let Some(self_ref) = self.resolve_self_ref_type(type_path) {
            return Ok(self_ref);
        }

        if let Some(struct_item) = self.struct_map.get(ident) {
            self.collect_struct_definition(ident, struct_item)?;
            return Ok(AbiValueType::named(ident));
        }

        if let Some(struct_item) = self.discovered_structs.get(ident).cloned() {
            self.collect_struct_definition(ident, &struct_item)?;
            return Ok(AbiValueType::named(ident));
        }

        if let Some(struct_item) = self.resolve_imported_struct(ident, span)? {
            self.collect_struct_definition(ident, &struct_item)?;
            self.discovered_structs
                .insert(ident.to_string(), struct_item);
            return Ok(AbiValueType::named(ident));
        }

        // Check for local enums in enum_map
        if let Some(enum_item) = self.enum_map.get(ident) {
            self.collect_enum_definition(ident, enum_item, span)?;
            return Ok(AbiValueType::named(ident));
        }

        // Check for already discovered enums from imports
        if let Some(enum_item) = self.discovered_enums.get(ident).cloned() {
            self.collect_enum_definition(ident, &enum_item, span)?;
            return Ok(AbiValueType::named(ident));
        }

        // Try to resolve as imported enum
        if let Some(enum_item) = self.resolve_imported_enum(ident, span)? {
            self.collect_enum_definition(ident, &enum_item, span)?;
            self.discovered_enums.insert(ident.to_string(), enum_item);
            return Ok(AbiValueType::named(ident));
        }

        // Check for local type aliases in current module
        if let Some(type_alias) = self.local_type_aliases.get(ident).cloned() {
            return self.resolve_type_alias(ident, &type_alias, span);
        }

        // Check for already discovered type aliases from imports
        if let Some(type_alias) = self.discovered_type_aliases.get(ident).cloned() {
            return self.resolve_type_alias(ident, &type_alias, span);
        }

        // Try to resolve as imported type alias
        if let Some(type_alias) = self.resolve_imported_type_alias(ident, span)? {
            self.discovered_type_aliases
                .insert(ident.to_string(), type_alias.clone());
            return self.resolve_type_alias(ident, &type_alias, span);
        }

        let resolved_path = self.resolve_type_path(type_path);

        if let Ok(system_type) = ident.parse::<SystemType>() {
            let system_path = system_type.path();
            let layout = system_type.expanded_layout().ok_or_else(|| {
                Error::new(
                    span,
                    format!("System type '{ident}' is generic and has no ABI layout"),
                )
            })?;
            if resolved_path
                .as_deref()
                .map(|path| path == system_path)
                .unwrap_or(true)
            {
                self.register_imported_type(system_type, layout, span)?;
                return Ok(AbiValueType::named(system_type.name()));
            }
        }

        if self.component_type_names.contains(ident) {
            self.register_component_type(ident, span)?;
            return Ok(AbiValueType::named(ident));
        }

        if self
            .contract_components_enum
            .as_ref()
            .is_some_and(|meta| meta.name == ident)
        {
            self.register_contract_components_enum(ident, span)?;
            return Ok(AbiValueType::named(ident));
        }

        // Type not found locally. This may be an external type imported from another
        // crate (e.g., a provider-declared contract reference type). Emit a Named
        // placeholder and record the full import path so cargo-genie can resolve it
        // post-build via DescribeAbi on the host.
        //
        // Two discovery paths:
        //   1. The bare name is in import_map (from a `use` statement) — ABI name
        //      is the simple ident (e.g., "Alpha").
        //   2. The type was referenced via a fully qualified path (e.g.,
        //      `alpha::Root`) — ABI name uses the source-level qualified path
        //      (e.g., "alpha::Root") so that `alpha::Root` and
        //      `implementation::Root` don't collide.
        if let Some(entry) = self.import_map.get(ident) {
            // Clone segments upfront to avoid borrow conflicts
            let segments = entry.segments.clone();

            // Check if this is a self_ref type imported via `use super::self_refs::TypeName;`
            // The import path would be ["super", "self_refs", "TypeName"] or similar
            if let Some(self_ref_type) = self.try_resolve_self_ref_from_segments(&segments) {
                return Ok(self_ref_type);
            }

            // Foreign self_refs from another contract are plain wrappers for ABI purposes.
            if Self::is_foreign_self_ref_segments(&segments) {
                self.register_component_type(ident, span)?;
                return Ok(AbiValueType::named(ident));
            }

            let candidate = UnresolvedAbiType::new(ident.to_string(), segments);
            if !self.unresolved_types.contains(&candidate) {
                self.unresolved_types.push(candidate);
            }
            return Ok(AbiValueType::named(ident));
        }

        if type_path.path.segments.len() >= 2 {
            // Fully qualified path like `alpha::Root` or `token_mock::instance::Alpha`.
            // Expand the first segment via import_map so the resolver gets the absolute path.
            // Use the source-level path as the ABI name to prevent collisions between
            // paths sharing the same final segment (e.g., alpha::Root vs implementation::Root).
            let first_seg = type_path.path.segments.first().map(|s| s.ident.to_string());
            if let Some(entry) = first_seg
                .as_deref()
                .and_then(|name| self.import_map.get(name))
            {
                let qualified_name: String = type_path
                    .path
                    .segments
                    .iter()
                    .map(|seg| seg.ident.to_string())
                    .collect::<Vec<_>>()
                    .join("::");
                let mut segments = entry.segments.clone();
                for seg in type_path.path.segments.iter().skip(1) {
                    segments.push(seg.ident.to_string());
                }

                // Check if this is a self_ref type from the current contract
                if let Some(self_ref_type) = self.try_resolve_self_ref_from_segments(&segments) {
                    return Ok(self_ref_type);
                }

                // Foreign self_refs from another contract are plain wrappers for ABI purposes.
                if Self::is_foreign_self_ref_segments(&segments) {
                    self.register_component_type(&qualified_name, span)?;
                    return Ok(AbiValueType::named(qualified_name));
                }

                // External type (including foreign self_refs). Emit as UnresolvedAbiType with
                // the literal source path so cargo-genie can resolve definitions post-build.
                let candidate = UnresolvedAbiType::new(qualified_name.clone(), segments);
                if !self.unresolved_types.contains(&candidate) {
                    self.unresolved_types.push(candidate);
                }
                return Ok(AbiValueType::named(qualified_name));
            }
        }

        // Handle direct crate-qualified paths without an import-map alias, e.g.
        // `fungible_token_interface::fungible_token_contract::instance::Alpha`.
        // We keep the ABI surface as the simple terminal name (`Alpha`) while
        // recording the full rust_path for post-build resolver lookup.
        self.maybe_record_external_alias_target(ident, type_path);
        if type_path.path.segments.len() >= 2 {
            let segments: Vec<String> = type_path
                .path
                .segments
                .iter()
                .map(|segment| segment.ident.to_string())
                .collect();

            let first_segment = segments.first().map(String::as_str);
            let should_resolve = !matches!(
                first_segment,
                Some("super" | "self" | "crate" | "genie" | "std" | "core" | "alloc")
            );
            if should_resolve {
                let candidate = UnresolvedAbiType::new(ident.to_string(), segments);
                if !self.unresolved_types.contains(&candidate) {
                    self.unresolved_types.push(candidate);
                }
                return Ok(AbiValueType::named(ident));
            }
        }
        Ok(AbiValueType::named(ident))
    }

    fn collect_struct_definition(
        &mut self,
        name: &str,
        item_struct: &ItemStruct,
    ) -> Result<(), Error> {
        if self.definitions.contains_key(name) {
            return Ok(());
        }

        if !item_struct.generics.params.is_empty() {
            return Err(Error::new(
                item_struct.ident.span(),
                format!(
                    "Struct '{name}' cannot use generics or lifetimes when exposed via ABI. Lifetimes and const generics are not supported."
                ),
            ));
        }

        let docs = extract_doc_lines(&item_struct.attrs);
        self.definitions.insert(
            name.to_string(),
            AbiTypeDefinition {
                name: name.into(),
                docs: docs.clone(),
                def: AbiValueType::tuple(Vec::new()),
            },
        );

        let definition_result = match &item_struct.fields {
            syn::Fields::Named(fields_named) => {
                let mut abi_fields = Vec::with_capacity(fields_named.named.len());
                for field in &fields_named.named {
                    let field_name = field
                        .ident
                        .as_ref()
                        .map(|ident| ident.to_string())
                        .unwrap_or_default();
                    let field_docs = extract_doc_lines(&field.attrs);
                    let field_type = self.resolve_value_type(&field.ty)?;
                    abi_fields.push(AbiStructField {
                        name: field_name.into(),
                        r#type: field_type,
                        docs: field_docs,
                    });
                }
                Ok(AbiValueType::Struct(AbiStructDef { fields: abi_fields }))
            }
            syn::Fields::Unnamed(fields_unnamed) => {
                let mut tuple_fields = Vec::with_capacity(fields_unnamed.unnamed.len());
                for field in &fields_unnamed.unnamed {
                    tuple_fields.push(self.resolve_value_type(&field.ty)?);
                }
                Ok(AbiValueType::tuple(tuple_fields))
            }
            syn::Fields::Unit => Ok(AbiValueType::tuple(Vec::new())),
        };

        match definition_result {
            Ok(definition) => {
                if let Some(entry) = self.definitions.get_mut(name) {
                    entry.docs = docs;
                    entry.def = definition;
                }
                Ok(())
            }
            Err(err) => {
                self.definitions.swap_remove(name);
                Err(err)
            }
        }
    }

    fn collect_enum_definition(
        &mut self,
        name: &str,
        item_enum: &ItemEnum,
        span: Span,
    ) -> Result<(), Error> {
        if self.definitions.contains_key(name) {
            return Ok(());
        }

        let docs = extract_doc_lines(&item_enum.attrs);
        self.definitions.insert(
            name.to_string(),
            AbiTypeDefinition {
                name: name.into(),
                docs: docs.clone(),
                def: AbiValueType::tuple(Vec::new()),
            },
        );

        match self.convert_enum_to_abi_type_definition(name, item_enum, span) {
            Ok(definition) => {
                if let Some(entry) = self.definitions.get_mut(name) {
                    entry.docs = definition.docs;
                    entry.def = definition.def;
                }
                Ok(())
            }
            Err(err) => {
                self.definitions.swap_remove(name);
                Err(err)
            }
        }
    }

    fn resolve_type_path(&self, type_path: &TypePath) -> Option<String> {
        if Self::path_has_multiple_segments(type_path)
            && Self::path_has_no_arguments(&type_path.path)
        {
            return Some(
                type_path
                    .path
                    .segments
                    .iter()
                    .map(|segment| segment.ident.to_string())
                    .collect::<Vec<_>>()
                    .join(CONTRACT_REF_SEPARATOR),
            );
        }

        let ident = type_path.path.segments.last()?.ident.to_string();
        self.import_map
            .get(&ident)
            .map(|entry| entry.segments.join(CONTRACT_REF_SEPARATOR))
    }

    /// Record unresolved external type paths encountered while resolving a type alias.
    ///
    /// This covers aliases like:
    /// `type FungibleTokenSystem = external_crate::contract::instance::Alpha;`
    /// where the component module only imports the alias itself.
    fn maybe_record_external_alias_target(&mut self, ident: &str, type_path: &TypePath) {
        if self.resolving_type_aliases.is_empty() || type_path.path.segments.len() < 2 {
            return;
        }

        let segments: Vec<String> = type_path
            .path
            .segments
            .iter()
            .map(|segment| segment.ident.to_string())
            .collect();

        if Self::is_local_module_path(&segments) {
            return;
        }

        // If first segment is imported in this module, one of the explicit unresolved
        // discovery branches above already handles this path.
        if segments
            .first()
            .is_some_and(|segment| self.import_map.contains_key(segment))
        {
            return;
        }

        let candidate = UnresolvedAbiType::new(ident.to_string(), segments);
        if !self.unresolved_types.contains(&candidate) {
            self.unresolved_types.push(candidate);
        }
    }

    fn path_has_multiple_segments(type_path: &TypePath) -> bool {
        type_path.path.leading_colon.is_some() || type_path.path.segments.len() > 1
    }

    fn path_has_no_arguments(path: &syn::Path) -> bool {
        path.segments
            .iter()
            .all(|segment| matches!(segment.arguments, PathArguments::None))
    }

    /// Try to resolve a self-reference type (e.g., self_refs::Holder).
    ///
    /// Self-ref types are generated for each component in the contract and are
    /// accessed via the `self_refs` module (e.g., `self_refs::Holder`, `self_refs::Root`).
    ///
    /// Returns `Some(AbiValueType::Named("self_refs::TypeName"))` if the path matches a self-ref type,
    /// `None` otherwise. Registers the type definition if not already registered.
    fn resolve_self_ref_type(&mut self, type_path: &TypePath) -> Option<AbiValueType> {
        use heck::ToSnakeCase;

        let segments: Vec<_> = type_path
            .path
            .segments
            .iter()
            .map(|s| s.ident.to_string())
            .collect();

        // Look for pattern: [..., SELF_REFS_MODULE_NAME, "ComponentName"]
        // Find the position of "self_refs" in the path
        let self_refs_pos = segments.iter().position(|s| s == SELF_REFS_MODULE_NAME)?;
        if !Self::is_local_self_ref_scope(&segments, self_refs_pos) {
            return None;
        }

        // The component name should be immediately after "self_refs" and must be the final segment
        let type_name_pos = self_refs_pos.checked_add(1)?;
        // Ensure this is the last segment (no trailing ::Foo)
        if type_name_pos != segments.len().checked_sub(1)? {
            return None;
        }
        let type_name = segments.get(type_name_pos)?;

        // Look up the component type index
        let component_type_index = *self.self_ref_types.get(type_name)?;

        // Build the ABI type name: "self_refs::TypeName"
        let abi_type_name = format!("{SELF_REFS_MODULE_NAME}::{type_name}");

        // Early exit: if already registered, return a Named reference to it.
        if self.definitions.contains_key(&abi_type_name) {
            return Some(AbiValueType::named(abi_type_name.as_str()));
        }

        // Convert PascalCase type name to snake_case component name
        let component_name = type_name.to_snake_case();

        // Create a ContractRef with SelfRef variant
        let self_ref_def =
            AbiContractRefDef::self_ref(component_name.clone(), component_type_index);

        // Register the type definition
        self.definitions.insert(
            abi_type_name.clone(),
            AbiTypeDefinition {
                name: abi_type_name.clone().into(),
                docs: vec![format!("Self-reference to {component_name} component")],
                def: AbiValueType::contract_ref(self_ref_def),
            },
        );

        Some(AbiValueType::named(abi_type_name.as_str()))
    }

    /// Try to resolve a self-reference type from expanded import path segments.
    ///
    /// This handles cases where a self_ref type was imported via
    /// `use super::self_refs::Holder;` and then used as bare `Holder`.
    /// The expanded segments would be `["super", "self_refs", "Holder"]`.
    ///
    /// Returns `Some(AbiValueType)` if the path matches a self-ref pattern,
    /// `None` otherwise.
    fn try_resolve_self_ref_from_segments(&mut self, segments: &[String]) -> Option<AbiValueType> {
        use heck::ToSnakeCase;

        // Look for pattern: [..., SELF_REFS_MODULE_NAME, "ComponentName"]
        let self_refs_pos = segments.iter().position(|s| s == SELF_REFS_MODULE_NAME)?;
        if !Self::is_local_self_ref_scope(segments, self_refs_pos) {
            return None;
        }

        // The component name should be immediately after "self_refs" and be the final segment
        let type_name_pos = self_refs_pos.checked_add(1)?;
        if type_name_pos != segments.len().checked_sub(1)? {
            return None;
        }
        let type_name = segments.get(type_name_pos)?;

        // Look up the component type index
        let component_type_index = *self.self_ref_types.get(type_name)?;

        // Build the ABI type name: "self_refs::TypeName"
        let abi_type_name = format!("{SELF_REFS_MODULE_NAME}::{type_name}");

        // Early exit: if already registered, return a Named reference to it.
        if self.definitions.contains_key(&abi_type_name) {
            return Some(AbiValueType::named(abi_type_name.as_str()));
        }

        // Convert PascalCase type name to snake_case component name
        let component_name = type_name.to_snake_case();

        // Create a ContractRef with SelfRef variant
        let self_ref_def =
            AbiContractRefDef::self_ref(component_name.clone(), component_type_index);

        // Register the type definition
        self.definitions.insert(
            abi_type_name.clone(),
            AbiTypeDefinition {
                name: abi_type_name.clone().into(),
                docs: vec![format!("Self-reference to {component_name} component")],
                def: AbiValueType::contract_ref(self_ref_def),
            },
        );

        Some(AbiValueType::named(abi_type_name.as_str()))
    }

    fn register_array_type(&mut self, array: &TypeArray) -> Result<AbiValueType, Error> {
        // Return the array type inline - don't register as a named type definition.
        // Arrays are handled inline by the client SDK and don't need separate definitions.
        let inner = self.resolve_value_type(&array.elem)?;
        let length = extract_array_length(&array.len)?;
        Ok(AbiValueType::array(inner, length))
    }

    fn register_option_type(&mut self, _type_name: String, inner: AbiValueType) -> AbiValueType {
        // Return the Option type inline - don't register as a named type definition.
        // Options are handled inline by the client SDK and don't need separate definitions.
        AbiValueType::option(inner)
    }

    fn register_component_type(&mut self, name: &str, span: Span) -> Result<(), Error> {
        if self.definitions.contains_key(name) {
            return Ok(());
        }

        let gvm_component = SystemType::GvmComponentId;
        let gvm_layout = gvm_component.expanded_layout().ok_or_else(|| {
            Error::new(
                span,
                "GvmComponentId must expose an ABI layout in the system type list",
            )
        })?;
        self.register_imported_type(gvm_component, gvm_layout, span)?;

        let field = AbiStructField {
            name: "component_id".into(),
            r#type: AbiValueType::named(gvm_component.name()),
            docs: Vec::new(),
        };

        self.definitions.insert(
            name.to_string(),
            AbiTypeDefinition {
                name: name.into(),
                docs: vec![format!("Auto-generated component type for {name}")],
                def: AbiValueType::Struct(AbiStructDef {
                    fields: vec![field],
                }),
            },
        );

        Ok(())
    }

    fn resolve_type_alias(
        &mut self,
        alias_name: &str,
        type_alias: &ItemType,
        span: Span,
    ) -> Result<AbiValueType, Error> {
        if !self.resolving_type_aliases.insert(alias_name.to_string()) {
            return Err(Error::new(
                span,
                format!("Cyclic type alias detected for '{alias_name}'"),
            ));
        }

        let result = self.resolve_value_type(&type_alias.ty);
        self.resolving_type_aliases.remove(alias_name);
        result
    }

    fn register_contract_components_enum(&mut self, name: &str, span: Span) -> Result<(), Error> {
        if self.definitions.contains_key(name) {
            return Ok(());
        }

        let Some(metadata) = self
            .contract_components_enum
            .as_ref()
            .filter(|meta| meta.name == name)
        else {
            return Err(Error::new(
                span,
                format!("Contract components enum metadata missing for '{name}'"),
            ));
        };

        // Discriminants are sequential indices (0, 1, 2...) for Borsh wire format.
        // The actual Rust discriminant values are ignored; only variant order matters.
        // The wire format discriminant is the variant's position in the vector.
        let variants: Vec<AbiVariant> = metadata
            .variants
            .iter()
            .map(|variant| AbiVariant {
                name: VariantName::from(variant.name.as_str()),
                fields: None,
                docs: Vec::new(),
            })
            .collect();

        let enum_def = AbiEnumDef::new(variants).map_err(|err| {
            Error::new(
                span,
                format!("Contract components enum '{name}' validation failed: {err}"),
            )
        })?;

        self.definitions.insert(
            name.to_string(),
            AbiTypeDefinition {
                name: name.into(),
                docs: Vec::new(),
                def: AbiValueType::Enum(enum_def),
            },
        );

        Ok(())
    }

    fn register_imported_type(
        &mut self,
        system_type: SystemType,
        layout: AbiValueType,
        span: Span,
    ) -> Result<(), Error> {
        let type_name = system_type.name();
        if self.definitions.contains_key(type_name) {
            return Ok(());
        }

        if let AbiValueType::Enum(ref enum_def) = layout {
            enum_def.ensure_valid().map_err(|err| {
                Error::new(
                    span,
                    format!("System type '{type_name}' enum definition is invalid: {err}"),
                )
            })?;
        }

        self.definitions.insert(
            type_name.to_string(),
            AbiTypeDefinition {
                name: type_name.into(),
                docs: Vec::new(),
                def: AbiValueType::Imported(
                    AbiImportedDef::builder()
                        .path(SystemPath::from(system_type.path()))
                        .layout(Box::new(layout.clone()))
                        .build(),
                ),
            },
        );

        Ok(())
    }

    fn resolve_imported_struct(
        &mut self,
        ident: &str,
        span: Span,
    ) -> Result<Option<ItemStruct>, Error> {
        let resolved = self.resolve_crate_import(ident, span)?;
        let Some(resolved) = resolved else {
            return Ok(None);
        };
        let search_scope = resolved.scoped_items(span)?;

        // Index all types from the resolved file so sibling types can be resolved
        // when processing struct fields (e.g., X contains Y,
        // both defined in Z.rs)
        self.index_types_from_items(search_scope);

        match find_struct_in_items(search_scope, &resolved.source_ident) {
            Some(struct_item) => Ok(Some(struct_item)),
            None => Ok(None),
        }
    }

    fn resolve_imported_enum(
        &mut self,
        ident: &str,
        span: Span,
    ) -> Result<Option<ItemEnum>, Error> {
        let resolved = self.resolve_crate_import(ident, span)?;
        let Some(resolved) = resolved else {
            return Ok(None);
        };
        let search_scope = resolved.scoped_items(span)?;

        // Index all types from the resolved file so sibling types can be resolved
        // when processing enum fields (e.g., enum variant contains struct defined in same file)
        self.index_types_from_items(search_scope);

        match find_enum_in_items(search_scope, &resolved.source_ident) {
            Some(enum_item) => Ok(Some(enum_item)),
            None => Ok(None),
        }
    }

    fn resolve_imported_type_alias(
        &mut self,
        ident: &str,
        span: Span,
    ) -> Result<Option<ItemType>, Error> {
        let resolved = self.resolve_crate_import(ident, span)?;
        let Some(resolved) = resolved else {
            return Ok(None);
        };
        let search_scope = resolved.scoped_items(span)?;

        // Index all types from the resolved file so sibling types can be resolved
        self.index_types_from_items(search_scope);

        match find_type_alias_in_items(search_scope, &resolved.source_ident) {
            Some(type_alias) => Ok(Some(type_alias)),
            None => Ok(None),
        }
    }

    /// Index all structs, enums, and type aliases from a parsed file's items.
    /// This enables resolution of sibling types when processing imported type fields.
    fn index_types_from_items(&mut self, items: &[Item]) {
        for item in items {
            match item {
                Item::Struct(item_struct) => {
                    let name = item_struct.ident.to_string();
                    self.discovered_structs
                        .entry(name)
                        .or_insert_with(|| item_struct.clone());
                }
                Item::Enum(item_enum) => {
                    let name = item_enum.ident.to_string();
                    self.discovered_enums
                        .entry(name)
                        .or_insert_with(|| item_enum.clone());
                }
                Item::Type(item_type) => {
                    let name = item_type.ident.to_string();
                    self.discovered_type_aliases
                        .entry(name)
                        .or_insert_with(|| item_type.clone());
                }
                Item::Mod(module) => {
                    if let Some((_, nested_items)) = &module.content {
                        self.index_types_from_items(nested_items);
                    }
                }
                _ => {}
            }
        }
    }

    /// Resolve an error type from local enums or imports and convert it to ABI type definition
    pub(crate) fn resolve_error_type(
        &mut self,
        ident: &str,
        span: Span,
    ) -> Result<Option<AbiTypeDefinition>, Error> {
        self.resolve_abi_type(ident, span, AbiTypeKind::Error)
    }

    /// Resolve an event type from local structs or imports and convert it to ABI type definition
    pub(crate) fn resolve_event_type(
        &mut self,
        ident: &str,
        span: Span,
    ) -> Result<Option<AbiTypeDefinition>, Error> {
        self.resolve_abi_type(ident, span, AbiTypeKind::Event)
    }

    /// Resolve an ABI type (error or event) from local definitions or imports
    fn resolve_abi_type(
        &mut self,
        ident: &str,
        span: Span,
        kind: AbiTypeKind,
    ) -> Result<Option<AbiTypeDefinition>, Error> {
        // First, try to find in local map
        match kind {
            AbiTypeKind::Error => {
                if let Some(item_enum) = self.enum_map.get(ident) {
                    return self
                        .convert_enum_to_abi_type_definition(ident, item_enum, span)
                        .map(Some);
                }
            }
            AbiTypeKind::Event => {
                if let Some(item_struct) = self.struct_map.get(ident) {
                    let item_struct = item_struct.clone();
                    return self
                        .convert_struct_to_abi_type_definition(ident, &item_struct, span)
                        .map(Some);
                }
            }
        }

        // Then try to find in import map
        let resolved = self.resolve_crate_import(ident, span)?;
        let Some(resolved) = resolved else {
            return self.resolve_abi_type_from_imported_module_aliases(ident, span, kind);
        };
        let search_scope = resolved.scoped_items(span)?;

        // If the imported item is a module alias (e.g., `use crate::x::events::holder as events;`)
        // search inside that module first. Otherwise search within the resolved scope directly.
        let scoped_items =
            find_direct_module_items(search_scope, &resolved.source_ident).unwrap_or(search_scope);

        // Find and convert the item from the resolved scope
        match kind {
            AbiTypeKind::Error => {
                let enum_item = find_enum_in_items(scoped_items, ident)
                    .or_else(|| {
                        find_reexported_enum_in_items(
                            scoped_items,
                            &resolved.parsed_file.items,
                            ident,
                        )
                    })
                    .ok_or_else(|| {
                        Error::new(
                            span,
                            format!(
                                "Error type definition not found for '{}' in {}",
                                ident,
                                resolved.module_file.display()
                            ),
                        )
                    })?;
                self.convert_enum_to_abi_type_definition(ident, &enum_item, span)
                    .map(Some)
            }
            AbiTypeKind::Event => {
                let struct_item = find_struct_in_items(scoped_items, ident)
                    .or_else(|| {
                        find_reexported_struct_in_items(
                            scoped_items,
                            &resolved.parsed_file.items,
                            ident,
                        )
                    })
                    .ok_or_else(|| {
                        Error::new(
                            span,
                            format!(
                                "Event type definition not found for '{}' in {}",
                                ident,
                                resolved.module_file.display()
                            ),
                        )
                    })?;
                self.convert_struct_to_abi_type_definition(ident, &struct_item, span)
                    .map(Some)
            }
        }
    }

    fn resolve_abi_type_from_imported_module_aliases(
        &mut self,
        ident: &str,
        span: Span,
        kind: AbiTypeKind,
    ) -> Result<Option<AbiTypeDefinition>, Error> {
        let import_entries: Vec<(String, ImportEntry)> = self
            .import_map
            .iter()
            .map(|(key, entry)| (key.clone(), entry.clone()))
            .collect();

        let mut resolution_errors: Vec<(String, Error)> = Vec::new();

        for (import_key, import_entry) in import_entries {
            // This fallback is only for module aliases (e.g. `...::holder as events`).
            // Direct type imports must not expose sibling types from the same source file.
            if import_entry.source_ident == import_key {
                continue;
            }

            let resolved = match self.resolve_crate_import(&import_key, span) {
                Ok(Some(resolved)) => resolved,
                Ok(None) => continue,
                Err(err) => {
                    resolution_errors.push((import_key, err));
                    continue;
                }
            };
            let Some(search_scope) = find_module_scope_items(
                &resolved.parsed_file.items,
                &resolved.module_scope_segments,
            ) else {
                continue;
            };
            let scoped_items = if let Some(module_items) =
                find_direct_module_items(search_scope, &resolved.source_ident)
            {
                module_items
            } else if resolved.module_scope_segments.is_empty()
                && module_file_matches_ident(&resolved.module_file, &resolved.source_ident)
            {
                // Covers `use crate::foo::bar as baz;` when `bar` is defined in `bar.rs`.
                search_scope
            } else {
                continue;
            };

            match kind {
                AbiTypeKind::Error => {
                    if let Some(enum_item) = find_enum_in_items(scoped_items, ident).or_else(|| {
                        find_reexported_enum_in_items(
                            scoped_items,
                            &resolved.parsed_file.items,
                            ident,
                        )
                    }) {
                        return self
                            .convert_enum_to_abi_type_definition(ident, &enum_item, span)
                            .map(Some);
                    }
                }
                AbiTypeKind::Event => {
                    if let Some(struct_item) =
                        find_struct_in_items(scoped_items, ident).or_else(|| {
                            find_reexported_struct_in_items(
                                scoped_items,
                                &resolved.parsed_file.items,
                                ident,
                            )
                        })
                    {
                        return self
                            .convert_struct_to_abi_type_definition(ident, &struct_item, span)
                            .map(Some);
                    }
                }
            }
        }

        // We only reach here if the type was not found through any alias. If any
        // alias failed to resolve, we can't be sure the type isn't behind that broken
        // import, so surface the error rather than silently dropping the type from the ABI.
        if let Some((failed_import, first_err)) = resolution_errors.into_iter().next() {
            return Err(Error::new(
                span,
                format!(
                    "Failed to resolve type '{ident}': import '{failed_import}' \
                     could not be resolved: {first_err}"
                ),
            ));
        }

        Ok(None)
    }

    /// Convert an ItemStruct to an AbiTypeDefinition for event types
    fn convert_struct_to_abi_type_definition(
        &mut self,
        name: &str,
        item_struct: &ItemStruct,
        span: Span,
    ) -> Result<AbiTypeDefinition, Error> {
        if !item_struct.generics.params.is_empty() {
            return Err(Error::new(
                span,
                format!(
                    "Event type '{name}' cannot use generics or lifetimes when exposed via ABI."
                ),
            ));
        }

        let docs = extract_doc_lines(&item_struct.attrs);

        let def = match &item_struct.fields {
            syn::Fields::Named(fields_named) => {
                let mut abi_fields = Vec::with_capacity(fields_named.named.len());
                for field in &fields_named.named {
                    let field_name = field
                        .ident
                        .as_ref()
                        .map(|ident| ident.to_string())
                        .unwrap_or_default();
                    let field_docs = extract_doc_lines(&field.attrs);
                    let field_type = self.resolve_value_type(&field.ty)?;
                    abi_fields.push(AbiStructField {
                        name: field_name.into(),
                        r#type: field_type,
                        docs: field_docs,
                    });
                }
                AbiValueType::Struct(AbiStructDef { fields: abi_fields })
            }
            syn::Fields::Unnamed(fields_unnamed) => {
                let mut tuple_fields = Vec::with_capacity(fields_unnamed.unnamed.len());
                for field in &fields_unnamed.unnamed {
                    tuple_fields.push(self.resolve_value_type(&field.ty)?);
                }
                AbiValueType::tuple(tuple_fields)
            }
            syn::Fields::Unit => AbiValueType::tuple(Vec::new()),
        };

        Ok(AbiTypeDefinition {
            name: name.into(),
            docs,
            def,
        })
    }

    /// Resolve a crate-local import to its parsed file and source identifier.
    /// Returns None if the identifier is not in the import map or is not a crate-local import.
    fn resolve_crate_import(
        &self,
        ident: &str,
        span: Span,
    ) -> Result<Option<ResolvedCrateImport>, Error> {
        let entry = match self.import_map.get(ident) {
            Some(entry) => entry,
            None => return Ok(None),
        };

        // Only resolve crate-local imports
        if entry.segments.is_empty() || entry.segments[0] != "crate" {
            return Ok(None);
        }

        let manifest_dir = env::var("CARGO_MANIFEST_DIR").map_err(|_| {
            Error::new(
                span,
                "CARGO_MANIFEST_DIR is not set; cannot resolve imported types",
            )
        })?;
        let manifest_path = PathBuf::from(manifest_dir);
        let module_segments = if entry.segments.len() <= 2 {
            Vec::new()
        } else {
            entry.segments[1..entry.segments.len() - 1].to_vec()
        };

        let (module_file, module_scope_segments) =
            resolve_module_file_path_with_scope(&manifest_path, &module_segments).ok_or_else(
                || {
                    Error::new(
                        span,
                        format!(
                            "Unable to locate source file for import '{}'",
                            entry.segments.join(CONTRACT_REF_SEPARATOR)
                        ),
                    )
                },
            )?;

        let file_src = fs::read_to_string(&module_file).map_err(|err| {
            Error::new(
                span,
                format!("Failed to read {}: {err}", module_file.display()),
            )
        })?;
        let parsed_file = syn::parse_file(&file_src).map_err(|err| {
            Error::new(
                span,
                format!("Failed to parse {}: {err}", module_file.display()),
            )
        })?;

        Ok(Some(ResolvedCrateImport {
            parsed_file,
            source_ident: entry.source_ident.clone(),
            module_file,
            module_scope_segments,
        }))
    }

    /// Convert a named field to an AbiStructField
    fn convert_named_field_to_abi(&mut self, field: &syn::Field) -> Result<AbiStructField, Error> {
        let field_name = field
            .ident
            .as_ref()
            .map(|i| i.to_string())
            .unwrap_or_default();
        let field_type = self.resolve_value_type(&field.ty)?;
        let field_docs = extract_doc_lines(&field.attrs);
        Ok(AbiStructField::new(field_name, field_type, field_docs))
    }

    /// Convert a syn::ItemEnum to an AbiTypeDefinition
    fn convert_enum_to_abi_type_definition(
        &mut self,
        name: &str,
        item_enum: &ItemEnum,
        span: Span,
    ) -> Result<AbiTypeDefinition, Error> {
        let enum_name = name.to_string();

        if !item_enum.generics.params.is_empty() {
            return Err(Error::new(
                item_enum.ident.span(),
                format!(
                    "Enum '{enum_name}' cannot use generics or lifetimes when exposed via ABI. \
                     Lifetimes and const generics are not supported."
                ),
            ));
        }

        let docs = extract_doc_lines(&item_enum.attrs);

        let mut variants = Vec::with_capacity(item_enum.variants.len());
        for variant in &item_enum.variants {
            let variant_name = variant.ident.to_string();
            let variant_docs = extract_doc_lines(&variant.attrs);

            let fields = match &variant.fields {
                syn::Fields::Unit => None,
                syn::Fields::Unnamed(fields) => {
                    let field_types: Result<Vec<_>, _> = fields
                        .unnamed
                        .iter()
                        .map(|f| self.resolve_value_type(&f.ty))
                        .collect();
                    Some(AbiVariantFields::Tuple(field_types?))
                }
                syn::Fields::Named(fields) => {
                    let named_fields: Result<Vec<AbiStructField>, Error> = fields
                        .named
                        .iter()
                        .map(|f| self.convert_named_field_to_abi(f))
                        .collect();
                    Some(AbiVariantFields::Named(named_fields?))
                }
            };

            let abi_variant = AbiVariant {
                name: variant_name.into(),
                fields,
                docs: variant_docs,
            };
            variants.push(abi_variant);
        }

        let enum_def = AbiEnumDef::new(variants).map_err(|e| Error::new(span, e.to_string()))?;

        Ok(AbiTypeDefinition {
            name: enum_name.into(),
            docs,
            def: AbiValueType::Enum(enum_def),
        })
    }
}

fn resolve_module_file_path(manifest_dir: &Path, modules: &[String]) -> Option<PathBuf> {
    let src_dir = manifest_dir.join("src");
    if modules.is_empty() {
        let lib_rs = src_dir.join("lib.rs");
        if lib_rs.exists() {
            return Some(lib_rs);
        }
        let main_rs = src_dir.join("main.rs");
        if main_rs.exists() {
            return Some(main_rs);
        }
        return None;
    }

    let mut relative = PathBuf::new();
    for segment in modules {
        relative.push(segment);
    }

    let mut file_relative = relative.clone();
    file_relative.set_extension("rs");
    let file_candidate = src_dir.join(&file_relative);
    if file_candidate.exists() {
        return Some(file_candidate);
    }

    let mod_candidate = src_dir.join(&relative).join("mod.rs");
    if mod_candidate.exists() {
        return Some(mod_candidate);
    }

    None
}

fn resolve_module_file_path_with_scope(
    manifest_dir: &Path,
    modules: &[String],
) -> Option<(PathBuf, Vec<String>)> {
    for split_idx in (0..=modules.len()).rev() {
        let file_scope = &modules[..split_idx];
        if let Some(module_file) = resolve_module_file_path(manifest_dir, file_scope) {
            let module_scope_segments = modules[split_idx..].to_vec();
            return Some((module_file, module_scope_segments));
        }
    }
    None
}

fn find_struct_in_items(items: &[Item], ident: &str) -> Option<ItemStruct> {
    for item in items {
        match item {
            Item::Struct(item_struct) if item_struct.ident == ident => {
                return Some(item_struct.clone());
            }
            Item::Mod(module) => {
                if let Some((_, nested_items)) = &module.content
                    && let Some(found) = find_struct_in_items(nested_items, ident)
                {
                    return Some(found);
                }
            }
            _ => {}
        }
    }
    None
}

fn find_enum_in_items(items: &[Item], ident: &str) -> Option<ItemEnum> {
    for item in items {
        match item {
            Item::Enum(item_enum) if item_enum.ident == ident => {
                return Some(item_enum.clone());
            }
            Item::Mod(module) => {
                if let Some((_, nested_items)) = &module.content
                    && let Some(found) = find_enum_in_items(nested_items, ident)
                {
                    return Some(found);
                }
            }
            _ => {}
        }
    }
    None
}

/// Find a type alias definition by name within a parsed file's items (including inline modules).
///
/// We need this for crate-local imports where the alias is defined in the target module,
/// possibly nested inside inline submodules. The ABI collector resolves imports to a parsed
/// file and then looks up the alias so it can resolve the underlying type (and detect cycles).
fn find_type_alias_in_items(items: &[Item], ident: &str) -> Option<ItemType> {
    for item in items {
        match item {
            Item::Type(item_type) if item_type.ident == ident => {
                return Some(item_type.clone());
            }
            Item::Mod(module) => {
                if let Some((_, nested_items)) = &module.content
                    && let Some(found) = find_type_alias_in_items(nested_items, ident)
                {
                    return Some(found);
                }
            }
            _ => {}
        }
    }
    None
}

fn collect_item_uses(items: &[Item]) -> Vec<ItemUse> {
    items
        .iter()
        .filter_map(|item| match item {
            Item::Use(item_use) => Some(item_use.clone()),
            _ => None,
        })
        .collect()
}

fn find_reexported_enum_in_items(
    scoped_items: &[Item],
    file_items: &[Item],
    ident: &str,
) -> Option<ItemEnum> {
    let imports = collect_item_uses(scoped_items);
    let import_map = build_import_map(&imports).ok()?;
    let entry = import_map.get(ident)?;
    find_enum_in_items(file_items, &entry.source_ident)
}

fn find_reexported_struct_in_items(
    scoped_items: &[Item],
    file_items: &[Item],
    ident: &str,
) -> Option<ItemStruct> {
    let imports = collect_item_uses(scoped_items);
    let import_map = build_import_map(&imports).ok()?;
    let entry = import_map.get(ident)?;
    find_struct_in_items(file_items, &entry.source_ident)
}

fn find_module_scope_items<'a>(
    items: &'a [Item],
    module_segments: &[String],
) -> Option<&'a [Item]> {
    if module_segments.is_empty() {
        return Some(items);
    }

    let target = module_segments.first()?;
    for item in items {
        if let Item::Mod(module) = item
            && module.ident == target.as_str()
            && let Some((_, nested_items)) = &module.content
        {
            return find_module_scope_items(nested_items, &module_segments[1..]);
        }
    }
    None
}

fn find_direct_module_items<'a>(items: &'a [Item], module_ident: &str) -> Option<&'a [Item]> {
    for item in items {
        if let Item::Mod(module) = item
            && module.ident == module_ident
            && let Some((_, nested_items)) = &module.content
        {
            return Some(nested_items);
        }
    }
    None
}

fn module_file_matches_ident(module_file: &Path, ident: &str) -> bool {
    let Some(file_stem) = module_file.file_stem().and_then(|stem| stem.to_str()) else {
        return false;
    };

    if file_stem == ident {
        return true;
    }

    if file_stem != "mod" {
        return false;
    }

    module_file
        .parent()
        .and_then(|parent| parent.file_name())
        .and_then(|name| name.to_str())
        == Some(ident)
}

fn build_import_map(imports: &[ItemUse]) -> Result<HashMap<String, ImportEntry>, Error> {
    let mut map = HashMap::new();
    for item in imports {
        collect_use_tree(&item.tree, Vec::new(), &mut map)?;
    }
    Ok(map)
}

fn collect_use_tree(
    tree: &UseTree,
    mut prefix: Vec<String>,
    map: &mut HashMap<String, ImportEntry>,
) -> Result<(), Error> {
    match tree {
        UseTree::Path(path) => {
            prefix.push(path.ident.to_string());
            collect_use_tree(&path.tree, prefix, map)?;
        }
        UseTree::Name(name) => {
            let mut segments = prefix.clone();
            let ident = name.ident.to_string();
            segments.push(ident.clone());
            map.insert(
                ident.clone(),
                ImportEntry {
                    segments,
                    source_ident: ident,
                },
            );
        }
        UseTree::Rename(rename) => {
            let mut segments = prefix.clone();
            segments.push(rename.ident.to_string());
            map.insert(
                rename.rename.to_string(),
                ImportEntry {
                    segments,
                    source_ident: rename.ident.to_string(),
                },
            );
        }
        UseTree::Group(group) => {
            for item in &group.items {
                collect_use_tree(item, prefix.clone(), map)?;
            }
        }
        UseTree::Glob(glob) => {
            let base = prefix.join("::");
            return Err(Error::new(
                glob.span(),
                format!(
                    "Wildcard imports (`use {base}::*`) are not supported in contract \
                     component modules. The ABI generator needs explicit type names to \
                     resolve external types. Use explicit imports instead, e.g.:\n  \
                     use {base}::{{TypeA, TypeB}};"
                ),
            ));
        }
    }
    Ok(())
}

/// Get the single type argument from a path segment, e.g. Vec<T> or Option<T> -> T
/// Does not support lifetimes or const generics.
/// Supports nested types, e.g. Vec<Vec<T>> or Option<Option<T>>.
fn get_single_type_arg(segment: &PathSegment) -> Result<&Type, Error> {
    let PathArguments::AngleBracketed(args) = &segment.arguments else {
        return Err(Error::new(
            segment.ident.span(),
            format!(
                "Collection type '{}' must have type arguments (e.g. Vec<T>)",
                segment.ident
            ),
        ));
    };

    // Check for non-type arguments (lifetimes, const generics)
    if args
        .args
        .iter()
        .any(|arg| !matches!(arg, GenericArgument::Type(_)))
    {
        return Err(Error::new(
            segment.ident.span(),
            format!(
                "Lifetimes and const generics are not supported in ABI types: {}<...>",
                segment.ident
            ),
        ));
    }

    // Extract the single type argument
    match args.args.len() {
        1 => {
            if let Some(GenericArgument::Type(inner)) = args.args.first() {
                Ok(inner)
            } else {
                // This should be unreachable due to the check above, but kept for safety
                Err(Error::new(
                    segment.ident.span(),
                    format!("{}<T> must specify a single type argument", segment.ident),
                ))
            }
        }
        0 => Err(Error::new(
            segment.ident.span(),
            format!(
                "{}<T> must specify exactly one type argument",
                segment.ident
            ),
        )),
        _ => Err(Error::new(
            segment.ident.span(),
            format!(
                "{}<T> must specify exactly one type argument (found {})",
                segment.ident,
                args.args.len()
            ),
        )),
    }
}

/// Get two type arguments from a path segment, e.g. HashMap<K, V> -> (K, V)
/// Does not support lifetimes or const generics.
fn get_two_type_args(segment: &PathSegment) -> Result<(&Type, &Type), Error> {
    let PathArguments::AngleBracketed(args) = &segment.arguments else {
        return Err(Error::new(
            segment.ident.span(),
            format!(
                "Map type '{}' must have type arguments (e.g. HashMap<K, V>)",
                segment.ident
            ),
        ));
    };

    // Check for non-type arguments (lifetimes, const generics)
    if args
        .args
        .iter()
        .any(|arg| !matches!(arg, GenericArgument::Type(_)))
    {
        return Err(Error::new(
            segment.ident.span(),
            format!(
                "Lifetimes and const generics are not supported in ABI types: {}<...>",
                segment.ident
            ),
        ));
    }

    // Extract the two type arguments
    if args.args.len() != 2 {
        return Err(Error::new(
            segment.ident.span(),
            format!(
                "{}<K, V> must specify exactly two type arguments (found {})",
                segment.ident,
                args.args.len()
            ),
        ));
    }

    let mut iter = args.args.iter();
    let key = match iter.next() {
        Some(GenericArgument::Type(ty)) => ty,
        _ => {
            return Err(Error::new(
                segment.ident.span(),
                format!("{}<K, V> first argument must be a type", segment.ident),
            ));
        }
    };
    let value = match iter.next() {
        Some(GenericArgument::Type(ty)) => ty,
        _ => {
            return Err(Error::new(
                segment.ident.span(),
                format!("{}<K, V> second argument must be a type", segment.ident),
            ));
        }
    };

    Ok((key, value))
}

fn parse_type_from_str(type_str: &str, span: Span) -> Result<Type, Error> {
    syn::parse_str::<Type>(type_str).map_err(|err| {
        Error::new(
            span,
            format!("Failed to parse type '{type_str}' for ABI collection: {err}"),
        )
    })
}

/// Generate ABI scaffold (methods + referenced types + error types + event types + storage) from function information
#[derive(Debug)]
pub(crate) struct AbiGenerationOutput {
    pub methods: Vec<AbiMethod>,
    pub types: Vec<AbiTypeDefinition>,
    pub errors: Vec<AbiTypeDefinition>,
    pub events: Vec<AbiTypeDefinition>,
    /// Storage schema for this component. None for unit structs (no fields).
    pub storage: Option<AbiSelfStorageSchema>,
    /// External types that need post-build resolution via DescribeAbi.
    pub unresolved_types: Vec<UnresolvedAbiType>,
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct InstallationContext<'a> {
    pub has_installation_request: bool,
    pub contract_role_type: Option<&'a str>,
    pub root_installation_return_type: Option<&'a str>,
}

/// Collection of function lists for ABI generation
pub(crate) struct FunctionLists<'a> {
    pub entry_functions: &'a [FunctionInfo],
    pub private_functions: &'a [FunctionInfo],
    pub install_functions: &'a [FunctionInfo],
    pub deploy_functions: &'a [FunctionInfo],
}

/// Type metadata needed for ABI generation
pub(crate) struct TypeMetadata<'a> {
    pub struct_definitions: &'a HashMap<String, ItemStruct>,
    pub enum_definitions: &'a HashMap<String, ItemEnum>,
    pub type_alias_definitions: &'a HashMap<String, ItemType>,
    pub imports: &'a [ItemUse],
    pub component_type_names: &'a HashSet<String>,
    pub contract_components_enum: Option<ComponentsEnumMetadata>,
    /// Error type names from `#[protocol(errors = [...])]` attribute
    pub error_type_names: &'a [syn::Ident],
    /// Event type names from genie manifest
    pub event_type_names: &'a [syn::Ident],
    /// Self-reference types for components within this contract.
    /// Maps PascalCase type names (e.g., "Root", "Holder") to component type indices.
    pub self_ref_types: &'a HashMap<String, u32>,
    /// Component struct name (e.g., `"FungibleTokenRoot"`)
    pub struct_name: &'a str,
    /// Component struct fields for storage schema generation
    pub struct_fields: &'a [StructField],
}

/// Generate ABI methods from function information
pub(crate) fn generate_module_abi(
    functions: FunctionLists<'_>,
    installation: InstallationContext<'_>,
    type_metadata: TypeMetadata<'_>,
) -> Result<AbiGenerationOutput, Error> {
    let mut collector = TypeCollector::new(
        type_metadata.struct_definitions,
        type_metadata.enum_definitions,
        type_metadata.imports,
        type_metadata.component_type_names,
        type_metadata.contract_components_enum,
    )?;
    collector.set_local_type_alias_definitions(type_metadata.type_alias_definitions);
    collector.set_self_ref_types(type_metadata.self_ref_types.clone());

    // Set the system installation return type so install functions can reference it
    collector.set_system_installation_return_type(
        installation
            .root_installation_return_type
            .map(|s| s.to_string()),
    );

    let entry_len = functions.entry_functions.len();
    let private_len = functions.private_functions.len();
    let install_len = functions.install_functions.len();
    let deploy_len = functions.deploy_functions.len();
    let extra = if installation.has_installation_request {
        1
    } else {
        0
    };
    let total_len = entry_len + private_len + install_len + deploy_len + extra;
    let mut methods = Vec::with_capacity(total_len);

    // Process entry functions (view, owner, public)
    // Use the specific attribute kind from FunctionInfo
    for func in functions.entry_functions {
        if let Some(kind) = func.attribute_kind.as_deref() {
            methods.push(function_info_to_abi_method(func, kind, &mut collector)?);
        } else {
            return Err(Error::new(
                func.name.span(),
                format!(
                    "Entry function '{}' must have an access modifier attribute (view, owner, or public)",
                    func.name
                ),
            ));
        }
    }

    // Process private functions
    for func in functions.private_functions {
        methods.push(function_info_to_abi_method(func, PRIVATE, &mut collector)?);
    }

    // Process install functions
    for func in functions.install_functions {
        methods.push(function_info_to_abi_method(func, INSTALL, &mut collector)?);
    }

    // Process deploy functions
    for func in functions.deploy_functions {
        methods.push(function_info_to_abi_method(func, DEPLOY, &mut collector)?);
    }

    // Add installation_request if this is a system component with non-system components
    if installation.has_installation_request {
        methods.push(create_installation_request_abi_method(
            installation.contract_role_type,
            installation.root_installation_return_type,
            &mut collector,
        )?);
    }

    // Sort methods by name for deterministic ABI output
    methods.sort_by(|a, b| a.name.as_ref().cmp(b.name.as_ref()));

    // Process error types from #[protocol(errors = [...])] attribute or genie manifest.
    // Each module only includes error types that it actually imports - modules that don't
    // import a particular error type will not have it in their ABI.
    let mut errors = Vec::with_capacity(type_metadata.error_type_names.len());
    for error_type_name in type_metadata.error_type_names {
        if let Some(error_def) =
            collector.resolve_error_type(&error_type_name.to_string(), error_type_name.span())?
        {
            errors.push(error_def);
        }
        // Silently skip error types not imported by this module - each module's ABI
        // only contains error types that the module explicitly imports.
    }

    // Sort errors by name for deterministic ABI output
    errors.sort_by(|a, b| a.name.as_ref().cmp(b.name.as_ref()));

    // Process event types from genie manifest.
    // Each module only includes event types that it actually imports - modules that don't
    // import a particular event type will not have it in their ABI.
    let mut events = Vec::with_capacity(type_metadata.event_type_names.len());
    for event_type_name in type_metadata.event_type_names {
        if let Some(event_def) =
            collector.resolve_event_type(&event_type_name.to_string(), event_type_name.span())?
        {
            events.push(event_def);
        }
        // Silently skip event types not imported by this module - each module's ABI
        // only contains event types that the module explicitly imports.
    }

    // Sort events by name for deterministic ABI output
    events.sort_by(|a, b| a.name.as_ref().cmp(b.name.as_ref()));

    // Generate storage schema from component struct fields.
    // This must be done before collector.into_definitions_and_unresolved() consumes the collector.
    let storage = generate_storage_schema(
        type_metadata.struct_name,
        type_metadata.struct_fields,
        &mut collector,
    )?;

    let (types, unresolved_types) = collector.into_definitions_and_unresolved();

    Ok(AbiGenerationOutput {
        methods,
        types,
        errors,
        events,
        storage,
        unresolved_types,
    })
}

/// Generate the self-storage schema from component struct fields.
///
/// Returns `None` if the struct has no fields (unit struct).
/// Returns `Some(AbiSelfStorageSchema)` with the struct name, storage key and field definitions.
fn generate_storage_schema(
    struct_name: &str,
    struct_fields: &[StructField],
    collector: &mut TypeCollector<'_>,
) -> Result<Option<AbiSelfStorageSchema>, Error> {
    if struct_fields.is_empty() {
        return Ok(None);
    }

    let mut abi_fields = Vec::with_capacity(struct_fields.len());
    for field in struct_fields {
        let field_type = collector.resolve_value_type(&field.ty)?;
        abi_fields.push(AbiStructField::new(
            field.name.to_string(),
            field_type,
            Vec::new(), // TODO(GVM-676): extract doc comments from struct fields if available
        ));
    }

    Ok(Some(AbiSelfStorageSchema::new(
        struct_name,
        GENIE_SELF_STORAGE_KEY,
        abi_fields,
    )))
}

/// Create ABI method for installation_request entry point
fn create_installation_request_abi_method(
    role_type: Option<&str>,
    return_type: Option<&str>,
    collector: &mut TypeCollector<'_>,
) -> Result<AbiMethod, Error> {
    // Use extracted types or fallback to generic names
    let role_type_str = role_type.unwrap_or(DEFAULT_ROLE_ABI_TYPE);
    let role_type_ast = parse_type_from_str(role_type_str, Span::call_site())?;
    let role_value = collector
        .resolve_method_value_type(&role_type_ast)
        .map_err(|err| type_error("installation_request.role", err))?;

    let returns = if let Some(return_type_str) = return_type {
        let return_type_ast = parse_type_from_str(return_type_str, Span::call_site())?;
        let return_value = collector
            .resolve_method_value_type(&return_type_ast)
            .map_err(|err| type_error("installation_request.return_value", err))?;
        vec![AbiParam::new("return", return_value)]
    } else {
        // Return empty returns when no concrete return type is provided
        Vec::new()
    };

    AbiMethod::builder()
        .name(INSTALLATION_REQUEST.into())
        .access_modifier(AccessModifier::RuntimeOnly)
        .params(vec![AbiParam::new("role", role_value)])
        .returns(returns)
        .is_async(true)
        .build()
        .map_err(|err| Error::new(Span::call_site(), err.to_string()))
}

/// Convert a FunctionInfo to an AbiMethod
fn function_info_to_abi_method(
    func: &FunctionInfo,
    kind: &str,
    collector: &mut TypeCollector<'_>,
) -> Result<AbiMethod, Error> {
    let params = extract_params(&func.inputs, &func.name.to_string(), collector)?;

    // Install/deploy methods are validated to return Result<Self>, but the wrapper
    // saves fields internally and returns () to the caller
    let is_install_or_deploy = kind == INSTALL || kind == DEPLOY;
    let returns = if is_install_or_deploy {
        Vec::new() // Equivalent to () return type
    } else {
        extract_return_type(
            &func.output,
            &func.name.to_string(),
            func.name.span(),
            collector,
        )?
    };

    let access_modifier = attribute_kind_to_access_modifier(kind, func.name.span())?;

    AbiMethod::builder()
        .name(func.name.to_string().into())
        .access_modifier(access_modifier)
        .params(params)
        .returns(returns)
        .is_async(func.is_async)
        .maybe_min_gas(func.min_gas.map(Into::into))
        .maybe_max_gas(func.max_gas.map(Into::into))
        .build()
        .map_err(|err| Error::new(func.name.span(), err.to_string()))
}

/// Extract parameters from function inputs
fn extract_params(
    inputs: &[FnArg],
    func_name: &str,
    collector: &mut TypeCollector<'_>,
) -> Result<Vec<AbiParam>, Error> {
    let mut params = Vec::new();
    for input in inputs {
        if let FnArg::Typed(PatType { pat, ty, .. }) = input {
            let name = if let syn::Pat::Ident(pat_ident) = pat.as_ref() {
                pat_ident.ident.to_string()
            } else {
                return Err(Error::new_spanned(
                    pat,
                    format!("{func_name} parameter must be an identifier"),
                ));
            };
            let value_type = collector
                .resolve_method_value_type(ty)
                .map_err(|err| type_error(func_name, err))?;
            params.push(AbiParam::new(name, value_type));
        }
    }
    Ok(params)
}

/// Extract return type, unwrapping Result<T> to get T and converting to Vec<AbiParam>.
pub(crate) fn extract_return_type(
    output: &ReturnType,
    func_name: &str,
    func_span: Span,
    collector: &mut TypeCollector<'_>,
) -> Result<Vec<AbiParam>, Error> {
    match output {
        ReturnType::Default => {
            // Default return (no arrow) is not allowed for contract methods
            Err(Error::new(
                func_span,
                "Contract methods must have an explicit return type: Result<T>",
            ))
        }
        ReturnType::Type(_, ty) => {
            // Unwrap Result<T> to get T
            let inner_type = unwrap_result_type(ty)?;

            // Check if the inner type is a tuple
            if let Type::Tuple(tuple) = inner_type {
                if tuple.elems.is_empty() {
                    // Unit type () -> empty vector
                    Ok(Vec::new())
                } else {
                    // Tuple -> multiple return params with indexed names
                    let mut returns = Vec::with_capacity(tuple.elems.len());
                    for (index, elem) in tuple.elems.iter().enumerate() {
                        let value_type = collector
                            .resolve_method_value_type(elem)
                            .map_err(|err| type_error(func_name, err))?;
                        returns.push(AbiParam::new(format!("return_{index}"), value_type));
                    }
                    Ok(returns)
                }
            } else {
                // Single type -> one return param
                let value_type = collector
                    .resolve_method_value_type(inner_type)
                    .map_err(|err| type_error(func_name, err))?;
                Ok(vec![AbiParam::new("return", value_type)])
            }
        }
    }
}
