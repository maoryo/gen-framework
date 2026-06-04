use heck::AsUpperCamelCase;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::{FnArg, ItemTrait, TraitItem, TraitItemFn, Type};

use crate::type_validation::verify_and_extract_return_type;

/// This function takes the EcallImplementation trait and generates the user-side stub functions for the ecalls.
/// It parses the trait definition, extracts each function, and generates corresponding stub functions
/// that handle the low-level details of ecall parameter passing and return value handling.
///
/// # Arguments
/// * `input_trait` - The TokenStream containing the EcallImplementation trait definition
///
/// # Returns
/// * A TokenStream containing the generated stub functions and supporting code
pub fn generate_user_side_stubs_from_trait(input_trait: TokenStream2) -> TokenStream2 {
    let parsed_trait = syn::parse2::<ItemTrait>(input_trait).expect("Expected a trait");
    let stubs = &parsed_trait
        .items
        .iter()
        .map(|item| {
            if let TraitItem::Fn(trait_fn) = item {
                generate_user_side_interface(trait_fn)
            } else {
                panic!("Expected a function in trait");
            }
        })
        .collect::<Vec<_>>();
    let expanded = quote! {
        use compatibility::prelude::{vec, vec::Vec};

        use ecalls::{
            interface::EcallError,
            types::{ComponentCallResult, ExecutionError, NextExecutionStep, PendingChanges, StorageKeyType, VmBytes},
        };
        #[cfg(target_arch = "riscv32")]
        use ecalls::interface::EcallCode;

        // Must match ECALL_DATA_SIZE_BYTES in metacomputer/execution/gvm/transpiler/src/layout.rs!
        #[cfg(target_arch = "riscv32")]
        const ECALL_MAX_RETURN_SIZE: usize = 0x10000; // 64KB

        // SAFETY: This static mutable buffer is safe to use because:
        // 1. RISC-V contracts execute single-threaded - no concurrent access is possible
        // 2. Ecalls are synchronous - buffer contents are consumed before the next ecall
        // 3. The buffer is placed in the dedicated .ecall_data linker section with fixed 64KB size
        // 4. All access is scoped within a single ecall invocation
        #[cfg(target_arch = "riscv32")]
        #[expect(unsafe_code)]
        #[unsafe(link_section = ".ecall_data")]
        static mut ECALL_DATA_BUF: [u8; ECALL_MAX_RETURN_SIZE] = [0u8; ECALL_MAX_RETURN_SIZE];

        pub struct EcallClient;

        impl EcallClient {
            #(#stubs)*
        }
    };
    expanded
}

fn generate_user_side_interface(input_fn: &TraitItemFn) -> TokenStream2 {
    let fn_name = &input_fn.sig.ident;
    let ecall_code = AsUpperCamelCase(&input_fn.sig.ident.to_string()).to_string();
    let fn_args_with_type = input_fn.sig.inputs.iter().skip(1).cloned();
    let ecall_code_ident = syn::Ident::new(&ecall_code, proc_macro2::Span::call_site());

    // Collect argument names for tuple serialization
    let arg_names: Vec<_> = input_fn
        .sig
        .inputs
        .iter()
        .skip(1) // Skip self argument
        .filter_map(|arg| {
            if let FnArg::Typed(pat_type) = arg {
                Some(&pat_type.pat)
            } else {
                None
            }
        })
        .collect();

    // Generate tuple serialization for all arguments
    let args_serialization = if arg_names.is_empty() {
        // No arguments - empty tuple
        quote! {
            let _serialized_args: Vec<u8> = vec![];
            #[cfg(target_arch = "riscv32")]
            let args_len = 0u32;
            #[cfg(target_arch = "riscv32")]
            let args_ptr = 0u32;
        }
    } else {
        // Serialize all arguments as a tuple
        quote! {
            let args_tuple = (#(&#arg_names,)*);
            let serialized_args = borsh::to_vec(&args_tuple)
                .map_err(|_| EcallError::InternalError)?;
            #[cfg(target_arch = "riscv32")]
            let args_len = serialized_args.len() as u32;
            #[cfg(target_arch = "riscv32")]
            let args_ptr = serialized_args.as_ptr() as u32;
            #[cfg(not(target_arch = "riscv32"))]
            drop(serialized_args);
        }
    };

    let return_type = verify_and_extract_return_type(input_fn);
    let (result_prepare_assignment, result_asm_statement, return_handling_statement) =
        get_result_prepare_and_asm_statement(&return_type);

    let full_return_type = input_fn.sig.output.clone();

    // The trait method may be `async` (e.g. `storage_get`), but the user-side
    // stub is intentionally sync: contract code runs single-threaded on RISC-V
    // with no async runtime, and the ecall is a synchronous instruction. The
    // `async` keyword is therefore dropped here.
    let expanded = quote! {
        pub fn #fn_name(#(#fn_args_with_type),*) #full_return_type {
            #args_serialization
            #result_prepare_assignment
            #[cfg(target_arch = "riscv32")]
            #[expect(unsafe_code)]
            // SAFETY: ecalls are safe to call from user code.
            unsafe {
                const ECALL_CODE: i32 = EcallCode::#ecall_code_ident as i32;
                core::arch::asm!(
                    "ecall",
                    in("a7") ECALL_CODE,
                    in("a0") args_len,
                    in("a1") args_ptr,
                    #result_asm_statement
                );
            }
            #return_handling_statement
        }
    };
    expanded
}

fn get_result_prepare_and_asm_statement(
    return_type: &Option<Box<Type>>,
) -> (TokenStream2, TokenStream2, TokenStream2) {
    match return_type {
        Some(boxed_type) => {
            let rust_type = &**boxed_type;
            let result_prepare_assignment = quote! {
                #[cfg(target_arch = "riscv32")]
                let mut return_size = ECALL_MAX_RETURN_SIZE;
                #[cfg(target_arch = "riscv32")]
                let mut return_data_ptr = core::ptr::addr_of_mut!(ECALL_DATA_BUF) as u32;
            };
            let result_asm_statement = quote! {
                // TODO: support return without serialization for simple or known types
                // https://linear.app/genlabs/issue/GF-179/support-return-without-serialization-for-simple-or-known-types
                inout("a5") return_size,
                inout("a6") return_data_ptr
            };
            let return_handling_statement = quote! {
                #[cfg(target_arch = "riscv32")]
                {
                    if return_size > ECALL_MAX_RETURN_SIZE {
                        return Err(EcallError::ReturnSizeTooLarge);
                    }
                    match EcallError::try_from(return_data_ptr) {
                        Ok(error_code) => {
                            Err(error_code)
                        }
                        Err(_) => {
                            #[expect(unsafe_code)]
                            // SAFETY: return_data_ptr points to the .ecall_data section buffer,
                            // and return_size has been validated to be <= ECALL_MAX_RETURN_SIZE.
                            let return_data = unsafe {
                                core::slice::from_raw_parts(return_data_ptr as *const u8, return_size)
                            };
                            let return_val: #rust_type = borsh::from_slice(return_data)
                                .map_err(|_| EcallError::InternalError)?;
                            Ok(return_val)
                        }
                    }
                }
                #[cfg(not(target_arch = "riscv32"))]
                {
                    Err(EcallError::InternalError)
                }
            };
            (
                result_prepare_assignment,
                result_asm_statement,
                return_handling_statement,
            )
        }
        None => (quote! {}, quote! {}, quote! {Ok(())}),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use quote::quote;

    #[test]
    fn test_ecall_stub_macro_generates_correct_interface() {
        let input_fn: TokenStream2 = quote! {
            trait TestEcallImplementation {
                fn test_function(
                    &mut self,
                    key: &str,
                    value: Vec<u8>,
                ) -> Result<(Vec<u8>), EcallError> {
                    Ok(value)
                }
            }
        };
        let item = quote! { #input_fn };
        let result = generate_user_side_stubs_from_trait(item);
        let generated_code = result.to_string();
        println!("Generated code:\n{generated_code}");
        let formatted = prettyplease::unparse(
            &syn::parse_file(&generated_code).expect("Failed to parse generated code"),
        );
        println!("Formatted output:\n{formatted}");
        assert!(generated_code.contains("test_function"));
        assert!(generated_code.contains("TestFunction"));
        assert!(generated_code.contains("a6"));
        assert!(formatted.contains(" -> Result<(Vec<u8>), EcallError> "));
    }
    #[test]
    fn test_ecall_stub_macro_generates_correct_interface_no_return() {
        let input_fn: TokenStream2 = quote! {
            trait TestEcallImplementation {
                fn test_function(
                    &mut self,
                    key: &str,
                    value: Vec<u8>,
                ) -> Result<(), EcallError> {
                    Ok(())
                }
            }
        };
        let item = quote! { #input_fn };
        let result = generate_user_side_stubs_from_trait(item);
        let generated_code = result.to_string();
        println!("Generated code:\n{generated_code}");
        let formatted = prettyplease::unparse(
            &syn::parse_file(&generated_code).expect("Failed to parse generated code"),
        );
        println!("Formatted output:\n{formatted}");
        assert!(generated_code.contains("test_function"));
        assert!(generated_code.contains("TestFunction"));
        assert!(!generated_code.contains("a6"));
    }

    #[test]
    fn test_ecall_macro_generates_correct_wrapper_signature_for_ecall_implementation() {
        let input_fn: TokenStream2 = quote! {
            pub trait EcallImplementation {
                // Execution-continuing ecalls

                // Emit a log message
                fn ecall_debug_message(&mut self, msg: &str) -> Result<(), EcallError>;
                // Retrieve a value from storage. If the key doesn't exist, return None
                fn ecall_storage_get(
                    &mut self,
                    key: &StorageKeyType,
                ) -> Result<Option<VmBytes>, EcallError>;
                // Check if a key exists in storage
                fn ecall_storage_exists(&mut self, key: &StorageKeyType) -> Result<bool, EcallError>;
            }
        };
        let item = quote! { #input_fn };
        let stub_result = generate_user_side_stubs_from_trait(item);
        let stub_generated_code = stub_result.to_string();
        println!("Stub generated code:\n{stub_generated_code}");
        let stub_formatted = prettyplease::unparse(
            &syn::parse_file(&stub_generated_code).expect("Failed to parse generated code"),
        );
        println!("Stub formatted output:\n{stub_formatted}");
        assert!(stub_generated_code.contains("ecall_debug_message"));
        assert!(stub_generated_code.contains("ecall_storage_get"));
        assert!(stub_generated_code.contains("ecall_storage_exists"));
    }
}
