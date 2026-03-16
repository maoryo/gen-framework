//! Entry point generation for FFI wrappers.
//!
//! This module generates the `extern "C"` entry point functions that the GVM
//! runtime calls to execute contract methods. It handles:
//! - Result processing (serialization, error handling, yielding)
//! - Async future polling and completion
//! - Storage saving for mutable methods

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::{FnArg, Ident, PatType, Type};

use crate::attribute_names::{CALLBACK_RESULT_TYPE_IDENT, RESULT_TYPE_IDENT};
use crate::contract_macro::generation::helpers::generate_tuple_type;
use crate::contract_macro::types::StructField;

// =============================================================================
// Yield Error Handling Helpers
// =============================================================================

/// Generate code to yield execution with a call result and handle yield errors.
fn generate_yield_finish(call_result: TokenStream2, error_context: &str) -> TokenStream2 {
    let error_msg = syn::LitStr::new(
        &format!("> error yielding execution{error_context}"),
        proc_macro2::Span::call_site(),
    );
    quote! {
        match genie::ExecutionContext::yield_execution(genie::NextExecutionStep::Finish {
            call_result: #call_result,
        }) {
            Ok(_) => 0,
            Err(_) => {
                genie::ExecutionContext::debug_message(#error_msg);
                1
            }
        }
    }
}

/// Generate code to yield a successful result and handle yield errors.
fn generate_yield_success(call_result: TokenStream2, error_context: &str) -> TokenStream2 {
    generate_yield_finish(quote! { Ok((#call_result).into()) }, error_context)
}

/// Generate code to yield an error result and handle yield errors.
fn generate_yield_error(error_expr: TokenStream2, error_context: &str) -> TokenStream2 {
    generate_yield_finish(quote! { Err(#error_expr) }, error_context)
}

// =============================================================================
// Result Processing
// =============================================================================

/// Generate the common result processing code (serialization, yielding, error handling).
/// This handles the Result<T> returned by both sync and async functions.
pub(crate) fn generate_result_processing() -> TokenStream2 {
    let yield_success = generate_yield_success(quote! { return_value }, "");
    let yield_error = generate_yield_error(quote! { e.into() }, " (error path)");

    quote! {
        match res {
            Ok(res) => {
                match borsh::to_vec(&res) {
                    Ok(return_value) => {
                        #yield_success
                    }
                    Err(_) => {
                        genie::ExecutionContext::debug_message(
                            "> error serializing return value",
                        );
                        1
                    }
                }
            }
            Err(e) => {
                genie::ExecutionContext::debug_message(
                    format!("> function returned an error: {:?}", e).as_str(),
                );
                #yield_error
            }
        }
    }
}

/// Generate result processing for install/deploy that returns Result<Self>.
/// This saves all fields of the returned Self to storage, then returns Ok(()).
pub(crate) fn generate_result_processing_with_self_save(
    struct_fields: &[StructField],
) -> TokenStream2 {
    // Generate save statement: either save entire struct or nothing for unit structs
    let save_self_stmt = if struct_fields.is_empty() {
        quote! {}
    } else {
        quote! {
            genie::prelude::Storage::save_self(&instance)?;
        }
    };

    let yield_success = generate_yield_success(quote! { return_value }, "");
    let yield_save_error = generate_yield_error(quote! { e.into() }, " (save error path)");
    let yield_error = generate_yield_error(quote! { e.into() }, " (error path)");

    quote! {
        match res {
            Ok(instance) => {
                // Save the entire returned Self to storage using whole-struct optimization
                let save_result: genie::Result<()> = (|| {
                    #save_self_stmt
                    Ok(())
                })();

                match save_result {
                    Ok(()) => {
                        // Return Ok(()) to the caller since fields are saved
                        match borsh::to_vec(&()) {
                            Ok(return_value) => {
                                #yield_success
                            }
                            Err(_) => {
                                genie::ExecutionContext::debug_message(
                                    "> error serializing return value",
                                );
                                1
                            }
                        }
                    }
                    Err(e) => {
                        genie::ExecutionContext::debug_message(
                            format!("> error saving component state: {:?}", e).as_str(),
                        );
                        #yield_save_error
                    }
                }
            }
            Err(e) => {
                genie::ExecutionContext::debug_message(
                    format!("> function returned an error: {:?}", e).as_str(),
                );
                #yield_error
            }
        }
    }
}

// =============================================================================
// Async Result Handling
// =============================================================================

/// Generate the common async result handling code (future polling and result processing).
pub(crate) fn generate_async_result_handling(
    entry_point_name: &Ident,
    module_name: &str,
    final_cleanup: TokenStream2,
) -> TokenStream2 {
    generate_async_result_handling_inner(
        entry_point_name,
        module_name,
        final_cleanup,
        generate_result_processing(),
    )
}

/// Generate async result handling for install/deploy with Result<Self> return.
pub(crate) fn generate_async_result_handling_with_self_save(
    entry_point_name: &Ident,
    module_name: &str,
    struct_fields: &[StructField],
) -> TokenStream2 {
    // No additional cleanup for install/deploy - fields are saved in result_processing
    generate_async_result_handling_inner(
        entry_point_name,
        module_name,
        quote! {},
        generate_result_processing_with_self_save(struct_fields),
    )
}

/// Inner implementation for async result handling.
fn generate_async_result_handling_inner(
    entry_point_name: &Ident,
    module_name: &str,
    final_cleanup: TokenStream2,
    result_processing: TokenStream2,
) -> TokenStream2 {
    let entry_point_name_str =
        syn::LitStr::new(&entry_point_name.to_string(), entry_point_name.span());
    let module_name_str = syn::LitStr::new(module_name, entry_point_name.span());
    quote! {
        let waker = noop_waker_ref();
        let mut cx = Context::from_waker(waker);
        pin_mut!(fut);

        match fut.as_mut().poll(&mut cx) {
            Poll::Ready(res) => {
                // Final cleanup (storage save for &mut self methods)
                // Uses self-pointer to avoid borrow issues with the async future
                #final_cleanup
                genie::ExecutionContext::debug_message(
                    &format!("> {}::{} tear down execution context", #module_name_str, #entry_point_name_str),
                );
                #result_processing
            }
            Poll::Pending => {
                genie::ExecutionContext::debug_message(
                    "> future returned Pending, aborting",
                );
                1
            }
        }
    }
}

// =============================================================================
// Type Extraction Helpers
// =============================================================================

/// Extract the success type T from `Result<T>`/`Result<T, E>`/`CallbackResult<T>`.
/// Returns the type itself if it's not a recognized Result wrapper.
pub(crate) fn extract_result_ok_type(ty: &Type) -> TokenStream2 {
    if let Type::Path(type_path) = ty
        && let Some(segment) = type_path.path.segments.last()
    {
        let ident_str = segment.ident.to_string();
        let is_result_like =
            ident_str == RESULT_TYPE_IDENT || ident_str == CALLBACK_RESULT_TYPE_IDENT;

        if is_result_like
            && let syn::PathArguments::AngleBracketed(args) = &segment.arguments
            && let Some(syn::GenericArgument::Type(ok_type)) = args.args.first()
        {
            return quote! { #ok_type };
        }
    }
    quote! { #ty }
}

/// Generate a tuple type from function parameter types, optionally skipping the first N params.
/// E.g., (bool, AmountInSubunits) for parameters `should_error: bool, amount: AmountInSubunits`
pub(crate) fn generate_tuple_type_from_params(inputs: &[FnArg], skip: usize) -> TokenStream2 {
    let types: Vec<_> = inputs
        .iter()
        .skip(skip)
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

/// Generate Args tuple type from all function parameters (for remote method callbacks).
pub(crate) fn generate_args_tuple_type(inputs: &[FnArg]) -> TokenStream2 {
    generate_tuple_type_from_params(inputs, 0)
}
