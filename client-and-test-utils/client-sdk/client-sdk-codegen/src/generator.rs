//! Shared code generation logic for the client SDK macro.
//!
//! This module contains the core logic that is shared between the proc-macro
//! and the snapshot regeneration binary.

use std::{
    collections::HashSet,
    fs, io,
    path::{Path, PathBuf},
};

use crate::type_conversion::{
    ContractRefRegistry, SelfRefRegistry, contract_ref_path_to_tokens, generate_error_definitions,
    generate_storage_struct, generate_type_definitions, value_type_to_tokens,
};
use bon::Builder;
use gen_contract_metadata::abi::abi_v1::{
    AbiContract, AbiMethod, AbiMethodValueType, AbiParam, AbiTypeDefinition, AbiValueType,
};
use gen_contract_metadata::access_modifiers::AccessModifier;
use gen_contract_metadata::lifecycle::{DEPLOY_METHOD, INSTALL_METHOD};
use heck::{ToSnakeCase, ToUpperCamelCase};
use proc_macro2::{Span, TokenStream as TokenStream2};
use quote::{ToTokens, format_ident, quote};
use syn::{
    Attribute, Ident, LitStr, Result, Token, Visibility,
    parse::{Parse, ParseStream},
};

/// Resolve a path literal relative to a given base directory.
///
/// This is the shared implementation used by both the proc-macro (with `CARGO_MANIFEST_DIR`)
/// and the CLI tool (with an explicit base directory).
pub(crate) fn resolve_path_relative_to_base(lit: &LitStr, base_dir: &Path) -> PathBuf {
    let mut path = base_dir.to_path_buf();
    path.push(lit.value());
    path
}

/// Resolve an ABI path literal relative to a base directory.
pub(crate) fn resolve_abi_path(lit: &LitStr, base_dir: &Path) -> PathBuf {
    resolve_path_relative_to_base(lit, base_dir)
}

/// Resolve a manifest path literal relative to a base directory.
pub(crate) fn resolve_manifest_path(lit: &LitStr, base_dir: &Path) -> PathBuf {
    resolve_path_relative_to_base(lit, base_dir)
}

/// Read and parse an ABI contract JSON file at macro expansion time.
///
/// This is shared by both `#[generate_component_client]` and `#[generate_contract_client]`.
/// Errors are emitted as `syn::Error` with actionable hints when the file is missing.
///
/// # Example
///
/// ```ignore
/// // Inside a proc-macro expansion.
/// let base_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
/// let abi: AbiContract = read_abi_contract(
///     &LitStr::new("contracts/counter.abi.json", Span::call_site()),
///     base_dir,
/// )?;
/// ```
pub(crate) fn read_abi_contract(abi_path: &LitStr, base_dir: &Path) -> Result<AbiContract> {
    let abi_path_on_disk = resolve_abi_path(abi_path, base_dir);
    let abi_json = fs::read_to_string(&abi_path_on_disk).map_err(|err| {
        let help = if err.kind() == io::ErrorKind::NotFound {
            "\nhelp: ensure the ABI JSON exists.\n\
help: if this ABI is produced by genie, build the contracts to regenerate ABIs:\n\
help:   gen genie build-all gen-framework"
        } else {
            ""
        };
        syn::Error::new(
            abi_path.span(),
            format!(
                "failed to read ABI file `{}`: {err}{help}",
                abi_path_on_disk.display(),
            ),
        )
    })?;
    let abi: AbiContract = serde_json::from_str(&abi_json).map_err(|err| {
        syn::Error::new(
            abi_path.span(),
            format!("failed to parse ABI JSON `{}`: {err}", abi_path.value()),
        )
    })?;
    Ok(abi)
}

pub(crate) fn require_empty_inline_module(
    macro_name: &str,
    module: &ModuleConfig,
) -> Result<TokenStream2> {
    match module.inline_body() {
        None => Err(syn::Error::new(
            module.ident.span(),
            format!(
                "{macro_name} requires an inline module with an empty body: `mod name {{}}`.\n\
\n\
Non-inline module declarations (`mod name;`) are intentionally not supported because rustc\n\
does not support applying proc macros to non-inline modules on stable Rust (E0658; see\n\
rust-lang/rust#54727)."
            ),
        )),
        Some(body) if !body.is_empty() => Err(syn::Error::new(
            module.ident.span(),
            format!("{macro_name} modules must have an empty body: `mod name {{}}`"),
        )),
        Some(body) => Ok(body.clone()),
    }
}

/// Validates an ABI method name before generating a client wrapper.
///
/// The SDK ultimately forwards ABI method names over RPC as the `"function"` field. If the ABI
/// contains malformed names (e.g. names with leading/trailing whitespace or embedded control
/// characters), code generation can succeed but the resulting client will fail at runtime in a way
/// that's difficult to diagnose.
///
/// This helper enforces basic hygiene constraints that are safe and unambiguous:
/// - Method name must not have **leading or trailing whitespace**.
/// - Method name must not contain **control characters** (including newlines and tabs).
/// - Method name must not contain a **NUL byte** (`\\0`).
fn validate_abi_method_name(name: &str, abi_span: Span) -> Result<()> {
    if name != name.trim() {
        return Err(syn::Error::new(
            abi_span,
            format!("ABI method name must not have leading or trailing whitespace: {name:?}"),
        ));
    }

    if name.contains('\0') {
        return Err(syn::Error::new(
            abi_span,
            format!("ABI method name must not contain NUL (\\0): {name:?}"),
        ));
    }

    if name.chars().any(char::is_control) {
        return Err(syn::Error::new(
            abi_span,
            format!("ABI method name must not contain control characters: {name:?}"),
        ));
    }

    Ok(())
}
/// Pre-parsed information about the module that `#[generate_component_client]` is attached to.
///
/// The proc-macro entry point only receives raw token streams, so we use this light-weight
/// representation (instead of `syn::ItemMod`) to capture exactly what we need:
/// - outer attributes that need to be preserved on the generated module
/// - the module's visibility and identifier
/// - whether the module had an inline body (which we reject early)
/// - the relevant spans for producing diagnostics
///
/// `ModuleConfig` keeps parsing costs low, avoids enabling `syn`'s heavy `"full"` feature, and
/// gives us deterministic spans for UI tests.
#[derive(Clone)]
pub struct ModuleConfig {
    pub attrs: Vec<Attribute>,
    pub vis: Visibility,
    pub ident: Ident,
    inline_body: Option<TokenStream2>,
}

impl ModuleConfig {
    pub fn inline_body(&self) -> Option<&TokenStream2> {
        self.inline_body.as_ref()
    }
}

impl Parse for ModuleConfig {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        let attrs = input.call(Attribute::parse_outer)?;
        let vis: Visibility = input.parse()?;
        let _mod_token: Token![mod] = input.parse()?;
        let ident: Ident = input.parse()?;

        if input.peek(Token![;]) {
            input.parse::<Token![;]>()?;
            Ok(Self {
                attrs,
                vis,
                ident,
                inline_body: None,
            })
        } else {
            let content;
            let _brace = syn::braced!(content in input);
            let body: TokenStream2 = content.parse()?;
            Ok(Self {
                attrs,
                vis,
                ident,
                inline_body: Some(body),
            })
        }
    }
}

#[derive(Builder)]
pub(crate) struct ExpandPayloadClientFromContractInput<'a> {
    abi: AbiContract,
    abi_source_label: &'a str,
    abi_dependency_rel_path: &'a LitStr,
    attrs: Vec<Attribute>,
    vis: Visibility,
    module_ident: Ident,
    existing_items: TokenStream2,
    abi_span: Span,
    has_parent_self_refs: bool,
}

pub(crate) fn expand_generate_payload_client_from_contract(
    input: ExpandPayloadClientFromContractInput<'_>,
) -> Result<TokenStream2> {
    let ExpandPayloadClientFromContractInput {
        abi,
        abi_source_label,
        abi_dependency_rel_path,
        attrs,
        vis,
        module_ident,
        existing_items,
        abi_span,
        has_parent_self_refs,
    } = input;

    let struct_name = derive_struct_name(&abi, &module_ident);
    let struct_ident = format_ident!("{struct_name}");
    let doc_comment = format!(
        "Typed payload client for the `{}`::`{}` module.",
        abi.contract_name, abi.module_name
    );
    let abi_source_comment = format!("Generated from ABI file `{abi_source_label}`.");

    let mut contract_ref_registry = ContractRefRegistry::default();
    let mut self_ref_registry = SelfRefRegistry::default();

    for type_def in &abi.types {
        if let AbiValueType::ContractRef(ref_def) = &type_def.def {
            if ref_def.is_self_ref() {
                if has_parent_self_refs {
                    self_ref_registry.register(ref_def);
                }
            } else {
                contract_ref_registry.register(type_def.name.as_ref(), ref_def);
            }
        }
    }

    if has_parent_self_refs {
        for method in &abi.methods {
            for param in &method.params {
                self_ref_registry.collect_from_method_type(&param.r#type);
            }
            for ret in &method.returns {
                self_ref_registry.collect_from_method_type(&ret.r#type);
            }
        }
    }

    let (type_definitions, _) = generate_type_definitions(&abi.types, abi_span)?;
    let (event_definitions, _) = generate_type_definitions(&abi.events, abi_span)?;
    let error_definitions =
        generate_error_definitions(&abi.errors, abi_span, &contract_ref_registry)?;
    let events_enum = generate_events_enum(&abi.events, abi.component_type_index.get());
    let storage_struct = if let Some(storage) = &abi.storage {
        generate_storage_struct(storage, abi_span, &contract_ref_registry)?
    } else {
        None
    };
    let function_impls =
        generate_payload_functions(&abi, abi_span, &contract_ref_registry, &self_ref_registry)?;
    let contract_ref_modules = contract_ref_registry.source_module_idents();
    let self_refs_reexport = if has_parent_self_refs && !self_ref_registry.is_empty() {
        quote!(
            pub use super::self_refs;
        )
    } else {
        quote!()
    };

    let expanded = quote! {
        #(#attrs)*
        #vis mod #module_ident {
            #existing_items

            #(pub use super::#contract_ref_modules;)*
            #self_refs_reexport

            #[doc = #abi_source_comment]
            #[doc(hidden)]
            const __GEN_CLIENT_SDK_ABI_DEP_TRACKER: &str =
                include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/", #abi_dependency_rel_path));

            #(#type_definitions)*

            pub mod events {
                use super::*;
                #(#event_definitions)*
                #events_enum
            }

            pub mod errors {
                use super::*;
                #(#error_definitions)*
            }

            #storage_struct

            #[derive(Clone, Debug)]
            #[doc = #doc_comment]
            pub struct #struct_ident {
                component_id: ::client_sdk::types::GvmComponentId,
            }

            impl #struct_ident {
                pub fn at(component_id: ::client_sdk::types::GvmComponentId) -> Self {
                    Self { component_id }
                }

                pub fn new(component_id: ::client_sdk::types::GvmComponentId) -> Self {
                    Self::at(component_id)
                }

                pub fn component_id(&self) -> &::client_sdk::types::GvmComponentId {
                    &self.component_id
                }

                pub fn gvm_contract(&self) -> ::client_sdk::types::GvmContract {
                    self.component_id.to_gvm_contract()
                }

                #(#function_impls)*
            }

            impl ::client_sdk::payload::FromComponentId for #struct_ident {
                fn at(component_id: ::client_sdk::types::GvmComponentId) -> Self {
                    Self { component_id }
                }

                fn component_id(&self) -> &::client_sdk::types::GvmComponentId {
                    &self.component_id
                }
            }
        }
    };

    Ok(expanded)
}

pub(crate) fn expand_generate_payload_client_from_abi_path(
    abi_path: &LitStr,
    module: ModuleConfig,
    has_parent_self_refs: bool,
    base_dir: &Path,
) -> Result<(TokenStream2, AbiContract)> {
    let existing_items = require_empty_inline_module("#[generate_contract_client]", &module)?;
    let attrs = module.attrs;
    let vis = module.vis;
    let module_ident = module.ident;

    let abi = read_abi_contract(abi_path, base_dir)?;
    let expanded = expand_generate_payload_client_from_contract(
        ExpandPayloadClientFromContractInput::builder()
            .abi(abi.clone())
            .abi_source_label(&abi_path.value())
            .abi_dependency_rel_path(abi_path)
            .attrs(attrs)
            .vis(vis)
            .module_ident(module_ident)
            .existing_items(existing_items)
            .abi_span(abi_path.span())
            .has_parent_self_refs(has_parent_self_refs)
            .build(),
    )?;
    Ok((expanded, abi))
}

/// Per-role/module metadata needed by `#[generate_contract_client]`.
///
/// This is *not* part of the `#[generate_component_client]` public surface. It's internal plumbing used to
/// generate protocol-level helpers (`deploy_contract`, `install_*`) that live outside the per-role
/// ABI submodules.
pub(crate) struct ProtocolModuleMeta {
    /// Role index from the artifacts manifest (`role_index`).
    pub(crate) role_index: u32,
    /// The generated submodule ident (e.g. `root`, `issuer`).
    pub(crate) submodule_ident: Ident,
    /// The typed client struct ident inside the submodule (e.g. `FungibleTokenRoot`).
    pub(crate) client_struct_ident: Ident,
    /// Parsed ABI contract metadata for this role/module.
    pub(crate) abi: AbiContract,
}

pub(crate) fn generate_protocol_payload_submodule_from_abi_path(
    abi_path: &LitStr,
    role_index: u32,
    submodule_ident: &Ident,
    base_dir: &Path,
) -> Result<(TokenStream2, ProtocolModuleMeta)> {
    let submodule_cfg: ModuleConfig = syn::parse2(quote!(pub mod #submodule_ident {}))?;
    let (expanded_submodule, abi) =
        expand_generate_payload_client_from_abi_path(abi_path, submodule_cfg, true, base_dir)?;

    let struct_name = derive_struct_name(&abi, submodule_ident);
    let client_struct_ident = format_ident!("{struct_name}");

    Ok((
        expanded_submodule,
        ProtocolModuleMeta {
            role_index,
            submodule_ident: submodule_ident.clone(),
            client_struct_ident,
            abi,
        },
    ))
}

/// Expand a generate_component_client macro invocation.
pub fn expand_generate_component_client(
    abi_path: LitStr,
    module: ModuleConfig,
    base_dir: &Path,
) -> Result<TokenStream2> {
    let existing_items = require_empty_inline_module("#[generate_component_client]", &module)?;
    let attrs = module.attrs;
    let vis = module.vis;
    let module_ident = module.ident;
    let abi = read_abi_contract(&abi_path, base_dir)?;

    expand_generate_payload_client_from_contract(
        ExpandPayloadClientFromContractInput::builder()
            .abi(abi)
            .abi_source_label(&abi_path.value())
            .abi_dependency_rel_path(&abi_path)
            .attrs(attrs)
            .vis(vis)
            .module_ident(module_ident)
            .existing_items(existing_items)
            .abi_span(abi_path.span())
            .has_parent_self_refs(false)
            .build(),
    )
}

/// Expand a generate_builtin_client macro invocation.
///
/// Unlike `expand_generate_component_client`, this allows additional items in the module body
/// which are preserved after the generated code. This is useful for builtin components that
/// need custom constructors or helper methods.
pub fn expand_generate_builtin_client(
    abi_path: LitStr,
    module: ModuleConfig,
    base_dir: &Path,
) -> Result<TokenStream2> {
    let existing_items = module.inline_body().cloned().ok_or_else(|| {
        syn::Error::new(
            module.ident.span(),
            "#[generate_builtin_client] requires an inline module body",
        )
    })?;
    let attrs = module.attrs;
    let vis = module.vis;
    let module_ident = module.ident;
    let abi = read_abi_contract(&abi_path, base_dir)?;

    expand_generate_payload_client_from_contract(
        ExpandPayloadClientFromContractInput::builder()
            .abi(abi)
            .abi_source_label(&abi_path.value())
            .abi_dependency_rel_path(&abi_path)
            .attrs(attrs)
            .vis(vis)
            .module_ident(module_ident)
            .existing_items(existing_items)
            .abi_span(abi_path.span())
            .has_parent_self_refs(false)
            .build(),
    )
}

/// Expand a generate_contract_client macro invocation.
pub fn expand_generate_contract_client(
    manifest_path: LitStr,
    module: ModuleConfig,
    base_dir: &Path,
) -> Result<TokenStream2> {
    crate::manifest::expand_generate_contract_client(manifest_path, module, base_dir)
}

pub fn derive_struct_name(abi: &AbiContract, module_ident: &Ident) -> String {
    let contract_name = abi.contract_name.as_ref().trim();
    let module_name = abi.module_name.as_ref().trim();

    // For generated clients, the role/module nesting already provides the protocol hierarchy.
    // Keeping the client struct name to just the ABI `module_name` (when present) avoids
    // overly verbose names like `MyContractCounter` in paths like `my_contract::counter::...`.
    let base = if !module_name.is_empty() {
        module_name.to_string()
    } else if !contract_name.is_empty() {
        contract_name.to_string()
    } else {
        module_ident.to_string()
    };
    base.to_upper_camel_case()
}

pub fn generate_payload_functions(
    abi: &AbiContract,
    abi_span: Span,
    contract_ref_registry: &ContractRefRegistry,
    self_ref_registry: &SelfRefRegistry,
) -> Result<Vec<TokenStream2>> {
    let mut funcs = Vec::new();
    let mut used_method_names = HashSet::new();
    for func in &abi.methods {
        if is_runtime_only_method(func) {
            if let Some(kind) = account_lifecycle_kind(abi, func) {
                funcs.push(generate_payload_account_lifecycle_function(
                    abi,
                    func,
                    kind,
                    &mut used_method_names,
                    abi_span,
                    contract_ref_registry,
                    self_ref_registry,
                )?);
            }
            continue;
        }

        funcs.push(generate_payload_function(
            func,
            &mut used_method_names,
            abi_span,
            contract_ref_registry,
            self_ref_registry,
        )?);
    }
    Ok(funcs)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AccountLifecycleKind {
    Deploy,
    Install,
}

fn account_lifecycle_kind(abi: &AbiContract, method: &AbiMethod) -> Option<AccountLifecycleKind> {
    if !is_runtime_only_method(method) {
        return None;
    }

    if abi.component_type_index.get() == 0 {
        return (method.name.as_ref() == DEPLOY_METHOD).then_some(AccountLifecycleKind::Deploy);
    }

    (method.name.as_ref() == INSTALL_METHOD).then_some(AccountLifecycleKind::Install)
}

fn generate_payload_account_lifecycle_function(
    abi: &AbiContract,
    func: &AbiMethod,
    kind: AccountLifecycleKind,
    used_method_names: &mut HashSet<String>,
    abi_span: Span,
    contract_ref_registry: &ContractRefRegistry,
    self_ref_registry: &SelfRefRegistry,
) -> Result<TokenStream2> {
    validate_abi_method_name(func.name.as_ref(), abi_span)?;

    let method_name_str = sanitize_ident(&func.name.to_snake_case(), "method", used_method_names);
    let method_name = format_ident!("{method_name_str}");
    let lifecycle_params = match kind {
        AccountLifecycleKind::Install => {
            if func.params.is_empty() {
                &[]
            } else {
                strip_installation_return_value_param(&func.params)
            }
        }
        AccountLifecycleKind::Deploy => func.params.as_slice(),
    };

    let args = generate_arguments_with_registry(
        lifecycle_params,
        abi_span,
        func.name.as_ref(),
        contract_ref_registry,
        self_ref_registry,
    )?;
    let (signature, idents) = format_abi_args(&args);
    let args_tuple_value = make_tuple(&idents);
    let component_type_index_value = abi.component_type_index.get();
    let allow_attr = too_many_args_attr(signature.len().saturating_add(2));
    let doc = format!(
        "Lifecycle function `{}` (runtime-only). This entry point is executed via the account.",
        func.name.as_ref()
    );

    let (signature_prefix, args_expr, return_ty, function_name, wrapper_expr) = match kind {
        AccountLifecycleKind::Deploy => (
            quote!(
                account: ::client_sdk::types::GvmAccount,
                contract_code_id: ::client_sdk::types::GvmContractCodeId
            ),
            quote! {
                let deploy_input = ::client_sdk::payload::encode_args(&#args_tuple_value)?;
                ::client_sdk::payload::encode_args(&(
                    contract_code_id,
                    None::<::client_sdk::types::DefaultGvmOrigin>,
                    deploy_input,
                    ::client_sdk::types::ContractVersion::LATEST,
                ))?
            },
            quote!(::client_sdk::payload::DeployPayload<Self>),
            quote!(::client_sdk::ecalls::types::ACCOUNT_DEPLOY_FUNC),
            quote!(::client_sdk::payload::DeployPayload::new(
                activation,
                account.entity_id()
            )),
        ),
        AccountLifecycleKind::Install => (
            quote!(
                account: ::client_sdk::types::GvmAccount,
                root: ::client_sdk::types::GvmContract
            ),
            quote! {
                let extra_install_params = ::client_sdk::payload::encode_args(&#args_tuple_value)?;
                let component_type_index =
                    ::client_sdk::types::ComponentTypeIndex::new(#component_type_index_value);
                ::client_sdk::payload::encode_args(&(
                    root,
                    component_type_index,
                    None::<::client_sdk::types::DefaultGvmOrigin>,
                    extra_install_params,
                ))?
            },
            quote!(::client_sdk::payload::InstallPayload<Self>),
            quote!(::client_sdk::ecalls::types::ACCOUNT_INSTALL_FUNC),
            quote!(::client_sdk::payload::InstallPayload::new(
                activation,
                account.entity_id(),
                root
            )),
        ),
    };

    Ok(quote! {
        #[doc = #doc]
        #allow_attr
        pub fn #method_name(
            #signature_prefix
            #(, #signature)*
        ) -> ::client_sdk::errors::Result<#return_ty> {
            let args_bytes = { #args_expr };
            let activation = ::client_sdk::payload::build_activation_payload(
                ::client_sdk::types::GvmComponentId::account_for(account.entity_id()),
                #function_name,
                args_bytes,
            )?;
            Ok(#wrapper_expr)
        }
    })
}

/// For role lifecycle `install`, the first ABI parameter is always the root-provided
/// installation_request return value (the `T` in `Result<T>`).
///
/// End users never supply that value when installing via account; they only supply the
/// remaining (optional) install parameters, which are Borsh-encoded into `extra_install_params`.
fn strip_installation_return_value_param(params: &[AbiParam]) -> &[AbiParam] {
    params.split_first().map(|(_, rest)| rest).unwrap_or(params)
}

pub fn generate_payload_function(
    func: &AbiMethod,
    used_method_names: &mut HashSet<String>,
    abi_span: Span,
    contract_ref_registry: &ContractRefRegistry,
    self_ref_registry: &SelfRefRegistry,
) -> Result<TokenStream2> {
    if func.name.as_ref().trim().is_empty() {
        return Err(syn::Error::new(
            abi_span,
            "ABI method is missing a name; ensure the ABI JSON is valid",
        ));
    }

    validate_abi_method_name(func.name.as_ref(), abi_span)?;

    let method_name_str = sanitize_ident(&func.name.to_snake_case(), "method", used_method_names);
    let method_name = format_ident!("{method_name_str}");
    let args = generate_arguments_with_registry(
        &func.params,
        abi_span,
        func.name.as_ref(),
        contract_ref_registry,
        self_ref_registry,
    )?;
    let arg_types: Vec<_> = args.iter().map(|arg| arg.ty.clone()).collect();
    let args_tuple_ty = make_tuple(&arg_types);
    let (mut signature, idents) = format_abi_args(&args);
    let args_tuple_value = make_tuple(&idents);
    let method_literal = func.name.as_ref();
    let is_view = is_view_method(func);
    let doc_prefix = if is_view { "View" } else { "Call" };
    let payload_result_ty = generate_return_type_with_registry(
        &func.returns,
        abi_span,
        method_literal,
        contract_ref_registry,
        self_ref_registry,
    )?;

    let (return_ty, payload_expr, param_count) = if is_view {
        signature.insert(0, quote!(caller: ::client_sdk::types::GvmAccount));
        (
            quote!(::client_sdk::payload::TypedViewPayload<#payload_result_ty>),
            quote! {
                let args_bytes = ::client_sdk::payload::encode_args::<#args_tuple_ty>(&#args_tuple_value)?;
                let payload = ::client_sdk::payload::build_view_payload(
                    self.component_id,
                    #method_literal,
                    args_bytes,
                    caller,
                )?;
                ::client_sdk::payload::TypedViewPayload::new(payload)
            },
            signature.len().saturating_add(1),
        )
    } else {
        (
            quote!(::client_sdk::payload::TypedActivationPayload<#payload_result_ty>),
            quote! {
                let args_bytes = ::client_sdk::payload::encode_args::<#args_tuple_ty>(&#args_tuple_value)?;
                let payload = ::client_sdk::payload::build_activation_payload(
                    self.component_id,
                    #method_literal,
                    args_bytes,
                )?;
                ::client_sdk::payload::TypedActivationPayload::new(payload)
            },
            signature.len().saturating_add(1),
        )
    };
    let allow_attr = too_many_args_attr(param_count);
    let doc = format!("{doc_prefix} function `{method_literal}`.");

    Ok(quote! {
        #[doc = #doc]
        #allow_attr
        pub fn #method_name(
            &self
            #(, #signature)*
        ) -> ::client_sdk::errors::Result<#return_ty> {
            let payload = { #payload_expr };
            Ok(payload)
        }
    })
}

pub struct Argument {
    pub ident: Ident,
    pub ty: TokenStream2,
}

/// Format ABI arguments into signature tokens and identifier list.
///
/// # Returns
///
/// `(signature, idents)` where:
/// - `signature`: Function parameter tokens (`ident: Type`)
/// - `idents`: Just the identifiers for forwarding to inner call
pub(crate) fn format_abi_args(args: &[Argument]) -> (Vec<TokenStream2>, Vec<Ident>) {
    let signature = args
        .iter()
        .map(|arg| {
            let ident = &arg.ident;
            let ty = &arg.ty;
            quote!(#ident: #ty)
        })
        .collect();
    let idents = args.iter().map(|arg| arg.ident.clone()).collect();
    (signature, idents)
}

/// Returns `#[expect(clippy::too_many_arguments)]` if total params > 7, empty otherwise.
pub(crate) fn too_many_args_attr(total_param_count: usize) -> TokenStream2 {
    if total_param_count > 7 {
        quote!(#[expect(
            clippy::too_many_arguments,
            reason = "generated ABI clients mirror contract method signatures"
        )])
    } else {
        quote!()
    }
}

/// Processes ABI parameter declarations by producing sanitized Rust identifiers and parsed Rust types for each parameter.
///
/// This function receives a list of ABI parameters for a method and:
/// - Assigns each parameter a unique, snake_case Rust identifier. If the original parameter name is empty or whitespace,
///   a default like `arg_0`, `arg_1`, etc. is used. Collisions are avoided by tracking already-used names.
/// - Verifies each parameter has a valid type; otherwise, an error is returned with an informative message.
/// - Converts each ABI type tree into Rust type tokens suitable for use in method signatures.
/// - Returns a vector of [`Argument`]s, where each `Argument` contains the identifier and type for use in generated function signatures or calls.
///
/// # Errors
///
/// Returns an error if:
/// - Any parameter has an invalid or unknown type.
/// - Any type cannot be converted into valid Rust syntax.
///
/// # Arguments
///
/// * `fields` - The list of ABI parameters to convert.
/// * `abi_span` - The proc-macro span for error reporting.
/// * `method_name` - The name of the method (for diagnostics).
pub fn generate_arguments(
    fields: &[AbiParam],
    abi_span: Span,
    method_name: &str,
) -> Result<Vec<Argument>> {
    generate_arguments_impl(fields, abi_span, method_name, |ty| {
        value_type_to_tokens(ty, abi_span)
    })
}

/// Like [`generate_arguments`], but uses registries to generate type-safe wrapper types.
///
/// When a parameter is a `ContractRef` or `SelfRef` type, this generates the corresponding
/// wrapper type from the source module (e.g., `token_mock::Alpha` or `self_refs::Root`).
fn generate_arguments_with_registry(
    fields: &[AbiParam],
    abi_span: Span,
    method_name: &str,
    contract_ref_registry: &ContractRefRegistry,
    self_ref_registry: &SelfRefRegistry,
) -> Result<Vec<Argument>> {
    generate_arguments_impl(fields, abi_span, method_name, |ty| {
        type_to_tokens_with_registries(ty, abi_span, contract_ref_registry, self_ref_registry)
    })
}

/// Resolves an ABI type to tokens, using wrapper types for refs when registries are populated.
fn type_to_tokens_with_registries(
    ty: &AbiMethodValueType,
    abi_span: Span,
    contract_ref_registry: &ContractRefRegistry,
    self_ref_registry: &SelfRefRegistry,
) -> Result<TokenStream2> {
    // Check if this is a ContractRef type
    if let AbiMethodValueType::ContractRef(def) = ty {
        if def.is_self_ref() {
            // Try self-ref resolution (uses self_refs module at protocol level)
            if !self_ref_registry.is_empty()
                && let Some(tokens) = self_ref_registry.resolve_self_ref_type(ty)
            {
                return Ok(tokens);
            }
        } else {
            // Try contract ref resolution (uses source contract module at protocol level)
            if !contract_ref_registry.is_empty()
                && let Some(tokens) = contract_ref_registry.resolve_contract_ref_type(ty)
            {
                return Ok(tokens);
            }
        }
        // ContractRef type but empty registry - fall back to GvmComponentId
        return Ok(quote!(::client_sdk::types::GvmComponentId));
    }

    // Check if this is a Named type that references a self_refs type.
    // In standalone mode (empty self_ref_registry), we need to fall back to GvmComponentId
    // because there's no self_refs module available.
    if let AbiMethodValueType::Named(name) = ty
        && name.as_ref().starts_with("self_refs::")
    {
        if self_ref_registry.is_empty() {
            // Standalone mode - no self_refs module, fall back to GvmComponentId
            return Ok(quote!(::client_sdk::types::GvmComponentId));
        }
        // Manifest mode - use the self_refs path
        return Ok(contract_ref_path_to_tokens(name.as_ref(), false));
    }

    // Check if this is a Named type that references a contract ref type.
    // Method parameters reference contract refs via Named types (e.g., "Alpha",
    // "alpha::Holder") rather than ContractRef variants. The registry resolves
    // these to fully-qualified paths like `token_mock::Alpha`.
    if !contract_ref_registry.is_empty()
        && let Some(tokens) = contract_ref_registry.resolve_contract_ref_type(ty)
    {
        return Ok(tokens);
    }

    // Default conversion
    value_type_to_tokens(ty, abi_span)
}

fn generate_arguments_impl<TypeToTokens>(
    fields: &[AbiParam],
    abi_span: Span,
    method_name: &str,
    mut type_to_tokens: TypeToTokens,
) -> Result<Vec<Argument>>
where
    TypeToTokens: FnMut(&AbiMethodValueType) -> Result<TokenStream2>,
{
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
        let ty = type_to_tokens(&field.r#type).map_err(|e| {
            syn::Error::new(
                abi_span,
                format!(
                    "failed to convert type for parameter `{param_name}` on method `{method_name}`: {e}"
                ),
            )
        })?;
        result.push(Argument { ident, ty });
    }
    Ok(result)
}

/// Infers the corresponding Rust return type token stream for the given ABI method return signature.
///
/// This function takes an array of [`AbiParam`] representing the return types declared by a contract method,
/// and converts it to the appropriate Rust type, suitable for placing in the return position
/// of the generated client method. The mapping is as follows:
///
/// - If there are **zero** return values, it generates the unit type `()` in Rust.
/// - If there is **one** return type, it parses and returns that type directly (e.g. `u64`).
/// - If there are **multiple** return values, the return type is a tuple of the parsed types
///   (e.g. `(u64, bool)` or `(u64, bool, String)`).
///
/// # Behavior and validation
/// - Converts each return type from the ABI format to Rust tokens.
/// - Ensures the returned type tokens are ready to be inserted into the generated source code.
///
/// # Arguments
/// - `returns`: The ABI's return parameter declarations.
/// - `abi_span`: The source span for diagnostics in macro errors.
/// - `method_name`: Name of the ABI method for context in error messages.
///
/// # Returns
/// - On success: Rust type as a `TokenStream2` suitable for use in function signature codegen.
/// - On failure: A [`syn::Error`] describing the validation or conversion issue.
pub fn generate_return_type(
    returns: &[AbiParam],
    abi_span: Span,
    method_name: &str,
) -> Result<TokenStream2> {
    generate_return_type_impl(returns, abi_span, method_name, |ty| {
        value_type_to_tokens(ty, abi_span)
    })
}

fn generate_return_type_with_registry(
    returns: &[AbiParam],
    abi_span: Span,
    method_name: &str,
    contract_ref_registry: &ContractRefRegistry,
    self_ref_registry: &SelfRefRegistry,
) -> Result<TokenStream2> {
    generate_return_type_impl(returns, abi_span, method_name, |ty| {
        type_to_tokens_with_registries(ty, abi_span, contract_ref_registry, self_ref_registry)
    })
}

fn generate_return_type_impl<TypeToTokens>(
    returns: &[AbiParam],
    abi_span: Span,
    method_name: &str,
    mut type_to_tokens: TypeToTokens,
) -> Result<TokenStream2>
where
    TypeToTokens: FnMut(&AbiMethodValueType) -> Result<TokenStream2>,
{
    match returns.len() {
        0 => Ok(quote!(())),
        1 => type_to_tokens(&returns[0].r#type).map_err(|e| {
            syn::Error::new(
                abi_span,
                format!("failed to convert return type for method `{method_name}`: {e}"),
            )
        }),
        _ => {
            let parsed = returns
                .iter()
                .map(|param| {
                    type_to_tokens(&param.r#type).map_err(|e| {
                        syn::Error::new(
                            abi_span,
                            format!(
                                "failed to convert return type for method `{method_name}`: {e}"
                            ),
                        )
                    })
                })
                .collect::<Result<Vec<_>>>()?;
            Ok(make_tuple(&parsed))
        }
    }
}

pub fn make_tuple<T: ToTokens>(items: &[T]) -> TokenStream2 {
    match items.len() {
        0 => quote!(()),
        1 => {
            let item = &items[0];
            quote!((#item,))
        }
        _ => quote!((#(#items),*)),
    }
}

/// Normalizes an arbitrary string into a valid, unique Rust identifier using a fallback when needed.
pub fn sanitize_ident(name: &str, fallback: &str, taken: &mut HashSet<String>) -> String {
    let base = if name.trim().is_empty() {
        fallback
    } else {
        name
    };

    let mut ident = base.replace(|c: char| !(c.is_alphanumeric() || c == '_'), "_");

    if ident
        .chars()
        .next()
        .map(|c| c.is_ascii_digit())
        .unwrap_or(false)
    {
        ident = format!("_{ident}");
    }

    ident = if ident.trim().is_empty() {
        fallback.to_string()
    } else {
        ident
    };

    let mut candidate = ident.clone();
    while syn::parse_str::<Ident>(&candidate).is_err() {
        candidate.push('_');
    }

    if !taken.contains(&candidate) {
        taken.insert(candidate.clone());
        return candidate;
    }

    let mut counter = 1usize;
    loop {
        let numbered = format!("{candidate}_{counter}");
        if syn::parse_str::<Ident>(&numbered).is_ok() && !taken.contains(&numbered) {
            taken.insert(numbered.clone());
            break numbered;
        }
        counter = counter.saturating_add(1);
    }
}

pub fn is_view_method(method: &AbiMethod) -> bool {
    matches!(method.access_modifier, AccessModifier::View)
}

/// Generates an aggregated events enum for all events in the ABI.
///
/// This generates:
/// - An `Events` enum with one variant per event type (inside an `events` module)
/// - A `decode` method that deserializes event bytes based on event name
/// - An `event_name` method that returns the event name as a static string
///
/// # Arguments
///
/// * `events` - The list of event type definitions from the ABI
/// * `abi_span` - The proc-macro span for error reporting
///
/// # Returns
///
/// A token stream containing the enum definition and its implementations.
/// Returns an empty token stream if there are no events.
pub(crate) fn generate_events_enum(
    events: &[AbiTypeDefinition],
    component_type_index: u32,
) -> TokenStream2 {
    if events.is_empty() {
        return quote!();
    }

    let mut variant_names = Vec::new();
    let mut variant_idents = Vec::new();
    let mut decode_arms = Vec::new();
    let mut event_name_arms = Vec::new();

    for event in events {
        let name_str = event.name.as_ref();
        let variant_ident = format_ident!("{}", name_str.to_upper_camel_case());
        let event_type_ident = format_ident!("{}", name_str);

        variant_names.push(name_str.to_string());
        variant_idents.push(variant_ident.clone());

        // Generate decode match arm
        decode_arms.push(quote! {
            #name_str => {
                let event: #event_type_ident = ::borsh::from_slice(bytes)
                    .map_err(|e| ::client_sdk::events::EventDecodeError::Deserialize(e.to_string()))?;
                Ok(Self::#variant_ident(event))
            }
        });

        // Generate event_name match arm
        event_name_arms.push(quote! {
            Self::#variant_ident(_) => #name_str
        });
    }

    // Generate the enum variants
    let enum_variants: Vec<TokenStream2> = variant_idents
        .iter()
        .zip(events.iter())
        .map(|(variant_ident, event)| {
            let event_type_ident = format_ident!("{}", event.name.as_ref());
            quote! {
                #variant_ident(#event_type_ident)
            }
        })
        .collect();

    // Collect event names as an array for the EVENTS constant
    let event_count = events.len();

    quote! {
        /// Aggregated enum of all events emitted by this component.
        ///
        /// This enum allows type-safe deserialization of events by event name.
        /// Use `Events::decode(event_name, bytes)` to deserialize an event.
        #[derive(Debug, Clone, PartialEq, Eq, ::serde::Serialize, ::serde::Deserialize)]
        pub enum Events {
            #(#enum_variants),*
        }

        impl Events {
            /// The component type index for this component.
            ///
            /// This index uniquely identifies the component within the contract.
            /// Root component has index 0, other components have indices 1+.
            pub const COMPONENT_TYPE_INDEX: u32 = #component_type_index;

            /// List of all event names defined in this component.
            pub const EVENTS: [&'static str; #event_count] = [#(#variant_names),*];

            /// Decode an event from its name and serialized bytes.
            ///
            /// # Arguments
            ///
            /// * `event_name` - The name of the event (e.g., "CounterIncremented")
            /// * `bytes` - The Borsh-serialized event data
            ///
            /// # Returns
            ///
            /// The decoded event variant, or an error if decoding fails.
            ///
            /// # Errors
            ///
            /// * `EventDecodeError::UnknownEvent` - The event name is not recognized
            /// * `EventDecodeError::Deserialize` - Failed to deserialize the event bytes
            pub fn decode(event_name: &str, bytes: &[u8]) -> ::std::result::Result<Self, ::client_sdk::events::EventDecodeError> {
                match event_name {
                    #(#decode_arms,)*
                    _ => Err(::client_sdk::events::EventDecodeError::UnknownEvent(event_name.to_string()))
                }
            }

            /// Returns the name of this event variant.
            pub fn event_name(&self) -> &'static str {
                match self {
                    #(#event_name_arms),*
                }
            }

            /// Check if a given event name is known to this contract.
            pub fn is_known_event(event_name: &str) -> bool {
                Self::EVENTS.contains(&event_name)
            }
        }
    }
}

/// Generates a contract-level unified Events enum that aggregates events from all components.
///
/// This enum allows decoding any event from the contract using the component index
/// to disambiguate which component's event decoder to use.
///
/// # Generated Code
///
/// ```ignore
/// pub enum Events {
///     Root(root::events::Events),
///     Holder(holder::events::Events),
/// }
///
/// impl Events {
///     pub fn decode(
///         component_index: u32,
///         event_name: &str,
///         bytes: &[u8]
///     ) -> Result<Self, EventDecodeError> {
///         match component_index {
///             0 => root::events::Events::decode(event_name, bytes).map(Self::Root),
///             2 => holder::events::Events::decode(event_name, bytes).map(Self::Holder),
///             _ => Err(EventDecodeError::UnknownComponent(component_index)),
///         }
///     }
/// }
/// ```
fn build_enum_variant(meta: &ProtocolModuleMeta) -> TokenStream2 {
    let variant_ident = format_ident!("{}", meta.submodule_ident.to_string().to_upper_camel_case());
    let submodule_ident = &meta.submodule_ident;
    quote! { #variant_ident(#submodule_ident::events::Events) }
}

fn build_decode_arm(meta: &ProtocolModuleMeta) -> TokenStream2 {
    let role_index = meta.role_index;
    let variant_ident = format_ident!("{}", meta.submodule_ident.to_string().to_upper_camel_case());
    let submodule_ident = &meta.submodule_ident;
    quote! {
        #role_index => #submodule_ident::events::Events::decode(event_name, bytes)
            .map(Self::#variant_ident)
    }
}

fn build_component_index_arm(meta: &ProtocolModuleMeta) -> TokenStream2 {
    let role_index = meta.role_index;
    let variant_ident = format_ident!("{}", meta.submodule_ident.to_string().to_upper_camel_case());
    quote! { Self::#variant_ident(_) => #role_index }
}

fn build_event_name_arm(meta: &ProtocolModuleMeta) -> TokenStream2 {
    let variant_ident = format_ident!("{}", meta.submodule_ident.to_string().to_upper_camel_case());
    quote! { Self::#variant_ident(e) => e.event_name() }
}

fn build_is_known_check(meta: &ProtocolModuleMeta) -> TokenStream2 {
    let submodule_ident = &meta.submodule_ident;
    quote! { #submodule_ident::events::Events::is_known_event(event_name) }
}

fn build_as_method(meta: &ProtocolModuleMeta) -> TokenStream2 {
    let variant_ident = format_ident!("{}", meta.submodule_ident.to_string().to_upper_camel_case());
    let method_ident = format_ident!("as_{}", meta.submodule_ident.to_string().to_snake_case());
    let submodule_ident = &meta.submodule_ident;
    let doc = format!("Returns the inner event if this is a `{variant_ident}` variant.");
    quote! {
        #[doc = #doc]
        pub fn #method_ident(&self) -> Option<&#submodule_ident::events::Events> {
            match self {
                Self::#variant_ident(e) => Some(e),
                _ => None,
            }
        }
    }
}

pub(crate) fn generate_contract_event_enum(module_metadata: &[ProtocolModuleMeta]) -> TokenStream2 {
    // Filter to only modules that have events
    let modules_with_events: Vec<_> = module_metadata
        .iter()
        .filter(|meta| !meta.abi.events.is_empty())
        .collect();

    if modules_with_events.is_empty() {
        return quote!();
    }

    let enum_variants: Vec<TokenStream2> = modules_with_events
        .iter()
        .map(|m| build_enum_variant(m))
        .collect();
    let decode_arms: Vec<TokenStream2> = modules_with_events
        .iter()
        .map(|m| build_decode_arm(m))
        .collect();
    let component_index_arms: Vec<TokenStream2> = modules_with_events
        .iter()
        .map(|m| build_component_index_arm(m))
        .collect();
    let event_name_arms: Vec<TokenStream2> = modules_with_events
        .iter()
        .map(|m| build_event_name_arm(m))
        .collect();
    let is_known_checks: Vec<TokenStream2> = modules_with_events
        .iter()
        .map(|m| build_is_known_check(m))
        .collect();
    let as_methods: Vec<TokenStream2> = modules_with_events
        .iter()
        .map(|m| build_as_method(m))
        .collect();

    // Calculate the maximum role index (component index) among modules with events
    // This is the upper bound for component indices when brute-force decoding
    let max_component_index = modules_with_events
        .iter()
        .map(|meta| meta.role_index)
        .max()
        .map(|idx| idx.saturating_add(1))
        .unwrap_or(0);

    quote! {
        /// Unified event enum for all components in this contract.
        ///
        /// This enum aggregates all events from all components and provides
        /// a single entry point for decoding events by component index and name.
        ///
        /// Use `Events::decode(component_index, event_name, bytes)` to decode an event
        /// when you know the component index (from `BlockEventContext::component_index`).
        #[derive(Debug, Clone, PartialEq, Eq, ::serde::Serialize, ::serde::Deserialize)]
        pub enum Events {
            #(#enum_variants),*
        }

        impl Events {
            /// Number of component types that can emit events in this contract.
            ///
            /// This is used by `EventParser` to limit the brute-force search when
            /// the component index is unknown. The value is `max(role_index) + 1`.
            pub const COMPONENT_COUNT: u32 = #max_component_index;

            /// Decode an event from its component index, name, and serialized bytes.
            ///
            /// # Arguments
            ///
            /// * `component_index` - The component type index (0 = root, 1+ = other components)
            /// * `event_name` - The name of the event
            /// * `bytes` - The Borsh-serialized event data
            ///
            /// # Returns
            ///
            /// The decoded event variant, or an error if decoding fails.
            ///
            /// # Errors
            ///
            /// * `EventDecodeError::UnknownComponent` - The component index is not recognized
            /// * `EventDecodeError::UnknownEvent` - The event name is not recognized
            /// * `EventDecodeError::Deserialize` - Failed to deserialize the event bytes
            pub fn decode(
                component_index: u32,
                event_name: &str,
                bytes: &[u8],
            ) -> ::std::result::Result<Self, ::client_sdk::events::EventDecodeError> {
                match component_index {
                    #(#decode_arms,)*
                    _ => Err(::client_sdk::events::EventDecodeError::UnknownComponent(component_index))
                }
            }

            /// Returns the component type index for this event.
            pub fn component_index(&self) -> u32 {
                match self {
                    #(#component_index_arms),*
                }
            }

            /// Returns the name of this event.
            pub fn event_name(&self) -> &'static str {
                match self {
                    #(#event_name_arms),*
                }
            }

            /// Check if a given event name is known to any component in this contract.
            pub fn is_known_event(event_name: &str) -> bool {
                #(#is_known_checks)||*
            }

            #(#as_methods)*
        }

        impl ::client_sdk::events::ContractEventDecoder for Events {
            const COMPONENT_COUNT: u32 = Events::COMPONENT_COUNT;

            fn decode(
                component_index: u32,
                event_name: &str,
                bytes: &[u8],
            ) -> ::std::result::Result<Self, ::client_sdk::events::EventDecodeError> {
                Events::decode(component_index, event_name, bytes)
            }

            fn is_known_event(event_name: &str) -> bool {
                Events::is_known_event(event_name)
            }
        }
    }
}

pub(crate) fn is_runtime_only_method(method: &AbiMethod) -> bool {
    matches!(method.access_modifier, AccessModifier::RuntimeOnly)
}

/// Render a token stream as formatted Rust source code using `prettyplease`.
pub fn render_tokens(tokens: &TokenStream2) -> String {
    // Parse the token stream into a syntax tree
    let file = match syn::parse2::<syn::File>(tokens.clone()) {
        Ok(file) => file,
        Err(_) => {
            // If parsing fails, fall back to raw token string
            return tokens.to_string();
        }
    };

    // Format using prettyplease
    prettyplease::unparse(&file)
}
