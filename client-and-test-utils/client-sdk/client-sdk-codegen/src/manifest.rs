//! Manifest-driven expansions for client-sdk-macros.
//!
//! This module keeps the manifest parsing and validation logic separate from the ABI client
//! generator, to keep `generator.rs` focused and smaller.

use std::{
    collections::{HashMap, HashSet},
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

use crate::generator::{
    ModuleConfig, ProtocolModuleMeta, generate_contract_event_enum,
    generate_protocol_submodule_from_abi_path, require_empty_inline_module, resolve_manifest_path,
    sanitize_ident, too_many_args_attr,
};
use crate::type_conversion::value_type_to_tokens_with_local_prefix;
use crate::type_conversion::{ContractRefRegistry, SelfRefRegistry};
use gen_contract_metadata::abi::abi_v1::{AbiContract, AbiMethod};
use gen_contract_metadata::abi::abi_v1::{AbiMethodValueType, AbiParam};
use gen_contract_metadata::artifacts_manifest::{
    ARTIFACTS_MANIFEST_SCHEMA_VERSION, ContractArtifactsManifest,
};
use gen_contract_metadata::lifecycle::{DEPLOY_METHOD, INSTALL_METHOD};
use heck::ToSnakeCase;
use proc_macro2::{Span, TokenStream as TokenStream2};
use quote::{format_ident, quote};
use syn::Ident;
use syn::{LitStr, Result};

type ComponentClientSubmodules = (
    Vec<TokenStream2>,
    Vec<ProtocolModuleMeta>,
    usize,
    ContractRefRegistry,
    SelfRefRegistry,
);

/// Expand `#[generate_contract_client]` into a full protocol module.
///
/// The generated module contains:
/// - `ROLE_COUNT`: number of component-type modules in the manifest (historically called "roles")
/// - one `#[generate_component_client]` submodule per role/module
/// - manifest path constants (`MANIFEST_PATH`, `MANIFEST_PATH_ABS`)
/// - optional lifecycle helpers derived from ABI (`deploy_contract`, `install_*`)
///
/// # Example
///
/// ```ignore
/// use client_sdk_macros::generate_contract_client;
///
/// #[generate_contract_client("path/to/contract/artifacts/counter_modules.json")]
/// pub mod counter {}
/// ```
pub(crate) fn expand_generate_contract_client(
    manifest_path: LitStr,
    module: ModuleConfig,
    base_dir: &Path,
) -> Result<TokenStream2> {
    let existing_items = require_empty_inline_module("#[generate_contract_client]", &module)?;

    let attrs = module.attrs;
    let vis = module.vis;
    let module_ident = module.ident;
    let span = manifest_path.span();

    let manifest_path_on_disk = resolve_manifest_path(&manifest_path, base_dir)?;
    let manifest = read_and_parse_manifest(&manifest_path_on_disk, span)?;
    validate_manifest(&manifest, span)?;

    let (
        client_modules,
        module_metadata,
        role_count,
        protocol_contract_ref_registry,
        protocol_self_ref_registry,
    ) = generate_component_client_submodules(&manifest_path, &manifest, span, base_dir)?;

    // Generate contract ref modules at the contract level (outside role modules)
    let protocol_contract_ref_modules = protocol_contract_ref_registry.generate_modules();

    // Generate self-ref module at the contract level
    let self_ref_module = protocol_self_ref_registry.generate_module();

    let push_api = generate_push_api(&manifest_path);
    let lifecycle_api = generate_lifecycle_api(
        &module_metadata,
        span,
        &protocol_contract_ref_registry,
        &protocol_self_ref_registry,
    )?;

    // Generate contract-level unified Event enum
    let contract_event_enum = generate_contract_event_enum(&module_metadata);

    let expanded = quote! {
        #(#attrs)*
        #vis mod #module_ident {
            #existing_items

            /// Number of roles/modules in this protocol.
            pub const ROLE_COUNT: usize = #role_count;

            // Contract reference type modules at protocol level
            #(#protocol_contract_ref_modules)*

            // Self-reference type module at protocol level
            #self_ref_module

            #(#client_modules)*

            // Contract-level unified Event enum for decoding events from any component
            #contract_event_enum

            #push_api

            #lifecycle_api
        }
    };

    Ok(expanded)
}

/// Read and parse the artifacts manifest referenced by `#[generate_contract_client]`.
///
/// This runs at macro expansion time. Errors should be actionable (include concrete paths and
/// "help:" hints).
fn read_and_parse_manifest(path: &PathBuf, span: Span) -> Result<ContractArtifactsManifest> {
    let json = fs::read_to_string(path).map_err(|err| {
        let help = if err.kind() == ErrorKind::NotFound {
            "\nhelp: ensure the artifacts manifest exists.\n\
help: if this manifest is produced by cargo-genie, build the contracts to regenerate artifacts:\n\
help:   cargo genie build-all gen-framework\n\
help:   (install cargo-genie with: cargo install --path tools/cargo-genie)"
        } else {
            ""
        };
        syn::Error::new(
            span,
            format!(
                "failed to read artifacts manifest file `{}`: {err}{help}",
                path.display(),
            ),
        )
    })?;
    let manifest: ContractArtifactsManifest = serde_json::from_str(&json).map_err(|err| {
        syn::Error::new(
            span,
            format!(
                "failed to parse artifacts manifest JSON `{}`: {err}\nhelp: regenerate the manifest (e.g. via cargo-genie build) or fix the file contents",
                path.display(),
            ),
        )
    })?;
    Ok(manifest)
}

/// Validate basic manifest invariants before code generation.
///
/// Today this includes:
/// - expected `schema_version`
/// - at least one module
/// - contiguous `role_index` starting at 0
fn validate_manifest(manifest: &ContractArtifactsManifest, span: Span) -> Result<()> {
    if manifest.schema_version() != ARTIFACTS_MANIFEST_SCHEMA_VERSION {
        return Err(syn::Error::new(
            span,
            format!(
                "unsupported artifacts manifest schema_version `{}` (expected `{}`)",
                manifest.schema_version(),
                ARTIFACTS_MANIFEST_SCHEMA_VERSION
            ),
        ));
    }

    if manifest.modules().is_empty() {
        return Err(syn::Error::new(
            span,
            "artifacts manifest contains no modules",
        ));
    }

    // Validate role indices are contiguous starting at 0.
    let mut role_indices: Vec<u32> = manifest
        .modules()
        .iter()
        .map(|m| m.component_type_index())
        .collect();
    role_indices.sort();
    role_indices.dedup();
    let expected: Vec<u32> = (0..(role_indices.len() as u32)).collect();
    if role_indices != expected {
        return Err(syn::Error::new(
            span,
            format!(
                "artifacts manifest role_index values must be contiguous starting at 0; got {role_indices:?}"
            ),
        ));
    }

    Ok(())
}

/// Compute the directory containing the manifest path (relative to crate root).
fn manifest_rel_dir(manifest_path: &LitStr) -> PathBuf {
    let manifest_rel = PathBuf::from(manifest_path.value());
    manifest_rel.parent().map(PathBuf::from).unwrap_or_default()
}

/// Generate per-role client submodules and collect ABI metadata for lifecycle wrapper generation.
///
/// ABIs are read once and reused (no double read/parse) for both:
/// - generating the role submodule via `#[generate_component_client]`
/// - generating protocol-level helpers (`deploy_contract`, `install_*`)
///
/// Also collects contract reference types from all ABIs for protocol-level module generation.
fn generate_component_client_submodules(
    manifest_path: &LitStr,
    manifest: &ContractArtifactsManifest,
    span: Span,
    base_dir: &Path,
) -> Result<ComponentClientSubmodules> {
    use gen_contract_metadata::abi::abi_v1::AbiValueType;

    // Manifest paths are relative to the manifest file's directory (relative to crate root).
    let manifest_rel_dir = manifest_rel_dir(manifest_path);

    let mut taken = HashSet::new();
    let mut client_modules = Vec::new();
    let mut module_metadata = Vec::new();
    let mut protocol_contract_ref_registry = ContractRefRegistry::default();
    let mut protocol_self_ref_registry = SelfRefRegistry::default();

    for module_artifacts in manifest.modules() {
        let Some(abi_rel) = module_artifacts.abi_path() else {
            return Err(syn::Error::new(
                span,
                format!(
                    "module `{}` (component_type_index: {}) is missing required `abi_path` in artifacts manifest",
                    module_artifacts.name(),
                    module_artifacts.component_type_index()
                ),
            ));
        };

        let module_ident_str = sanitize_ident(module_artifacts.name(), "module", &mut taken);
        let submodule_ident = format_ident!("{module_ident_str}");

        let abi_rel_to_crate = manifest_rel_dir
            .join(abi_rel)
            .to_string_lossy()
            .into_owned();
        let abi_lit = LitStr::new(&abi_rel_to_crate, span);

        let (expanded_submodule, meta) = generate_protocol_submodule_from_abi_path(
            &abi_lit,
            module_artifacts.component_type_index(),
            &submodule_ident,
            base_dir,
        )?;

        // Collect contract ref types from this ABI for protocol-level generation
        for type_def in &meta.abi.types {
            if let AbiValueType::ContractRef(ref_def) = &type_def.def {
                if ref_def.is_self_ref() {
                    protocol_self_ref_registry.register(ref_def);
                } else {
                    protocol_contract_ref_registry.register(type_def.name.as_ref(), ref_def);
                }
            }
        }

        // Collect self-ref types from method parameters
        for method in &meta.abi.methods {
            for param in &method.params {
                protocol_self_ref_registry.collect_from_method_type(&param.r#type);
            }
            for ret in &method.returns {
                protocol_self_ref_registry.collect_from_method_type(&ret.r#type);
            }
        }

        client_modules.push(expanded_submodule);
        module_metadata.push(meta);
    }

    Ok((
        client_modules,
        module_metadata,
        manifest.modules().len(),
        protocol_contract_ref_registry,
        protocol_self_ref_registry,
    ))
}

/// Index ABI methods by name to simplify wrapper lookup.
fn index_methods(abi: &AbiContract) -> HashMap<&str, &AbiMethod> {
    abi.methods.iter().map(|m| (m.name.as_ref(), m)).collect()
}

/// Collect ABI-local type names (types + errors) so wrapper signatures can qualify names.
fn local_type_names(abi: &AbiContract) -> HashSet<String> {
    abi.types
        .iter()
        .chain(&abi.errors)
        .map(|t| t.name.to_string())
        .collect()
}

/// Argument with metadata about whether it's a contract ref or self-ref.
pub(crate) struct ArgumentWithRefInfo {
    pub(crate) ident: Ident,
    pub(crate) ty: TokenStream2,
    pub(crate) is_contract_ref: bool,
    pub(crate) is_self_ref: bool,
}

/// Generate arguments with proper resolution of contract ref types
/// to protocol-level wrapper types (e.g., `token_mock::Alpha`).
fn generate_arguments_with_contract_refs(
    fields: &[AbiParam],
    span: Span,
    method_name: &str,
    local_type_names: &HashSet<String>,
    module_prefix: &Ident,
    contract_ref_registry: &ContractRefRegistry,
    self_ref_registry: &SelfRefRegistry,
) -> Result<Vec<ArgumentWithRefInfo>> {
    let mut result = Vec::new();
    let mut used_argument_names = HashSet::new();

    for (idx, field) in fields.iter().enumerate() {
        let default_name = format!("arg_{idx}");
        let param_name = if field.name.as_ref().trim().is_empty() {
            default_name.clone()
        } else {
            field.name.to_string()
        };

        let ident = format_ident!(
            "{}",
            sanitize_ident(
                &param_name.to_snake_case(),
                &default_name,
                &mut used_argument_names
            )
        );

        let (ty, ref_kind) = convert_type_with_ref_info(
            &field.r#type,
            span,
            local_type_names,
            module_prefix,
            contract_ref_registry,
            self_ref_registry,
        ).map_err(|e| {
            syn::Error::new(
                span,
                format!(
                    "failed to convert type for parameter `{param_name}` on method `{method_name}`: {e}"
                ),
            )
        })?;

        result.push(ArgumentWithRefInfo {
            ident,
            ty,
            is_contract_ref: ref_kind.is_contract_ref(),
            is_self_ref: ref_kind.is_self_ref(),
        });
    }
    Ok(result)
}

/// Kind of reference type for an argument.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RefKind {
    /// Not a reference type (regular type).
    None,
    /// External contract reference (validated against known contract address).
    ContractRef,
    /// Self-reference (validated against runtime-provided contract).
    SelfRef,
}

impl RefKind {
    fn is_contract_ref(self) -> bool {
        matches!(self, RefKind::ContractRef)
    }

    fn is_self_ref(self) -> bool {
        matches!(self, RefKind::SelfRef)
    }
}

/// Convert an ABI method value type to tokens, resolving refs to protocol-level types.
/// Returns (tokens, ref_kind) to help with conversion when calling role module functions.
///
/// Uses the protocol-level resolver since this is called for generating protocol-level functions
/// (like deploy_contract) where ref modules are siblings, not parent modules.
fn convert_type_with_ref_info(
    ty: &AbiMethodValueType,
    span: Span,
    local_type_names: &HashSet<String>,
    module_prefix: &Ident,
    contract_ref_registry: &ContractRefRegistry,
    self_ref_registry: &SelfRefRegistry,
) -> Result<(TokenStream2, RefKind)> {
    // Try self-ref resolution first (paths like self_refs::Root)
    if let Some(tokens) = self_ref_registry.resolve_self_ref_type(ty) {
        return Ok((tokens, RefKind::SelfRef));
    }

    // Try contract ref resolution (paths like token_mock::Alpha)
    if let Some(tokens) = contract_ref_registry.resolve_contract_ref_type(ty) {
        return Ok((tokens, RefKind::ContractRef));
    }

    // Not a reference type - use qualified local type resolution
    let tokens = value_type_to_tokens_with_local_prefix(ty, local_type_names, module_prefix, span)?;
    Ok((tokens, RefKind::None))
}

/// Format arguments for signature and call, converting refs for the inner call.
fn format_abi_args_with_ref_conversion(
    args: &[ArgumentWithRefInfo],
) -> (Vec<TokenStream2>, Vec<TokenStream2>) {
    let signature: Vec<_> = args
        .iter()
        .map(|arg| {
            let ident = &arg.ident;
            let ty = &arg.ty;
            quote!(#ident: #ty)
        })
        .collect();

    // For the call, convert contract refs and self-refs to GvmComponentId using .into()
    let call_args: Vec<_> = args
        .iter()
        .map(|arg| {
            let ident = &arg.ident;
            if arg.is_contract_ref || arg.is_self_ref {
                quote!(#ident.into())
            } else {
                quote!(#ident)
            }
        })
        .collect();

    (signature, call_args)
}

/// Generate protocol lifecycle API: optional deploy + per-role install helpers.
fn generate_lifecycle_api(
    module_metadata: &[ProtocolModuleMeta],
    span: Span,
    contract_ref_registry: &ContractRefRegistry,
    self_ref_registry: &SelfRefRegistry,
) -> Result<TokenStream2> {
    let mut out = TokenStream2::new();

    if let Some(deploy_contract_fn) = generate_deploy_contract_api(
        module_metadata,
        span,
        contract_ref_registry,
        self_ref_registry,
    )? {
        out.extend(deploy_contract_fn);
    }

    let install_helpers = generate_install_helpers(
        module_metadata,
        span,
        contract_ref_registry,
        self_ref_registry,
    )?;
    out.extend(quote!(#(#install_helpers)*));
    Ok(out)
}

/// Generate the protocol-level `deploy_contract` helper when component type 0 includes a `deploy` method.
///
/// If the ABI does not include `deploy`, this returns `Ok(None)` and the helper is omitted.
fn generate_deploy_contract_api(
    module_metadata: &[ProtocolModuleMeta],
    span: Span,
    contract_ref_registry: &ContractRefRegistry,
    self_ref_registry: &SelfRefRegistry,
) -> Result<Option<TokenStream2>> {
    // Find root module (role_index 0).
    let Some(root) = module_metadata.iter().find(|m| m.role_index == 0) else {
        return Err(syn::Error::new(
            span,
            "artifacts manifest must contain a module with role_index 0",
        ));
    };

    // Root deploy wrapper is optional: some protocols are not deployable via entity-manager.
    let methods = index_methods(&root.abi);
    let Some(root_deploy) = methods.get(DEPLOY_METHOD).copied() else {
        return Ok(None);
    };

    let root_mod = &root.submodule_ident;
    let root_client = &root.client_struct_ident;

    let local = local_type_names(&root.abi);
    let deploy_args = generate_arguments_with_contract_refs(
        &root_deploy.params,
        span,
        DEPLOY_METHOD,
        &local,
        root_mod,
        contract_ref_registry,
        self_ref_registry,
    )?;
    let (signature, call_args) = format_abi_args_with_ref_conversion(&deploy_args);
    let allow_attr = too_many_args_attr(signature.len().saturating_add(2)); // +2: entity_manager, push_id

    Ok(Some(quote! {
        /// Deploy the protocol contract via the entity-manager and return a traced root client.
        ///
        /// # Arguments
        ///
        /// - `entity_id`: The deployer's entity ID.
        /// - `client`: The client-sdk client.
        /// - `push_id`: The push id of the uploaded code bundle.
        ///
        /// # Returns
        ///
        /// A [`TracedComponent`] containing the typed root client and the full activation trace.
        /// Use `.into_component()` to get just the client, or `.trace()` to access events.
        ///
        /// # Example
        ///
        /// ```ignore
        /// // After pushing the protocol code bundle:
        /// let deployed = my_protocol::deploy_contract(deployer_entity_id, &client, push_id /*, ...args */).await?;
        ///
        /// // Access deployment events if needed
        /// for info in deployed.trace() {
        ///     // process events...
        /// }
        ///
        /// // Get the root client for subsequent calls
        /// let root = deployed.into_component();
        /// let root_contract = root.gvm_contract();
        /// ```
        #allow_attr
        pub async fn deploy_contract<T: ::client_sdk::Transport>(
            entity_id: ::client_sdk::types::EntityId,
            client: &::client_sdk::Client<T>,
            push_id: ::client_sdk::types::GvmContractCodeId,
            #(#signature),*
        ) -> ::client_sdk::errors::Result<
            ::client_sdk::activation_result::TracedComponent<#root_mod::#root_client<T>>
        > {
            let entity_manager = ::client_sdk::EntityManagerClient::new_for_entity(entity_id, client.clone());
            let receipt = #root_mod::#root_client::<T>::deploy(
                entity_id,
                client,
                push_id,
                #(#call_args),*
            ).await?;

            ::client_sdk::entity_manager::traced_root_from_deploy_receipt(&entity_manager, receipt).await
        }
    }))
}

fn generate_install_helpers(
    module_metadata: &[ProtocolModuleMeta],
    span: Span,
    contract_ref_registry: &ContractRefRegistry,
    self_ref_registry: &SelfRefRegistry,
) -> Result<Vec<TokenStream2>> {
    let mut install_helpers = Vec::new();

    for meta in module_metadata.iter().filter(|m| m.role_index != 0) {
        let methods = index_methods(&meta.abi);
        let Some(install_method) = methods.get(INSTALL_METHOD).copied() else {
            continue;
        };

        // First param is the root-provided installation_request return value. Strip it.
        let install_params = install_method
            .params
            .split_first()
            .map(|(_, rest)| rest)
            .unwrap_or(&install_method.params);

        let local = local_type_names(&meta.abi);
        let install_args = generate_arguments_with_contract_refs(
            install_params,
            span,
            INSTALL_METHOD,
            &local,
            &meta.submodule_ident,
            contract_ref_registry,
            self_ref_registry,
        )?;
        let (signature, call_args) = format_abi_args_with_ref_conversion(&install_args);
        let allow_attr = too_many_args_attr(signature.len().saturating_add(2)); // +2: entity_manager, root

        let role_mod = &meta.submodule_ident;
        let role_client = &meta.client_struct_ident;
        let install_fn_ident = format_ident!("install_{role_mod}");

        install_helpers.push(quote! {
            #[doc = concat!(
                "Install role module `",
                stringify!(#role_mod),
                "` via the entity-manager and return a traced component."
            )]
            ///
            /// # Arguments
            ///
            /// - `entity_id`: The owner's entity ID.
            /// - `client`: The client-sdk client.
            /// - `root`: The deployed contract `GvmContract` (derived from `deploy_contract`'s return value).
            ///
            /// # Returns
            ///
            /// A [`TracedComponent`] containing the typed client and the full activation trace.
            /// Use `.into_component()` to get just the client, or `.trace()` to access events.
            ///
            /// # Example
            ///
            /// ```ignore
            /// // After deploying the contract:
            /// let deployed = my_protocol::deploy_contract(...).await?;
            /// let issuer_result = my_protocol::install_issuer(
            ///     owner_entity_id,
            ///     &client,
            ///     deployed.gvm_contract(),
            ///     /* ...args */
            /// ).await?;
            ///
            /// // Access installation events if needed
            /// for info in issuer_result.trace() {
            ///     // process events...
            /// }
            ///
            /// // Get the client for subsequent calls
            /// let issuer = issuer_result.into_component();
            /// ```
            #allow_attr
            pub async fn #install_fn_ident<T: ::client_sdk::Transport>(
                entity_id: ::client_sdk::types::EntityId,
                client: &::client_sdk::Client<T>,
                root: ::client_sdk::types::GvmContract,
                #(#signature),*
            ) -> ::client_sdk::errors::Result<
                ::client_sdk::activation_result::TracedComponent<#role_mod::#role_client<T>>
            > {
                let entity_manager = ::client_sdk::EntityManagerClient::new_for_entity(entity_id, client.clone());
                let receipt = #role_mod::#role_client::<T>::install(
                    entity_id,
                    client,
                    root,
                    #(#call_args),*
                ).await?;
                let (component_id, trace) = ::client_sdk::entity_manager::component_id_from_install_receipt(
                    &entity_manager,
                    root,
                    receipt,
                ).await?;
                Ok(::client_sdk::activation_result::TracedComponent::new(
                    client.at(component_id),
                    trace,
                ))
            }
        });
    }

    Ok(install_helpers)
}

fn generate_push_api(manifest_path: &LitStr) -> TokenStream2 {
    let manifest_path_rel = LitStr::new(&manifest_path.value(), Span::call_site());

    quote! {
        /// Artifacts manifest path (relative to this crate root).
        pub const MANIFEST_PATH: &str = #manifest_path_rel;

        /// Artifacts manifest path resolved relative to this crate root.
        ///
        /// This is equivalent to `PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(MANIFEST_PATH)`,
        /// but available as a pure `&'static str` for convenience.
        pub const MANIFEST_PATH_ABS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/", #manifest_path_rel);

        /// Push all protocol module artifacts via the entity-manager.
        ///
        /// This is a thin convenience wrapper around [`client_sdk::push_from_manifest_with_reader`]
        /// using this protocol's `MANIFEST_PATH_ABS`.
        ///
        /// # Arguments
        ///
        /// - `entity_id`: The pusher's entity ID.
        /// - `client`: The client-sdk client.
        /// - `read_file`: An async function to read file contents.
        pub async fn push_contract<T, ReadFile, ReadFut>(
            entity_id: ::client_sdk::types::EntityId,
            client: &::client_sdk::Client<T>,
            read_file: ReadFile,
        ) -> ::client_sdk::push::PushResult<::client_sdk::types::GvmContractCodeId>
        where
            T: ::client_sdk::Transport,
            ReadFile: Fn(::std::path::PathBuf) -> ReadFut,
            ReadFut: ::std::future::Future<Output = ::std::io::Result<::std::vec::Vec<u8>>>,
        {
            let entity_manager = ::client_sdk::EntityManagerClient::new_for_entity(entity_id, client.clone());
            ::client_sdk::push_from_manifest_with_reader(
                &entity_manager,
                ::std::path::Path::new(MANIFEST_PATH_ABS),
                read_file,
            )
            .await
        }
    }
}
