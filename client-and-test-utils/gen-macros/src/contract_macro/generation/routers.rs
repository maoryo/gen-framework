//! Router generation for component method invocation.
//!
//! This module generates the router structures that enable type-safe
//! cross-component communication:
//! - LocalRouter - sync calls to components on the same entity
//! - RemoteRouter - async calls to components on any entity
//! - CallbacksRouter - typed callbacks for private methods

use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};
use syn::{FnArg, PatType, ReturnType, Type};

use crate::attribute_names::{CALLBACK_RESULT_TYPE_IDENT, GVM_ERROR_TYPE_IDENT};
use crate::contract_macro::generation::entry_points::{
    extract_result_ok_type, generate_args_tuple_type,
};
use crate::contract_macro::generation::helpers::{
    extract_non_self_param_names, extract_non_self_params, generate_entry_point_name,
    generate_param_serialization, generate_param_serialization_remote, generate_tuple_type,
    pascal_ident_with_suffix,
};
use crate::contract_macro::types::FunctionInfo;

// =============================================================================
// Router Method Types
// =============================================================================

/// Classification of router method visibility and call semantics.
///
/// Router methods are generated for cross-component communication:
///
/// - `Local*` variants generate synchronous methods for same-entity calls
///   (the caller and callee are on the same entity)
/// - `Remote*` variants generate async futures for cross-entity calls
///   (the caller and callee may be on different entities)
/// - `*Public` variants use `pub` visibility (external access)
/// - `*Crate` variants use `pub(crate)` visibility (internal access only)
pub(crate) enum RouterMethodType {
    /// Local router with pub visibility (sync, same-entity, external access)
    LocalPublic,
    /// Local router with pub(crate) visibility (sync, same-entity, internal only)
    LocalCrate,
    /// Remote router with pub visibility (async, cross-entity, external access)
    RemotePublic,
    /// Remote router with pub(crate) visibility (async, cross-entity, internal only)
    RemoteCrate,
}

// =============================================================================
// Router Method Generation
// =============================================================================

/// Unified router method generator.
pub(crate) fn generate_router_method(
    func: &FunctionInfo,
    module_name: &str,
    method_type: RouterMethodType,
) -> TokenStream2 {
    let method_name = &func.name;
    let method_ident = format_ident!("{}", method_name);
    let output = &func.output;
    // Filter out self parameter - router methods don't need the component's self
    let non_self_inputs = extract_non_self_params(&func.inputs);
    let param_names = extract_non_self_param_names(&func.inputs);
    let entry_point = generate_entry_point_name(module_name, method_name);

    // Use different serialization for remote methods (expect instead of ?)
    let serialized_input = match method_type {
        RouterMethodType::RemotePublic | RouterMethodType::RemoteCrate => {
            generate_param_serialization_remote(&param_names)
        }
        _ => generate_param_serialization(&param_names),
    };

    // Create error context for deserialization with method name
    let error_msg =
        format!("failed to deserialize response from {module_name}::{method_name}: {{:?}}");
    let error_msg = syn::LitStr::new(&error_msg, method_name.span());

    match method_type {
        RouterMethodType::LocalPublic | RouterMethodType::LocalCrate => {
            let visibility = match method_type {
                RouterMethodType::LocalPublic => quote! { pub },
                RouterMethodType::LocalCrate => quote! { pub(crate) },
                _ => unreachable!(),
            };

            // Extract the inner type from Result<T> for the return type
            let inner_type = match output {
                ReturnType::Default => quote! { () },
                ReturnType::Type(_, ty) => extract_result_ok_type(ty),
            };

            // Generate method names
            let method_with_metadata_ident = format_ident!("{}_with_metadata", method_name);
            let method_inner_ident = format_ident!("{}_inner", method_name);

            // Extract just the parameter names for forwarding calls
            let forward_params: Vec<_> = param_names.iter().collect();

            quote! {
                /// Calls the method without metadata.
                #visibility fn #method_ident(&self, #(#non_self_inputs),*) -> genie::CallbackResult<#inner_type> {
                    self.#method_inner_ident(#(#forward_params,)* ::core::option::Option::None)
                }

                /// Calls the method with user-provided metadata (e.g., delegated access).
                #visibility fn #method_with_metadata_ident(&self, #(#non_self_inputs,)* metadata: genie::UserOperationMetadata) -> genie::CallbackResult<#inner_type> {
                    self.#method_inner_ident(#(#forward_params,)* ::core::option::Option::Some(alloc::boxed::Box::new(metadata)))
                }

                fn #method_inner_ident(&self, #(#non_self_inputs,)* metadata: ::core::option::Option<alloc::boxed::Box<genie::UserOperationMetadata>>) -> genie::CallbackResult<#inner_type> {
                    let call_input = #serialized_input;
                    let next_step = genie::NextExecutionStep::SyncCall {
                        component_call: genie::SameEntityComponentCall {
                            component_header: *self.component_id.header(),
                            call_data: genie::FunctionCall::new(#entry_point, call_input),
                            metadata: metadata.map(|b| *b),
                        },
                    };
                    let result = genie::ExecutionContext::yield_execution(next_step)
                        .map_err(|e| {
                            let msg = alloc::format!("Ecall failed: {:?}", e);
                            genie::GvmError::EcallError(genie::GvmErrorDetails::with_code(e as u16, "EcallError", msg))
                        })?;
                    // Return GvmError directly - caller must use .into() or .map_err() to convert to GenieError
                    borsh::from_slice(&result?)
                        .map_err(|e| genie::GvmError::DeserializationError(
                            genie::GvmErrorDetails::new("DeserializationError", alloc::format!(#error_msg, e))
                        ))
                }
            }
        }
        RouterMethodType::RemotePublic | RouterMethodType::RemoteCrate => {
            let visibility = match method_type {
                RouterMethodType::RemotePublic => quote! { pub },
                RouterMethodType::RemoteCrate => quote! { pub(crate) },
                _ => unreachable!(),
            };

            // Extract the inner type from Result<T>
            let inner_type = match output {
                ReturnType::Default => quote! { () },
                ReturnType::Type(_, ty) => extract_result_ok_type(ty),
            };

            // Generate Args tuple type from parameter types (for callback type safety)
            let args_tuple = generate_args_tuple_type(&func.inputs);

            quote! {
                #visibility fn #method_ident(&self, #(#non_self_inputs),*) -> genie::ComponentCallFuture<#inner_type, #args_tuple> {
                    let call_input = #serialized_input;
                    let target = self.component_id;
                    genie::ComponentCallFuture::<#inner_type, #args_tuple>::new(target, #entry_point, call_input)
                }
            }
        }
    }
}

/// Generate router method for local router (sync methods only).
pub(crate) fn generate_local_router_method(func: &FunctionInfo, module_name: &str) -> TokenStream2 {
    generate_router_method(func, module_name, RouterMethodType::LocalPublic)
}

/// Generate router method for remote router (async versions).
pub(crate) fn generate_remote_router_method(
    func: &FunctionInfo,
    module_name: &str,
) -> TokenStream2 {
    generate_router_method(func, module_name, RouterMethodType::RemotePublic)
}

/// Generate private router method for local router with pub(crate) visibility.
pub(crate) fn generate_private_local_router_method(
    func: &FunctionInfo,
    module_name: &str,
) -> TokenStream2 {
    generate_router_method(func, module_name, RouterMethodType::LocalCrate)
}

/// Generate private router method for remote router with pub(crate) visibility.
pub(crate) fn generate_private_remote_router_method(
    func: &FunctionInfo,
    module_name: &str,
) -> TokenStream2 {
    generate_router_method(func, module_name, RouterMethodType::RemoteCrate)
}

// =============================================================================
// Callback Type Classification
// =============================================================================

/// Callback type classification based on first parameter.
pub(crate) enum CallbackType<'a> {
    OnResult(&'a Type),  // CallbackResult<T> parameter
    OnError,             // GvmError parameter
    OnSuccess(&'a Type), // Success value parameter
    Untyped,             // Fallback for edge cases
}

/// Analyze function signature to determine callback type based on first parameter.
///
/// # Detection Strategy
/// - `CallbackResult<T>` is identified by having generic angle-bracketed args AND matching the type name
/// - `GvmError` is identified by the type name (handles paths like `genie::GvmError`)
/// - Everything else is treated as on_success callback
///
/// # Limitation: Type Aliases Not Supported
/// Proc macros operate at the syntax level. Type aliases will not be detected correctly.
pub(crate) fn determine_callback_type(func: &FunctionInfo) -> CallbackType<'_> {
    // Skip Receiver (self) to get the first typed parameter
    let first_typed = func
        .inputs
        .iter()
        .find(|arg| matches!(arg, FnArg::Typed(_)));

    if let Some(FnArg::Typed(PatType { ty, .. })) = first_typed {
        if let Type::Path(type_path) = ty.as_ref()
            && let Some(segment) = type_path.path.segments.last()
        {
            let ident_str = segment.ident.to_string();

            // Check for CallbackResult<T> - must have generic arguments AND match name
            if ident_str == CALLBACK_RESULT_TYPE_IDENT
                && let syn::PathArguments::AngleBracketed(args) = &segment.arguments
                && !args.args.is_empty()
            {
                return CallbackType::OnResult(ty);
            }

            // Check for GvmError (handles genie::GvmError, etc.)
            if ident_str == GVM_ERROR_TYPE_IDENT {
                return CallbackType::OnError;
            }

            // Everything else is on_success
            return CallbackType::OnSuccess(ty);
        }
        return CallbackType::OnSuccess(ty);
    }
    CallbackType::Untyped
}

/// Generate Args tuple type from callback parameters (skipping self and first typed param).
pub(crate) fn generate_callback_args_tuple_type(inputs: &[FnArg]) -> TokenStream2 {
    // First, filter out self to get only typed params
    let typed_params: Vec<_> = inputs
        .iter()
        .filter(|arg| matches!(arg, FnArg::Typed(_)))
        .collect();

    // Skip the first typed param (the callback result/error) and collect remaining types
    let types: Vec<_> = typed_params
        .iter()
        .skip(1)
        .filter_map(|arg| {
            if let FnArg::Typed(PatType { ty, .. }) = arg {
                Some(ty.as_ref())
            } else {
                None
            }
        })
        .collect();

    generate_tuple_type(&types)
}

// =============================================================================
// Callback Field Generation
// =============================================================================

/// Generate callback field declaration for the callbacks router struct.
pub(crate) fn generate_callback_field(func: &FunctionInfo) -> TokenStream2 {
    let field_name = &func.name;
    let args_tuple = generate_callback_args_tuple_type(&func.inputs);

    match determine_callback_type(func) {
        CallbackType::OnResult(result_ty) => {
            let inner_type = extract_result_ok_type(result_ty);
            quote! {
                pub #field_name: genie::TypedOnResultCallback<#inner_type, #args_tuple>
            }
        }
        CallbackType::OnError => {
            quote! {
                pub #field_name: genie::TypedOnErrorCallback<#args_tuple>
            }
        }
        CallbackType::OnSuccess(ty) => {
            quote! {
                pub #field_name: genie::TypedOnSuccessCallback<#ty, #args_tuple>
            }
        }
        CallbackType::Untyped => {
            quote! {
                pub #field_name: genie::EntryPointName
            }
        }
    }
}

/// Generate callback field initialization for the callbacks router constructor.
pub(crate) fn generate_callback_field_init(
    func: &FunctionInfo,
    component_name: &str,
) -> TokenStream2 {
    let field_name = &func.name;
    let entry_point_str = generate_entry_point_name(component_name, field_name);
    let entry_point_lit = syn::LitStr::new(&entry_point_str, field_name.span());
    let args_tuple = generate_callback_args_tuple_type(&func.inputs);

    match determine_callback_type(func) {
        CallbackType::OnResult(result_ty) => {
            let inner_type = extract_result_ok_type(result_ty);
            quote! {
                #field_name: genie::TypedOnResultCallback::<#inner_type, #args_tuple>::new(genie::EntryPointName(#entry_point_lit))
            }
        }
        CallbackType::OnError => {
            quote! {
                #field_name: genie::TypedOnErrorCallback::<#args_tuple>::new(genie::EntryPointName(#entry_point_lit))
            }
        }
        CallbackType::OnSuccess(ty) => {
            quote! {
                #field_name: genie::TypedOnSuccessCallback::<#ty, #args_tuple>::new(genie::EntryPointName(#entry_point_lit))
            }
        }
        CallbackType::Untyped => {
            quote! {
                #field_name: genie::EntryPointName(#entry_point_lit)
            }
        }
    }
}

// =============================================================================
// Router Structure Generation
// =============================================================================

/// Generate the router structure (main, local, remote, callbacks).
pub(crate) fn generate_router_structure(
    component_name: &str,
    router_type: &str, // "Entry" or "Root"
    local_methods: Vec<TokenStream2>,
    remote_methods: Vec<TokenStream2>,
    callbacks_fields: Vec<TokenStream2>,
    callbacks_field_inits: Vec<TokenStream2>,
) -> TokenStream2 {
    let router_name = pascal_ident_with_suffix(component_name, &format!("{router_type}Router"));
    let local_router_name =
        pascal_ident_with_suffix(component_name, &format!("{router_type}LocalRouter"));
    let remote_router_name =
        pascal_ident_with_suffix(component_name, &format!("{router_type}RemoteRouter"));
    let callbacks_router_name =
        pascal_ident_with_suffix(component_name, &format!("{router_type}CallbacksRouter"));

    // Generate callbacks router with public fields for typed callbacks
    let callbacks_router_struct = if !callbacks_fields.is_empty() {
        quote! {
            /// Auto-generated callbacks router exposing typed callbacks for private methods as public fields
            pub struct #callbacks_router_name {
                #(#callbacks_fields,)*
            }

            impl Clone for #callbacks_router_name {
                fn clone(&self) -> Self {
                    *self
                }
            }

            impl Copy for #callbacks_router_name {}

            impl core::fmt::Debug for #callbacks_router_name {
                fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                    f.debug_struct(stringify!(#callbacks_router_name)).finish()
                }
            }

            impl #callbacks_router_name {
                pub fn new() -> Self {
                    Self {
                        #(#callbacks_field_inits,)*
                    }
                }
            }

            impl Default for #callbacks_router_name {
                fn default() -> Self {
                    Self::new()
                }
            }
        }
    } else {
        quote! {
            /// Auto-generated callbacks router (empty - no private methods)
            #[derive(Clone, Copy, Debug, Default)]
            pub struct #callbacks_router_name;

            impl #callbacks_router_name {
                pub fn new() -> Self {
                    Self
                }
            }
        }
    };

    quote! {
        /// Auto-generated local router for this component
        #[derive(Clone, Copy, Debug, borsh::BorshSerialize, borsh::BorshDeserialize)]
        pub struct #local_router_name {
            component_id: genie::GvmComponentId,
        }

        impl #local_router_name {
            pub fn new(component_id: genie::GvmComponentId) -> Self {
                Self { component_id }
            }

            #(#local_methods)*
        }

        /// Auto-generated remote router for this component
        #[derive(Clone, Copy, Debug, borsh::BorshSerialize, borsh::BorshDeserialize)]
        pub struct #remote_router_name {
            component_id: genie::GvmComponentId,
        }

        impl #remote_router_name {
            pub fn new(component_id: genie::GvmComponentId) -> Self {
                Self { component_id }
            }

            #(#remote_methods)*
        }

        #callbacks_router_struct

        /// Auto-generated router for this component
        #[derive(Clone, Debug)]
        pub struct #router_name {
            component_id: genie::GvmComponentId,
            pub local: #local_router_name,
            pub remote: #remote_router_name,
            pub callbacks: #callbacks_router_name,
        }

        impl #router_name {
            pub fn new(component_id: genie::GvmComponentId) -> Self {
                Self {
                    component_id,
                    local: #local_router_name::new(component_id),
                    remote: #remote_router_name::new(component_id),
                    callbacks: #callbacks_router_name::new(),
                }
            }
        }

        // Manual Borsh implementation that skips the callbacks field
        impl borsh::BorshSerialize for #router_name {
            fn serialize<W: borsh::io::Write>(&self, writer: &mut W) -> borsh::io::Result<()> {
                self.component_id.serialize(writer)?;
                self.local.serialize(writer)?;
                self.remote.serialize(writer)?;
                Ok(())
            }
        }

        impl borsh::BorshDeserialize for #router_name {
            fn deserialize_reader<R: borsh::io::Read>(reader: &mut R) -> borsh::io::Result<Self> {
                let component_id = genie::GvmComponentId::deserialize_reader(reader)?;
                let local = #local_router_name::deserialize_reader(reader)?;
                let remote = #remote_router_name::deserialize_reader(reader)?;
                let callbacks = #callbacks_router_name::new();
                Ok(Self { component_id, local, remote, callbacks })
            }
        }
    }
}
