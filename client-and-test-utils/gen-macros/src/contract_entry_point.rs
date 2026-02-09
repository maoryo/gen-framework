use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::{FnArg, PatType};

/// Generate argument deserialization for FunctionInfo
///
/// # Arguments
/// * `inputs` - The function arguments to deserialize
/// * `entry_point_name` - The name of the entry point (for error messages)
/// * `module_name` - The name of the module/contract (for error messages)
///
/// Always deserializes as a tuple for consistency, regardless of parameter count.
/// On deserialization failure, yields execution with `ExecutionError::BadParameters`.
pub(crate) fn get_arg_deserialization_from_function_info(
    inputs: &[FnArg],
    entry_point_name: &syn::LitStr,
    module_name: &syn::LitStr,
) -> TokenStream2 {
    // Extract parameter types and names for deserialization
    let mut param_types = Vec::new();
    let mut param_names = Vec::new();

    for input in inputs {
        if let FnArg::Typed(PatType { pat, ty, .. }) = input {
            param_types.push(ty);
            param_names.push(pat);
        }
    }

    // Generate argument deserialization - always use tuple, even for 0 or 1 params
    let tuple_type = quote! { (#(#param_types),*) };
    let tuple_pattern = quote! { (#(#param_names),*) };

    quote! {
        // Validate input parameters before unsafe operations
        if arg_len < 0 {
            let error_msg = format!(
                "{}::{}: arg_len is negative",
                #module_name,
                #entry_point_name
            );
            genie::ExecutionContext::panic_during_initialization(&error_msg);
        }

        if arg_bytes.is_null() {
            let error_msg = format!(
                "{}::{}: arg_bytes is null",
                #module_name,
                #entry_point_name
            );
            genie::ExecutionContext::panic_during_initialization(&error_msg);
        }

        // Check for potential overflow/wrapping in address calculation
        let arg_len_usize = arg_len as usize;
        if arg_len_usize > isize::MAX as usize {
            let error_msg = format!(
                "{}::{}: arg_len too large",
                #module_name,
                #entry_point_name
            );
            genie::ExecutionContext::panic_during_initialization(&error_msg);
        }

        // Safety: We've validated arg_len is non-negative and arg_bytes is not null
        // and that arg_len_usize won't cause overflow in address calculation
        // https://linear.app/genlabs/issue/SEC-13/security-arbitrators-approval-unsafe-code-in-parameter-passing-to
        let input_bytes = unsafe {
            core::slice::from_raw_parts(arg_bytes, arg_len_usize)
        };

        let #tuple_pattern: #tuple_type = match borsh::BorshDeserialize::try_from_slice(input_bytes) {
            Ok(args) => args,
            Err(err) => {
                let error_msg = format!(
                    "{}::{}: Failed to deserialize function arguments: {err}",
                    #module_name,
                    #entry_point_name
                );
                // TODO(GVM-489): https://linear.app/genlabs/issue/GVM-489/make-all-errors-in-sync-calls-soft-errors-instead-of-reverting
                // We should yield an error instead of panicking?
                genie::ExecutionContext::panic_during_initialization(&error_msg);
            }
        };
    }
}
