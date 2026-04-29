//! Contract reference type generation.
//!
//! This module generates validated wrapper types for contract instances and implementations
//! on the provider side. Provider contracts declare their metadata in
//! `[package.metadata.genie]` and this module generates the `component_refs` module
//! with validated types that consumers import directly.

use std::collections::BTreeMap;

use bon::Builder;
use gen_contract_common::LOCAL_PATH_KEYWORDS;
use heck::AsPascalCase;
use proc_macro2::{Ident, TokenStream as TokenStream2};
use quote::{format_ident, quote};
use syn::{FnArg, GenericArgument, PathArguments, ReturnType, Type};
use vm_primitives::gvm::GvmPushIndex;
use vm_primitives::{EntityId, VmComponentIndex};

use crate::attribute_names::SELF_REFS_MODULE_NAME;
use crate::contract_macro::generation::entry_points::extract_result_ok_type;
use crate::contract_macro::generation::helpers::{
    extract_non_self_param_names, extract_non_self_params, generate_entry_point_name,
    generate_param_serialization, generate_param_serialization_remote, generate_tuple_type,
};
use crate::contract_macro::generation::installers::extract_install_params_for_function;
use crate::contract_macro::generation::routers::{
    generate_configured_router_builder_methods, generate_router_builder_methods,
};
#[cfg(test)]
use crate::contract_macro::metadata::GenieMetadata;
use crate::contract_macro::metadata::{InstanceConfig, ParsedCodeId, ParsedComponentType};
use crate::contract_macro::types::FunctionInfo;

fn exclude_from_contract_build_cfg() -> TokenStream2 {
    quote! { #[cfg(not(all(feature = "genie_contract", target_arch = "riscv32")))] }
}

// =============================================================================
// Router context for component-level contract refs
// =============================================================================

/// Context for embedding router fields in a component-level contract ref type.
///
/// When provided, the generated type will include `.local` and `.remote` router
/// fields for direct method invocation, mirroring the self-ref pattern.
#[derive(Builder)]
struct ComponentRouterContext {
    /// The component module name (e.g., "holder", "root").
    module_name: String,
    /// Entry methods from the source component module.
    entry_functions: Vec<FunctionInfo>,
    /// Self-ref type names in PascalCase (e.g., "Root", "Holder").
    self_ref_type_names: Vec<String>,
    /// Local type names from the source component module.
    local_type_names: Vec<String>,
    /// Imported type paths from the source component module.
    imported_type_paths: BTreeMap<String, String>,
}

impl ComponentRouterContext {
    /// Derive router-related identifiers from the component module name.
    fn router_idents(&self) -> (Ident, Ident, Ident) {
        let module_ident = format_ident!("{}", self.module_name);
        let local_router = format_ident!(
            "{}EntryLocalRouter",
            AsPascalCase(&self.module_name).to_string()
        );
        let remote_router = format_ident!(
            "{}EntryRemoteRouter",
            AsPascalCase(&self.module_name).to_string()
        );
        (module_ident, local_router, remote_router)
    }

    fn uses_adapter_routers(&self) -> bool {
        !self.entry_functions.is_empty()
    }

    fn adapter_router_idents(&self, type_name: &Ident) -> (Ident, Ident) {
        (
            format_ident!("{type_name}ContractRefLocalRouter"),
            format_ident!("{type_name}ContractRefRemoteRouter"),
        )
    }
}

fn is_local_path_keyword(segment: &Ident) -> bool {
    LOCAL_PATH_KEYWORDS.iter().any(|keyword| segment == keyword)
}

fn is_known_self_ref_type(ident: &Ident, self_ref_type_names: &[String]) -> bool {
    self_ref_type_names
        .iter()
        .any(|name| name == &ident.to_string())
}

fn is_known_local_type(ident: &Ident, local_type_names: &[String]) -> bool {
    local_type_names
        .iter()
        .any(|name| name == &ident.to_string())
}

fn is_self_ref_path(path: &syn::Path, self_ref_type_names: &[String]) -> Option<Ident> {
    let segments: Vec<_> = path.segments.iter().collect();
    let last = segments.last()?.ident.clone();
    if !is_known_self_ref_type(&last, self_ref_type_names) {
        return None;
    }

    if segments.len() == 1 {
        return Some(last);
    }

    let self_refs_pos = segments
        .iter()
        .position(|segment| segment.ident == SELF_REFS_MODULE_NAME)?;
    let type_name_pos = self_refs_pos.checked_add(1)?;
    if type_name_pos != segments.len().checked_sub(1)? {
        return None;
    }

    // Accept local scopes only:
    // - self_refs::Type
    // - super::self_refs::Type
    // - self::self_refs::Type
    // - crate::...::self_refs::Type
    if self_refs_pos == 0 {
        return Some(last);
    }

    if is_local_path_keyword(&segments.first()?.ident) {
        return Some(last);
    }

    None
}

fn expand_imported_alias_path(
    path: &syn::Path,
    imported_type_paths: &BTreeMap<String, String>,
) -> Option<syn::Path> {
    if path.segments.len() < 2 {
        return None;
    }

    let first_segment = path.segments.first()?;
    let imported_prefix = imported_type_paths.get(&first_segment.ident.to_string())?;
    let mut expanded = syn::parse_str::<syn::Path>(imported_prefix).ok()?;
    if let Some(last) = expanded.segments.last_mut() {
        last.arguments = first_segment.arguments.clone();
    }
    for segment in path.segments.iter().skip(1) {
        expanded.segments.push(segment.clone());
    }
    Some(expanded)
}

fn map_path_arguments(arguments: &PathArguments, ctx: &ComponentRouterContext) -> PathArguments {
    match arguments {
        PathArguments::None => PathArguments::None,
        PathArguments::AngleBracketed(args) => {
            let mut mapped = args.clone();
            for arg in &mut mapped.args {
                if let GenericArgument::Type(arg_ty) = arg {
                    *arg_ty = map_self_ref_types_in_type(arg_ty, ctx);
                }
            }
            PathArguments::AngleBracketed(mapped)
        }
        PathArguments::Parenthesized(args) => {
            let mut mapped = args.clone();
            mapped.inputs = mapped
                .inputs
                .iter()
                .map(|ty| map_self_ref_types_in_type(ty, ctx))
                .collect();
            if let ReturnType::Type(arrow, ty) = &mapped.output {
                mapped.output =
                    ReturnType::Type(*arrow, Box::new(map_self_ref_types_in_type(ty, ctx)));
            }
            PathArguments::Parenthesized(mapped)
        }
    }
}

/// Rewrites type references so that self-ref types point to `super::<SelfRefType>`,
/// imported types expand to their full crate path, and local types get a
/// `super::super::super::<module>::<Type>` prefix. Generic arguments are mapped
/// recursively.
fn map_self_ref_types_in_type(ty: &Type, ctx: &ComponentRouterContext) -> Type {
    match ty {
        Type::Path(type_path) => map_self_ref_types_in_type_path(type_path, ctx),
        Type::Reference(type_ref) => {
            let mut mapped = type_ref.clone();
            mapped.elem = Box::new(map_self_ref_types_in_type(&mapped.elem, ctx));
            Type::Reference(mapped)
        }
        Type::Tuple(type_tuple) => {
            let mut mapped = type_tuple.clone();
            mapped.elems = mapped
                .elems
                .iter()
                .map(|elem| map_self_ref_types_in_type(elem, ctx))
                .collect();
            Type::Tuple(mapped)
        }
        Type::Array(type_array) => {
            let mut mapped = type_array.clone();
            mapped.elem = Box::new(map_self_ref_types_in_type(&mapped.elem, ctx));
            Type::Array(mapped)
        }
        Type::Slice(type_slice) => {
            let mut mapped = type_slice.clone();
            mapped.elem = Box::new(map_self_ref_types_in_type(&mapped.elem, ctx));
            Type::Slice(mapped)
        }
        Type::Paren(type_paren) => {
            let mut mapped = type_paren.clone();
            mapped.elem = Box::new(map_self_ref_types_in_type(&mapped.elem, ctx));
            Type::Paren(mapped)
        }
        Type::Group(type_group) => {
            let mut mapped = type_group.clone();
            mapped.elem = Box::new(map_self_ref_types_in_type(&mapped.elem, ctx));
            Type::Group(mapped)
        }
        Type::Ptr(type_ptr) => {
            let mut mapped = type_ptr.clone();
            mapped.elem = Box::new(map_self_ref_types_in_type(&mapped.elem, ctx));
            Type::Ptr(mapped)
        }
        _ => ty.clone(),
    }
}

/// Handles the `Type::Path` case for [`map_self_ref_types_in_type`].
///
/// Mapping strategies are tried in order:
///   1. **Alias expansion** – if the path matches an imported alias (e.g.
///      `use crate::holder::types as events`), expand it and check whether the
///      result is a self-ref type or a plain imported path.
///   2. **Single-segment import lookup** – for unqualified names like `Metadata`,
///      look up the import map for the full crate path, then apply self-ref /
///      local-type rewriting.
///   3. **Direct self-ref match** – multi-segment paths that end in a known
///      self-ref type name (e.g. `self_refs::Root`).
///   4. **Fallback** – recurse into generic arguments only.
fn map_self_ref_types_in_type_path(
    type_path: &syn::TypePath,
    ctx: &ComponentRouterContext,
) -> Type {
    if let Some(expanded_alias_path) =
        expand_imported_alias_path(&type_path.path, &ctx.imported_type_paths)
    {
        if let Some(mapped_ident) = is_self_ref_path(&expanded_alias_path, &ctx.self_ref_type_names)
        {
            let mut mapped_path: syn::Path = syn::parse_quote!(super::#mapped_ident);
            if let Some(last) = mapped_path.segments.last_mut()
                && let Some(source_last) = expanded_alias_path.segments.last()
            {
                last.arguments = map_path_arguments(&source_last.arguments, ctx);
            }
            return Type::Path(syn::TypePath {
                qself: None,
                path: mapped_path,
            });
        }

        let mut mapped_path = expanded_alias_path;
        for segment in &mut mapped_path.segments {
            segment.arguments = map_path_arguments(&segment.arguments, ctx);
        }
        return Type::Path(syn::TypePath {
            qself: None,
            path: mapped_path,
        });
    }

    if type_path.path.segments.len() == 1
        && let Some(segment) = type_path.path.segments.last()
        && let Some(mapped) = try_map_single_segment_import(segment, ctx)
    {
        return mapped;
    }

    if let Some(mapped_ident) = is_self_ref_path(&type_path.path, &ctx.self_ref_type_names) {
        let mut mapped_path: syn::Path = syn::parse_quote!(super::#mapped_ident);
        if let Some(last) = mapped_path.segments.last_mut()
            && let Some(source_last) = type_path.path.segments.last()
        {
            last.arguments = map_path_arguments(&source_last.arguments, ctx);
        }
        return Type::Path(syn::TypePath {
            qself: None,
            path: mapped_path,
        });
    }

    let mut mapped = type_path.clone();
    for segment in &mut mapped.path.segments {
        segment.arguments = map_path_arguments(&segment.arguments, ctx);
    }
    Type::Path(mapped)
}

/// Attempts to rewrite a single-segment type path (e.g. bare `Metadata`) by
/// looking it up in the import map, self-ref names, and local type names.
///
/// Returns `Some(Type)` if rewriting was applied, `None` to fall through.
fn try_map_single_segment_import(
    segment: &syn::PathSegment,
    ctx: &ComponentRouterContext,
) -> Option<Type> {
    if let Some(imported_path) = ctx.imported_type_paths.get(&segment.ident.to_string())
        && let Ok(parsed_path) = syn::parse_str::<syn::Path>(imported_path)
    {
        if let Some(mapped_ident) = is_self_ref_path(&parsed_path, &ctx.self_ref_type_names) {
            let mut mapped_path: syn::Path = syn::parse_quote!(super::#mapped_ident);
            if let Some(last) = mapped_path.segments.last_mut() {
                last.arguments = map_path_arguments(&segment.arguments, ctx);
            }
            return Some(Type::Path(syn::TypePath {
                qself: None,
                path: mapped_path,
            }));
        }

        let mut mapped_path = parsed_path;
        if let Some(last) = mapped_path.segments.last_mut() {
            last.arguments = map_path_arguments(&segment.arguments, ctx);
        }
        return Some(Type::Path(syn::TypePath {
            qself: None,
            path: mapped_path,
        }));
    }

    if is_known_self_ref_type(&segment.ident, &ctx.self_ref_type_names) {
        let mut mapped_path: syn::Path = syn::parse_quote!(super::#segment);
        if let Some(last) = mapped_path.segments.last_mut() {
            last.arguments = map_path_arguments(&segment.arguments, ctx);
        }
        return Some(Type::Path(syn::TypePath {
            qself: None,
            path: mapped_path,
        }));
    }

    if is_known_local_type(&segment.ident, &ctx.local_type_names) {
        let module_ident = format_ident!("{}", ctx.module_name);
        let local_ident = segment.ident.clone();
        let mut mapped_path: syn::Path =
            syn::parse_quote!(super::super::super::#module_ident::#local_ident);
        if let Some(last) = mapped_path.segments.last_mut() {
            last.arguments = map_path_arguments(&segment.arguments, ctx);
        }
        return Some(Type::Path(syn::TypePath {
            qself: None,
            path: mapped_path,
        }));
    }

    None
}

fn map_self_ref_types_in_return_type(
    return_type: &ReturnType,
    ctx: &ComponentRouterContext,
) -> ReturnType {
    match return_type {
        ReturnType::Default => ReturnType::Default,
        ReturnType::Type(arrow, ty) => {
            ReturnType::Type(*arrow, Box::new(map_self_ref_types_in_type(ty, ctx)))
        }
    }
}

fn map_self_ref_types_in_fn_arg(arg: &FnArg, ctx: &ComponentRouterContext) -> FnArg {
    match arg {
        FnArg::Typed(pat_type) => {
            let mut mapped = pat_type.clone();
            mapped.ty = Box::new(map_self_ref_types_in_type(&mapped.ty, ctx));
            FnArg::Typed(mapped)
        }
        FnArg::Receiver(receiver) => FnArg::Receiver(receiver.clone()),
    }
}

fn args_tuple_from_mapped_inputs(inputs: &[FnArg]) -> TokenStream2 {
    let types: Vec<&Type> = inputs
        .iter()
        .filter_map(|arg| {
            if let FnArg::Typed(pat_type) = arg {
                Some(pat_type.ty.as_ref())
            } else {
                None
            }
        })
        .collect();
    generate_tuple_type(&types)
}

fn generate_adapter_local_router_method(
    func: &FunctionInfo,
    ctx: &ComponentRouterContext,
    options_expr: Option<TokenStream2>,
) -> TokenStream2 {
    let component_name = &ctx.module_name;
    let method_name = &func.name;
    let method_ident = format_ident!("{method_name}");
    let mapped_inputs: Vec<FnArg> = extract_non_self_params(&func.inputs)
        .iter()
        .map(|arg| map_self_ref_types_in_fn_arg(arg, ctx))
        .collect();
    let param_names = extract_non_self_param_names(&func.inputs);
    let forward_params: Vec<_> = param_names.iter().collect();
    let serialized_input = generate_param_serialization(&param_names);
    let mapped_output = map_self_ref_types_in_return_type(&func.output, ctx);
    let inner_type = match &mapped_output {
        ReturnType::Default => quote! { () },
        ReturnType::Type(_, ty) => extract_result_ok_type(ty),
    };
    let entry_point = generate_entry_point_name(component_name, method_name);
    let error_msg_str =
        format!("failed to deserialize response from {component_name}::{method_name}: {{:?}}");
    let error_msg = syn::LitStr::new(&error_msg_str, method_name.span());
    let generate_execution_body = |component_call: TokenStream2| {
        quote! {
            let call_input = #serialized_input;
            let next_step = ::genie::NextExecutionStep::SyncCall {
                component_call: #component_call,
            };
            let result = ::genie::ExecutionContext::yield_execution(next_step).map_err(|e| {
                let msg = ::alloc::format!("Ecall failed: {:?}", e);
                ::genie::GvmError::EcallError(::genie::GvmErrorDetails::with_code(
                    e as u16,
                    "EcallError",
                    msg,
                ))
            })?;
            ::borsh::from_slice(&result?).map_err(|e| {
                ::genie::GvmError::DeserializationError(::genie::GvmErrorDetails::new(
                    "DeserializationError",
                    ::alloc::format!(#error_msg, e),
                ))
            })
        }
    };
    if let Some(opts_expr) = options_expr {
        let execution_body = generate_execution_body(quote! {
            ::genie::SameEntityComponentCall::new_from_function_call(
                *self.component_id.header(),
                ::genie::FunctionCall::new(#entry_point, call_input),
            )
            .with_options(#opts_expr.clone())
        });

        quote! {
            pub fn #method_ident(&self, #(#mapped_inputs),*) -> ::genie::CallbackResult<#inner_type> {
                #execution_body
            }
        }
    } else {
        let method_with_metadata_ident = format_ident!("{method_name}_with_metadata");
        let method_inner_ident = format_ident!("{method_name}_inner");
        let execution_body = generate_execution_body(quote! {
            ::genie::SameEntityComponentCall {
                component_header: *self.component_id.header(),
                call_data: ::genie::FunctionCall::new(#entry_point, call_input),
                metadata: metadata.map(|b| *b),
            }
        });

        quote! {
            pub fn #method_ident(&self, #(#mapped_inputs),*) -> ::genie::CallbackResult<#inner_type> {
                self.#method_inner_ident(#(#forward_params,)* ::core::option::Option::None)
            }

            pub fn #method_with_metadata_ident(
                &self,
                #(#mapped_inputs,)*
                metadata: ::genie::UserOperationMetadata,
            ) -> ::genie::CallbackResult<#inner_type> {
                self.#method_inner_ident(
                    #(#forward_params,)*
                    ::core::option::Option::Some(::alloc::boxed::Box::new(metadata)),
                )
            }

            fn #method_inner_ident(
                &self,
                #(#mapped_inputs,)*
                metadata: ::core::option::Option<::alloc::boxed::Box<::genie::UserOperationMetadata>>,
            ) -> ::genie::CallbackResult<#inner_type> {
                #execution_body
            }
        }
    }
}

fn generate_adapter_remote_router_method(
    func: &FunctionInfo,
    ctx: &ComponentRouterContext,
    options_expr: Option<TokenStream2>,
) -> TokenStream2 {
    let component_name = &ctx.module_name;
    let method_name = &func.name;
    let method_ident = format_ident!("{method_name}");
    let mapped_inputs: Vec<FnArg> = extract_non_self_params(&func.inputs)
        .iter()
        .map(|arg| map_self_ref_types_in_fn_arg(arg, ctx))
        .collect();
    let param_names = extract_non_self_param_names(&func.inputs);
    let serialized_input = generate_param_serialization_remote(&param_names);
    let mapped_output = map_self_ref_types_in_return_type(&func.output, ctx);
    let inner_type = match &mapped_output {
        ReturnType::Default => quote! { () },
        ReturnType::Type(_, ty) => extract_result_ok_type(ty),
    };
    let args_tuple = args_tuple_from_mapped_inputs(&mapped_inputs);
    let entry_point = generate_entry_point_name(component_name, method_name);
    let base_component_call = quote! {
        ::genie::ComponentCallFuture::<#inner_type, #args_tuple>::new(
            target,
            #entry_point,
            call_input,
        )
    };
    let component_call = if let Some(opts_expr) = options_expr {
        quote! { #base_component_call.with_options(#opts_expr.clone()) }
    } else {
        base_component_call
    };

    quote! {
        pub fn #method_ident(
            &self,
            #(#mapped_inputs),*
        ) -> ::genie::ComponentCallFuture<#inner_type, #args_tuple> {
            let call_input = #serialized_input;
            let target = self.component_id;
            #component_call
        }
    }
}

fn generate_adapter_router_tokens(type_name: &Ident, ctx: &ComponentRouterContext) -> TokenStream2 {
    let (local_router_name, remote_router_name) = ctx.adapter_router_idents(type_name);
    let configured_local_router_name = format_ident!("{local_router_name}Configured");
    let configured_remote_router_name = format_ident!("{remote_router_name}Configured");
    let router_module_name = format_ident!("__{}_contract_ref_router_adapters", ctx.module_name);
    let local_builder_methods =
        generate_router_builder_methods(&configured_local_router_name, quote!(::genie));
    let configured_local_builder_methods =
        generate_configured_router_builder_methods(quote!(::genie));
    let remote_builder_methods =
        generate_router_builder_methods(&configured_remote_router_name, quote!(::genie));
    let configured_remote_builder_methods =
        generate_configured_router_builder_methods(quote!(::genie));
    let local_methods: Vec<TokenStream2> = ctx
        .entry_functions
        .iter()
        .filter(|func| !func.is_async)
        .map(|func| generate_adapter_local_router_method(func, ctx, None))
        .collect();
    let remote_methods: Vec<TokenStream2> = ctx
        .entry_functions
        .iter()
        .map(|func| generate_adapter_remote_router_method(func, ctx, None))
        .collect();
    let configured_local_methods: Vec<TokenStream2> = ctx
        .entry_functions
        .iter()
        .filter(|func| !func.is_async)
        .map(|func| generate_adapter_local_router_method(func, ctx, Some(quote!(self.options))))
        .collect();
    let configured_remote_methods: Vec<TokenStream2> = ctx
        .entry_functions
        .iter()
        .map(|func| generate_adapter_remote_router_method(func, ctx, Some(quote!(self.options))))
        .collect();

    quote! {
        mod #router_module_name {
            #[derive(Clone, Copy, Debug, ::borsh::BorshSerialize, ::borsh::BorshDeserialize)]
            pub struct #local_router_name {
                component_id: ::genie::GvmComponentId,
            }

            impl #local_router_name {
                pub fn new(component_id: ::genie::GvmComponentId) -> Self {
                    Self { component_id }
                }

                #local_builder_methods
                #(#local_methods)*
            }

            #[derive(Clone, Debug)]
            pub struct #configured_local_router_name {
                component_id: ::genie::GvmComponentId,
                options: ::genie::CallOptions,
            }

            impl #configured_local_router_name {
                fn new(component_id: ::genie::GvmComponentId, options: ::genie::CallOptions) -> Self {
                    Self {
                        component_id,
                        options,
                    }
                }

                #configured_local_builder_methods
                #(#configured_local_methods)*
            }

            #[derive(Clone, Copy, Debug, ::borsh::BorshSerialize, ::borsh::BorshDeserialize)]
            pub struct #remote_router_name {
                component_id: ::genie::GvmComponentId,
            }

            impl #remote_router_name {
                pub fn new(component_id: ::genie::GvmComponentId) -> Self {
                    Self { component_id }
                }

                #remote_builder_methods
                #(#remote_methods)*
            }

            #[derive(Clone, Debug)]
            pub struct #configured_remote_router_name {
                component_id: ::genie::GvmComponentId,
                options: ::genie::CallOptions,
            }

            impl #configured_remote_router_name {
                fn new(component_id: ::genie::GvmComponentId, options: ::genie::CallOptions) -> Self {
                    Self {
                        component_id,
                        options,
                    }
                }

                #configured_remote_builder_methods
                #(#configured_remote_methods)*
            }
        }

        pub use #router_module_name::{
            #configured_local_router_name,
            #configured_remote_router_name,
            #local_router_name,
            #remote_router_name,
        };
    }
}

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

// =============================================================================
// Error message templates (reused across generation functions)
// =============================================================================

/// Error message template for invalid instance configuration.
const INVALID_INSTANCE_CONFIG_MSG: &str = "expected either \
    `{ deployer_entity = \"0x...\", component_index = N }` or \
    `{ contract = \"entity::index\" }`";

#[cfg(test)]
const INVALID_IMPL_CONFIG_MSG: &str = "expected either \
    `{ pusher_entity = \"0x...\", push_index = N }` or \
    `{ code_id = \"entity::index\" }`";

#[cfg(test)]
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

#[cfg(test)]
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
                let component_index = ::genie::GvmComponentIndex::specified(vm_index);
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
                        expected: ::alloc::boxed::Box::new(expected_contract),
                        actual: ::alloc::boxed::Box::new(actual_contract),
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

#[cfg(test)]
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
                 {INVALID_IMPL_CONFIG_MSG}"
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
                        expected: ::alloc::boxed::Box::new(expected),
                        actual: ::alloc::boxed::Box::new(actual),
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
// Common trait implementations for contract ref wrapper types
// =============================================================================

/// Generate common trait implementations for a contract ref wrapper type (tuple struct variant).
///
/// This generates: BorshDeserialize, From, TryFrom, and Deref.
/// Uses fully qualified paths (::borsh::, ::genie::, etc.) to prevent caller shadowing.
fn generate_common_wrapper_traits(type_name: &Ident, error_context: &str) -> TokenStream2 {
    let deserialize_and_try = generate_deserialize_and_try_from(type_name, error_context);
    quote! {
        #deserialize_and_try

        impl ::genie::DelegatedAccessScopeTarget for #type_name {
            fn delegated_access_scope_target(&self) -> ::genie::GvmComponentId {
                self.0
            }
        }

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

/// Generate common trait implementations for a named-struct contract ref wrapper with routers.
///
/// Generates: `new_with_routers`, custom `BorshSerialize` (routers are reconstructed),
/// `BorshDeserialize`, `TryFrom`, `PartialEq`, `Eq`, `Hash`, `From`, and `Deref`.
///
/// `local_router_ctor` and `remote_router_ctor` are token streams that construct the
/// router values given a variable `id` of type `GvmComponentId` in scope.
fn generate_router_wrapper_traits(
    type_name: &Ident,
    error_context: &str,
    local_router_ctor: &TokenStream2,
    remote_router_ctor: &TokenStream2,
) -> TokenStream2 {
    let deserialize_and_try = generate_deserialize_and_try_from(type_name, error_context);
    quote! {
        impl #type_name {
            fn new_with_routers(id: ::genie::GvmComponentId) -> Self {
                Self {
                    component_id: id,
                    local: #local_router_ctor,
                    remote: #remote_router_ctor,
                }
            }
        }

        impl ::borsh::BorshSerialize for #type_name {
            fn serialize<W: ::borsh::io::Write>(&self, writer: &mut W) -> ::borsh::io::Result<()> {
                self.component_id.serialize(writer)
            }
        }

        #deserialize_and_try

        impl ::genie::DelegatedAccessScopeTarget for #type_name {
            fn delegated_access_scope_target(&self) -> ::genie::GvmComponentId {
                self.component_id
            }
        }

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

/// Shared BorshDeserialize and TryFrom implementations for contract ref types.
///
/// These are identical for both tuple struct and named struct (router) variants
/// because `new()` handles the actual construction.
fn generate_deserialize_and_try_from(type_name: &Ident, error_context: &str) -> TokenStream2 {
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

        impl ::core::convert::TryFrom<::genie::GvmComponentId> for #type_name {
            type Error = ::genie::ContractRefError;

            fn try_from(id: ::genie::GvmComponentId) -> ::core::result::Result<Self, Self::Error> {
                Self::new(id)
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
///
/// When `router_ctx` is provided, the type will include `.local` and `.remote` router
/// fields for direct method invocation on the referenced component.
fn generate_instance_component_type(
    type_name: &Ident,
    instance_name: &str,
    deployer_entity: &EntityId,
    component_index: VmComponentIndex,
    component_type_index: u32,
    router_ctx: Option<&ComponentRouterContext>,
) -> TokenStream2 {
    let component_index_u32: u32 = component_index.into();
    let Ok(component_index_u8) = u8::try_from(component_index_u32) else {
        return quote! {
            compile_error!("component_index must be 0-255 (u8 range)");
        };
    };
    let component_index_literal = u32::from(component_index_u8);

    let byte_literals = generate_entity_byte_literals(deployer_entity);

    let validation_body = quote! {
        let expected_contract = Self::expected_contract();
        let actual_contract = *id.header().contract();
        if actual_contract != expected_contract {
            return ::core::result::Result::Err(::genie::ContractRefError::InstanceMismatch {
                expected: ::alloc::boxed::Box::new(expected_contract),
                actual: ::alloc::boxed::Box::new(actual_contract),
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
    };

    let static_methods = quote! {
        /// The expected contract address for this instance.
        pub fn expected_contract() -> ::genie::GvmContract {
            let entity_bytes: [u8; 32] = [#(#byte_literals),*];
            let entity_id = ::genie::EntityId::from_bytes(entity_bytes);
            let vm_index = ::genie::VmComponentIndex::new(#component_index_literal);
            let component_index = ::genie::GvmComponentIndex::specified(vm_index);
            ::genie::GvmContract::new(entity_id, component_index)
        }

        /// The expected component type index.
        pub const fn expected_component_type_index() -> u32 {
            #component_type_index
        }
    };

    generate_component_type_body(
        type_name,
        instance_name,
        "contract instance",
        "Instance component",
        &static_methods,
        &validation_body,
        router_ctx,
    )
}

/// Generate a component type for an implementation that validates both the code_id and component_type_index.
///
/// When `router_ctx` is provided, the type will include `.local` and `.remote` router
/// fields for direct method invocation on the referenced component.
fn generate_implementation_component_type(
    type_name: &Ident,
    contract_name: &str,
    pusher_entity: &EntityId,
    push_index: GvmPushIndex,
    component_type_index: u32,
    router_ctx: Option<&ComponentRouterContext>,
) -> TokenStream2 {
    let push_index_literal: u32 = push_index.into();

    let byte_literals = generate_entity_byte_literals(pusher_entity);

    let validation_body = quote! {
        let expected_code_id = Self::expected_code_id();
        let actual_code_id = id.header().component_code_id().contract_code_id();
        if actual_code_id != expected_code_id {
            return ::core::result::Result::Err(::genie::ContractRefError::ImplementationMismatch {
                expected: ::alloc::boxed::Box::new(expected_code_id),
                actual: ::alloc::boxed::Box::new(actual_code_id),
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
    };

    let static_methods = quote! {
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
    };

    generate_component_type_body(
        type_name,
        contract_name,
        "implementation",
        "Implementation component",
        &static_methods,
        &validation_body,
        router_ctx,
    )
}

/// Generate the struct definition, impl block, and trait impls for a component-level
/// contract ref type. Handles both tuple struct (no routers) and named struct (with routers).
fn generate_component_type_body(
    type_name: &Ident,
    context_name: &str,
    context_kind: &str,
    error_context: &str,
    static_methods: &TokenStream2,
    validation_body: &TokenStream2,
    router_ctx: Option<&ComponentRouterContext>,
) -> TokenStream2 {
    if let Some(ctx) = router_ctx {
        let (local_field_type, remote_field_type, router_tokens, common_traits) = if ctx
            .uses_adapter_routers()
        {
            let (local_router, remote_router) = ctx.adapter_router_idents(type_name);
            let generated_routers = generate_adapter_router_tokens(type_name, ctx);
            let local_ctor = quote!(#local_router::new(id));
            let remote_ctor = quote!(#remote_router::new(id));
            let traits =
                generate_router_wrapper_traits(type_name, error_context, &local_ctor, &remote_ctor);
            (
                quote!(#local_router),
                quote!(#remote_router),
                generated_routers,
                traits,
            )
        } else {
            let (module_ident, local_router, remote_router) = ctx.router_idents();
            let local_ctor = quote!(super::super::#module_ident::#local_router::new(id));
            let remote_ctor = quote!(super::super::#module_ident::#remote_router::new(id));
            let traits =
                generate_router_wrapper_traits(type_name, error_context, &local_ctor, &remote_ctor);
            (
                quote!(super::super::#module_ident::#local_router),
                quote!(super::super::#module_ident::#remote_router),
                quote! {},
                traits,
            )
        };

        let doc_comment = format!(
            "Validated reference to the {type_name} component of the {context_name} {context_kind}.\n\n\
             Validates both the contract address/code ID and component type index.\n\n\
             Includes embedded router fields for convenient method invocation:\n\
             - `.local` - For synchronous calls to this component (same entity)\n\
             - `.remote` - For asynchronous calls to this component (any entity)"
        );

        quote! {
            #[doc = #doc_comment]
            #[derive(Clone, Copy, Debug)]
            pub struct #type_name {
                component_id: ::genie::GvmComponentId,
                /// Local router for synchronous calls to this component (same entity).
                pub local: #local_field_type,
                /// Remote router for asynchronous calls to this component (any entity).
                pub remote: #remote_field_type,
            }

            impl #type_name {
                #static_methods

                /// Create a new validated component reference.
                ///
                /// # Arguments
                ///
                /// * `id` - The component ID to validate.
                ///
                /// # Returns
                ///
                /// Returns `Ok(Self)` if the component passes all validation checks.
                ///
                /// # Errors
                ///
                /// Returns `ContractRefError` if validation fails.
                pub fn new(id: ::genie::GvmComponentId) -> ::core::result::Result<Self, ::genie::ContractRefError> {
                    #validation_body
                    ::core::result::Result::Ok(Self::new_with_routers(id))
                }

                /// Get the underlying component ID.
                pub fn component_id(&self) -> &::genie::GvmComponentId {
                    &self.component_id
                }
            }

            #common_traits
            #router_tokens
        }
    } else {
        let doc_comment = format!(
            "Validated reference to the {type_name} component of the {context_name} {context_kind}.\n\n\
             Validates both the contract address/code ID and component type index."
        );

        let common_traits = generate_common_wrapper_traits(type_name, error_context);

        quote! {
            #[doc = #doc_comment]
            #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, ::borsh::BorshSerialize)]
            pub struct #type_name(::genie::GvmComponentId);

            impl #type_name {
                #static_methods

                /// Create a new validated component reference.
                ///
                /// # Arguments
                ///
                /// * `id` - The component ID to validate.
                ///
                /// # Returns
                ///
                /// Returns `Ok(Self)` if the component passes all validation checks.
                ///
                /// # Errors
                ///
                /// Returns `ContractRefError` if validation fails.
                pub fn new(id: ::genie::GvmComponentId) -> ::core::result::Result<Self, ::genie::ContractRefError> {
                    #validation_body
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

#[derive(Builder)]
struct ProviderRouterConfig<'a> {
    methods_by_component: &'a BTreeMap<String, Vec<FunctionInfo>>,
    install_functions_by_component: &'a BTreeMap<String, Vec<FunctionInfo>>,
    self_ref_type_names: &'a [String],
    local_type_names_by_component: &'a BTreeMap<String, Vec<String>>,
    imported_type_paths_by_component: &'a BTreeMap<String, BTreeMap<String, String>>,
}

fn generate_bound_component_installer_tokens(
    type_name: &Ident,
    component_name: &str,
    install_function: &FunctionInfo,
    kind: &ComponentSubmoduleKind<'_>,
) -> TokenStream2 {
    let installer_name = format_ident!("{type_name}Installer");
    let component_module_ident = format_ident!("{}", component_name);
    let raw_installer_name = format_ident!("{type_name}Installer");
    let raw_installer_path = quote!(super::super::#component_module_ident::#raw_installer_name);
    let (param_declarations, param_names) =
        extract_install_params_for_function(&install_function.inputs);

    let type_install_methods = match kind {
        ComponentSubmoduleKind::Instance { .. } => quote! {
            pub async fn install(
                #(#param_declarations),*
            ) -> ::genie::Result<#type_name> {
                #installer_name::new(Self::expected_contract())
                    .install(#(#param_names),*)
                    .await
            }

            pub async fn install_with_options(
                installed_on_entity: ::genie::EntityId,
                owner: ::genie::GvmComponentId,
                #(#param_declarations),*
            ) -> ::genie::Result<#type_name> {
                #installer_name::new(Self::expected_contract())
                    .install_with_options(installed_on_entity, owner, #(#param_names),*)
                    .await
            }
        },
        ComponentSubmoduleKind::Implementation { .. } => quote! {
            pub async fn install(
                gvm_contract: ::genie::GvmContract,
                #(#param_declarations),*
            ) -> ::genie::Result<#type_name> {
                #installer_name::new(gvm_contract)
                    .install(#(#param_names),*)
                    .await
            }

            pub async fn install_with_options(
                gvm_contract: ::genie::GvmContract,
                installed_on_entity: ::genie::EntityId,
                owner: ::genie::GvmComponentId,
                #(#param_declarations),*
            ) -> ::genie::Result<#type_name> {
                #installer_name::new(gvm_contract)
                    .install_with_options(installed_on_entity, owner, #(#param_names),*)
                    .await
            }
        },
    };

    quote! {
        pub struct #installer_name {
            gvm_contract: ::genie::GvmContract,
        }

        impl #installer_name {
            pub fn new(gvm_contract: ::genie::GvmContract) -> Self {
                Self { gvm_contract }
            }

            pub async fn install(
                &self,
                #(#param_declarations),*
            ) -> ::genie::Result<#type_name> {
                let caller = ::genie::prelude::Component::current_operation_context();
                let installed_on_entity = *caller.to.component_entity_id();
                let owner = caller.to;
                self.install_with_options(installed_on_entity, owner, #(#param_names),*)
                    .await
            }

            pub async fn install_with_options(
                &self,
                installed_on_entity: ::genie::EntityId,
                owner: ::genie::GvmComponentId,
                #(#param_declarations),*
            ) -> ::genie::Result<#type_name> {
                let installed = #raw_installer_path::new()
                    .install_with_options(
                        self.gvm_contract,
                        installed_on_entity,
                        owner,
                        #(#param_names),*
                    )
                    .await?;
                ::core::result::Result::Ok(#type_name::new(installed)?)
            }
        }

        impl #type_name {
            #type_install_methods
        }
    }
}

fn generate_bound_contract_installer_tokens(
    type_name: &Ident,
    kind: &ComponentSubmoduleKind<'_>,
    components: &[ParsedComponentType],
    provider_router_config: Option<&ProviderRouterConfig<'_>>,
) -> TokenStream2 {
    let Some(provider_config) = provider_router_config else {
        return quote! {};
    };

    let installable_components: Vec<&ParsedComponentType> = components
        .iter()
        .filter(|component| {
            provider_config
                .install_functions_by_component
                .get(&component.type_name)
                .is_some_and(|functions| !functions.is_empty())
        })
        .collect();

    if installable_components.is_empty() {
        return quote! {};
    }

    let wrapper_name = format_ident!("{type_name}Installer");
    let submodule_ident = match kind {
        ComponentSubmoduleKind::Instance { instance_name, .. } => {
            format_ident!("{}", instance_name)
        }
        ComponentSubmoduleKind::Implementation { .. } => format_ident!("implementation"),
    };

    let field_tokens: Vec<TokenStream2> = installable_components
        .iter()
        .map(|component| {
            let field_ident = format_ident!("{}", component.type_name);
            let component_type_name =
                format_ident!("{}", AsPascalCase(&component.type_name).to_string());
            let installer_name = format_ident!("{component_type_name}Installer");
            quote! {
                pub #field_ident: #submodule_ident::#installer_name,
            }
        })
        .collect();

    let constructor_tokens: Vec<TokenStream2> = installable_components
        .iter()
        .map(|component| {
            let field_ident = format_ident!("{}", component.type_name);
            let component_type_name =
                format_ident!("{}", AsPascalCase(&component.type_name).to_string());
            let installer_name = format_ident!("{component_type_name}Installer");
            quote! {
                #field_ident: #submodule_ident::#installer_name::new(gvm_contract),
            }
        })
        .collect();

    let installer_method = match kind {
        ComponentSubmoduleKind::Instance { .. } => quote! {
            pub fn installer() -> #wrapper_name {
                #wrapper_name::new(Self::expected_contract())
            }
        },
        ComponentSubmoduleKind::Implementation { .. } => quote! {
            pub fn installer(gvm_contract: ::genie::GvmContract) -> #wrapper_name {
                #wrapper_name::new(gvm_contract)
            }
        },
    };

    quote! {
        pub struct #wrapper_name {
            #(#field_tokens)*
        }

        impl #wrapper_name {
            pub fn new(gvm_contract: ::genie::GvmContract) -> Self {
                Self {
                    #(#constructor_tokens)*
                }
            }
        }

        impl #type_name {
            #installer_method
        }
    }
}

/// Build type tokens for a single component.
fn build_component_type_tokens(
    comp: &ParsedComponentType,
    kind: &ComponentSubmoduleKind<'_>,
    source_contract: &str,
    provider_router_config: Option<&ProviderRouterConfig<'_>>,
) -> TokenStream2 {
    let type_name = format_ident!("{}", AsPascalCase(&comp.type_name).to_string());
    let type_name_str = type_name.to_string();

    let source_module = source_contract.replace('-', "_");

    let router_ctx = if comp.has_routers {
        let entry_functions = provider_router_config
            .and_then(|cfg| cfg.methods_by_component.get(&comp.type_name))
            .cloned()
            .unwrap_or_default();
        let self_ref_type_names = provider_router_config
            .map(|cfg| cfg.self_ref_type_names.to_vec())
            .unwrap_or_default();
        let local_type_names = provider_router_config
            .and_then(|cfg| cfg.local_type_names_by_component.get(&comp.type_name))
            .cloned()
            .unwrap_or_default();
        let imported_type_paths = provider_router_config
            .and_then(|cfg| cfg.imported_type_paths_by_component.get(&comp.type_name))
            .cloned()
            .unwrap_or_default();
        Some(
            ComponentRouterContext::builder()
                .module_name(comp.type_name.clone())
                .entry_functions(entry_functions)
                .self_ref_type_names(self_ref_type_names)
                .local_type_names(local_type_names)
                .imported_type_paths(imported_type_paths)
                .build(),
        )
    } else {
        None
    };

    let install_function = provider_router_config
        .and_then(|cfg| cfg.install_functions_by_component.get(&comp.type_name))
        .and_then(|functions| functions.first());

    let (type_tokens, describe_abi) = match kind {
        ComponentSubmoduleKind::Instance {
            instance_name,
            deployer_entity,
            component_index,
        } => {
            let compact_addr = compute_compact_address(deployer_entity, (*component_index).into());
            let abi_type_name = format!("{source_module}::{instance_name}::{type_name_str}");
            let ref_name = format!("{instance_name}::{}", &comp.type_name);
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
                generate_instance_component_type(
                    &type_name,
                    instance_name,
                    deployer_entity,
                    *component_index,
                    comp.type_index,
                    router_ctx.as_ref(),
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
                generate_implementation_component_type(
                    &type_name,
                    contract_name,
                    pusher_entity,
                    *push_index,
                    comp.type_index,
                    router_ctx.as_ref(),
                ),
                describe_abi_impl,
            )
        }
    };

    let installer_tokens = install_function.map_or_else(
        || quote! {},
        |component_install_function| {
            generate_bound_component_installer_tokens(
                &type_name,
                &comp.type_name,
                component_install_function,
                kind,
            )
        },
    );

    quote! { #type_tokens #describe_abi #installer_tokens }
}

/// Generate a submodule for component types (instance or implementation).
fn generate_components_submodule(
    kind: ComponentSubmoduleKind<'_>,
    components: &[ParsedComponentType],
    source_contract: &str,
    provider_router_config: Option<&ProviderRouterConfig<'_>>,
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

    let component_types: Vec<TokenStream2> = components
        .iter()
        .map(|comp| {
            build_component_type_tokens(comp, &kind, source_contract, provider_router_config)
        })
        .collect();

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
    source_contract: &str,
    provider_router_config: Option<&ProviderRouterConfig<'_>>,
) -> TokenStream2 {
    generate_components_submodule(
        ComponentSubmoduleKind::Instance {
            instance_name,
            deployer_entity,
            component_index,
        },
        components,
        source_contract,
        provider_router_config,
    )
}

/// Generate a submodule for implementation components.
fn generate_implementation_components_submodule(
    contract_name: &str,
    pusher_entity: &EntityId,
    push_index: GvmPushIndex,
    components: &[ParsedComponentType],
    source_contract: &str,
    provider_router_config: Option<&ProviderRouterConfig<'_>>,
) -> TokenStream2 {
    generate_components_submodule(
        ComponentSubmoduleKind::Implementation {
            contract_name,
            pusher_entity,
            push_index,
        },
        components,
        source_contract,
        provider_router_config,
    )
}

// =============================================================================
// Provider-side component reference types
// =============================================================================

/// Convert `SelfRefComponentInfo` list to `ParsedComponentType` list.
fn self_ref_infos_to_parsed_components(
    components: &[SelfRefComponentInfo],
) -> Vec<ParsedComponentType> {
    components
        .iter()
        .map(|c| ParsedComponentType {
            type_index: c.component_type_index(),
            type_name: c.name().to_string(),
            has_routers: c.has_routers(),
        })
        .collect()
}

/// Generate provider-side component reference types.
///
/// This generates a `pub(crate) mod component_refs` containing:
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
    // Only generate component_refs when there's actual metadata to validate against.
    // Components alone (without code_id or instances) don't warrant a component_refs module.
    if instances.is_empty() && code_id.is_none() {
        return quote! {};
    }

    let package_name = std::env::var("CARGO_PKG_NAME").unwrap_or_default();
    let parsed_components = self_ref_infos_to_parsed_components(components);
    let self_ref_type_names: Vec<String> = components
        .iter()
        .map(|component| AsPascalCase(component.name()).to_string())
        .collect();
    let methods_by_component: BTreeMap<String, Vec<FunctionInfo>> = components
        .iter()
        .map(|component| {
            (
                component.name().to_string(),
                component.entry_functions().to_vec(),
            )
        })
        .collect();
    let install_functions_by_component: BTreeMap<String, Vec<FunctionInfo>> = components
        .iter()
        .map(|component| {
            (
                component.name().to_string(),
                component.install_functions().to_vec(),
            )
        })
        .collect();
    let local_type_names_by_component: BTreeMap<String, Vec<String>> = components
        .iter()
        .map(|component| {
            (
                component.name().to_string(),
                component.local_type_names().to_vec(),
            )
        })
        .collect();
    let imported_type_paths_by_component: BTreeMap<String, BTreeMap<String, String>> = components
        .iter()
        .map(|component| {
            (
                component.name().to_string(),
                component.imported_type_paths().clone(),
            )
        })
        .collect();
    let provider_router_config = ProviderRouterConfig::builder()
        .methods_by_component(&methods_by_component)
        .install_functions_by_component(&install_functions_by_component)
        .self_ref_type_names(&self_ref_type_names)
        .local_type_names_by_component(&local_type_names_by_component)
        .imported_type_paths_by_component(&imported_type_paths_by_component)
        .build();

    let mut module_items = Vec::new();

    // -------------------------------------------------------------------------
    // Implementation submodule: per-component types that validate code_id + type_index
    // Only generated when code_id is configured.
    // -------------------------------------------------------------------------
    if let Some(parsed_code_id) = code_id {
        let submodule = generate_implementation_components_submodule(
            &package_name,
            &parsed_code_id.pusher_entity,
            parsed_code_id.push_index,
            &parsed_components,
            &package_name,
            Some(&provider_router_config),
        );
        module_items.push(submodule);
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

        let installer_tokens = generate_bound_contract_installer_tokens(
            &type_name,
            &ComponentSubmoduleKind::Implementation {
                contract_name: &package_name,
                pusher_entity: &parsed_code_id.pusher_entity,
                push_index: parsed_code_id.push_index,
            },
            &parsed_components,
            Some(&provider_router_config),
        );

        module_items.push(quote! { #impl_tokens #describe_abi #installer_tokens });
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

        let installer_tokens = generate_bound_contract_installer_tokens(
            &type_name,
            &ComponentSubmoduleKind::Instance {
                instance_name,
                deployer_entity: &parsed.deployer_entity,
                component_index: parsed.component_index,
            },
            &parsed_components,
            Some(&provider_router_config),
        );

        module_items.push(quote! { #instance_type #describe_abi #installer_tokens });

        // Generate instance component submodule using the provider's own
        // component structure (no need for modules.json -- we already know it).
        if !parsed_components.is_empty() {
            let component_submodule = generate_instance_components_submodule(
                instance_name,
                &parsed.deployer_entity,
                parsed.component_index,
                &parsed_components,
                &package_name,
                Some(&provider_router_config),
            );
            module_items.push(component_submodule);
        }
    }

    let cfg_gate = exclude_from_contract_build_cfg();
    quote! {
        /// Provider-side component reference types for this contract.
        ///
        /// This module is `pub(crate)` — external consumers should use the
        /// `instance` and `implementation` re-export modules instead.
        #cfg_gate
        pub(crate) mod component_refs {
            #(#module_items)*
        }
    }
}

// =============================================================================
// Self-Reference Type Generation
// =============================================================================

/// Information about a component for self-ref generation.
#[derive(Clone, Debug, Builder)]
pub(crate) struct SelfRefComponentInfo {
    /// Module name (e.g., "root", "holder", "issuer").
    name: String,
    /// Component type index (role index in the contract).
    component_type_index: u32,
    /// Whether this component has routers (entry points or private functions).
    /// If true, the self-ref type will include embedded router fields.
    has_routers: bool,
    /// Public entry functions for this component.
    entry_functions: Vec<FunctionInfo>,
    /// Install functions for this component.
    install_functions: Vec<FunctionInfo>,
    /// Local type definitions declared in this component module.
    local_type_names: Vec<String>,
    /// Imported type paths keyed by identifier.
    imported_type_paths: BTreeMap<String, String>,
}

impl SelfRefComponentInfo {
    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    pub(crate) fn component_type_index(&self) -> u32 {
        self.component_type_index
    }

    pub(crate) fn has_routers(&self) -> bool {
        self.has_routers
    }

    pub(crate) fn entry_functions(&self) -> &[FunctionInfo] {
        &self.entry_functions
    }

    pub(crate) fn install_functions(&self) -> &[FunctionInfo] {
        &self.install_functions
    }

    pub(crate) fn local_type_names(&self) -> &[String] {
        &self.local_type_names
    }

    pub(crate) fn imported_type_paths(&self) -> &BTreeMap<String, String> {
        &self.imported_type_paths
    }

    pub(crate) fn add_imported_type_path(&mut self, name: String, path: String) {
        self.imported_type_paths.entry(name).or_insert(path);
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
/// pub(crate) mod self_refs {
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
        pub(crate) mod self_refs {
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
    let abi_type_name = format!("{SELF_REFS_MODULE_NAME}::{type_name_str}");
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
    let abi_type_name = format!("{SELF_REFS_MODULE_NAME}::{type_name_str}");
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
                    expected: ::alloc::boxed::Box::new(current_contract),
                    actual: ::alloc::boxed::Box::new(target_contract),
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

        impl ::genie::DelegatedAccessScopeTarget for #type_name {
            fn delegated_access_scope_target(&self) -> ::genie::GvmComponentId {
                (*self).into()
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

// =============================================================================
// Outer-Scope Re-exports
// =============================================================================

/// Context for generating outer-scope re-exports.
#[derive(Builder)]
pub(crate) struct OuterScopeReexportContext {
    /// The contract module identifier (e.g., `token_mock`).
    module_ident: Ident,
    /// Names of configured instances (e.g., `["alpha", "beta"]`).
    instance_names: Vec<String>,
    /// Whether an implementation is configured.
    has_implementation: bool,
    /// Component names for submodule re-exports (e.g., `["root", "holder"]`).
    component_names: Vec<String>,
}

/// Build re-export items for an instance (type and submodule).
fn build_instance_reexport_items(module_ident: &Ident, name: &str) -> Vec<TokenStream2> {
    let type_name = format_ident!("{}", AsPascalCase(name).to_string());
    let submodule_name = format_ident!("{}", name);
    vec![
        quote! { pub use super::#module_ident::component_refs::#type_name; },
        quote! { pub use super::#module_ident::component_refs::#submodule_name; },
    ]
}

/// Generate outer-scope re-exports for consumer ergonomics.
///
/// These re-exports flatten the contract module namespace to make `self_refs`,
/// instance types, and implementation types accessible at the crate root level
/// for convenient imports. `component_refs` is kept `pub(crate)` — external
/// consumers use `instance::*` and `implementation::*` instead.
///
/// # Generated Structure
///
/// ```text
/// // Flatten the contract module namespace
/// pub use token_mock::*;
///
/// // Instance-related re-exports (public API)
/// pub mod instance {
///     pub use super::token_mock::component_refs::Alpha;
///     pub use super::token_mock::component_refs::alpha;
///     // ... more instances
/// }
///
/// // Implementation-related re-exports (public API)
/// pub mod implementation {
///     pub use super::token_mock::component_refs::Implementation;
///     pub use super::token_mock::component_refs::implementation;
/// }
/// ```
pub(crate) fn generate_outer_scope_reexports(ctx: &OuterScopeReexportContext) -> TokenStream2 {
    let module_ident = &ctx.module_ident;

    // Determine if component_refs exists (only when there's metadata)
    let has_component_refs = ctx.has_implementation || !ctx.instance_names.is_empty();

    let cfg_gate = exclude_from_contract_build_cfg();

    let self_refs_reexport = quote! {
        pub(crate) use #module_ident::self_refs;
    };

    let component_refs_reexport = if has_component_refs {
        quote! {
            #cfg_gate
            pub(crate) use #module_ident::component_refs;
        }
    } else {
        quote! {}
    };

    let instance_reexports = if ctx.instance_names.is_empty() {
        quote! {}
    } else {
        let instance_items: Vec<TokenStream2> = ctx
            .instance_names
            .iter()
            .flat_map(|name| build_instance_reexport_items(module_ident, name))
            .collect();

        let instance_cfg_gate = exclude_from_contract_build_cfg();
        quote! {
            #instance_cfg_gate
            /// Instance-related contract reference types.
            ///
            /// This module re-exports instance types and their component submodules
            /// for ergonomic imports.
            pub mod instance {
                #(#instance_items)*
            }
        }
    };

    let implementation_reexports = if !ctx.has_implementation {
        quote! {}
    } else {
        let mut impl_items = Vec::new();

        impl_items.push(quote! {
            pub use super::#module_ident::component_refs::Implementation;
        });

        if !ctx.component_names.is_empty() {
            impl_items.push(quote! {
                pub use super::#module_ident::component_refs::implementation;
            });
        }

        let impl_cfg_gate = exclude_from_contract_build_cfg();
        quote! {
            #impl_cfg_gate
            /// Implementation-related contract reference types.
            ///
            /// This module re-exports the Implementation type and its component submodule
            /// for ergonomic imports.
            pub mod implementation {
                #(#impl_items)*
            }
        }
    };

    quote! {
        #self_refs_reexport
        #component_refs_reexport
        #instance_reexports
        #implementation_reexports
    }
}
