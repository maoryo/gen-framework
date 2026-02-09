use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::{FnArg, ItemTrait, Pat, TraitItem, TraitItemFn};

use crate::type_validation::{
    get_handle_result_statement, verify_and_extract_return_type, verify_first_arg_is_mut_self,
};

/// This function takes the EcallImplementation trait and generates the wrapper functions for the ecalls.
/// It parses the trait definition, extracts each function, and generates corresponding wrapper functions
/// that handle the low-level details of ecall parameter passing and return value handling.
///
/// # Arguments
/// * `input_trait` - The TokenStream containing the EcallImplementation trait definition
///
/// # Returns
/// * A TokenStream containing the generated wrapper functions and supporting code
pub fn generate_ecall_wrappers_from_trait(input_trait: TokenStream2) -> TokenStream2 {
    let input_trait = syn::parse2::<ItemTrait>(input_trait).expect("Expected a trait");
    let wrappers = &input_trait
        .items
        .iter()
        .map(|item| {
            if let TraitItem::Fn(trait_fn) = item {
                generate_ecall_wrapper(trait_fn)
            } else {
                panic!("Expected a function in trait");
            }
        })
        .collect::<Vec<_>>();
    let expanded = quote! {
        use alloc::vec;
        use bytes::Bytes;

        use ecalls::interface::{EcallImplementation, EcallError};
        // Note: StorageValueType is not imported because it's a type alias (Vec<u8>)
        // and return type inference handles it automatically
        use ecalls::types::{ExecutionError, PendingChanges, NextExecutionStep, StorageKeyType};

        use crate::gvm_ecall_implementation::GvmEcallImplementation;
        use user_code_runner::runner::{MemoryAccessor, RegistersInOut, UserCodeRunnerError, REGISTER_INDEX_FOR_RETURN_VALUE_LENGTH, REGISTER_INDEX_FOR_ERROR_CODE, REGISTER_INDEX_FOR_RETURN_VALUE_DATA};
        use tracing::error;

        pub(crate) fn get_ecall_arg(memory_accessor: &mut dyn MemoryAccessor, size: usize, ptr: u32) -> Result<Bytes, UserCodeRunnerError> {
            // Safety: Return empty bytes immediately if size is 0 to avoid dereferencing null pointer
            if size == 0 {
                return Ok(Bytes::new());
            }
            let mut v = vec![0u8; size];
            memory_accessor.read_memory(ptr, size, &mut v)?;
            Ok(Bytes::from(v))
        }

        #(#wrappers)*
    };
    expanded
}

fn generate_ecall_wrapper(input_fn: &TraitItemFn) -> TokenStream2 {
    let fn_name = &input_fn.sig.ident;

    verify_first_arg_is_mut_self(&input_fn.sig.inputs.first());

    // Collect argument names and types
    let fn_args: Vec<_> = input_fn
        .sig
        .inputs
        .iter()
        .filter_map(|arg| {
            match arg {
                FnArg::Typed(pat_type) => {
                    if let Pat::Ident(pat_ident) = &*pat_type.pat {
                        Some(&pat_ident.ident)
                    } else {
                        None
                    }
                }
                _ => None, // Skip 'self' parameters
            }
        })
        .collect();

    let arg_types: Vec<_> = input_fn
        .sig
        .inputs
        .iter()
        .skip(1) // Skip self
        .filter_map(|arg| {
            if let FnArg::Typed(pat_type) = arg {
                Some(&pat_type.ty)
            } else {
                None
            }
        })
        .collect();

    // Validate that the function returns a Result type
    let return_type = verify_and_extract_return_type(input_fn);

    // Convert reference types to owned types for deserialization
    let deserialize_types: Vec<syn::Type> = arg_types
        .iter()
        .map(|ty| {
            // Convert &str to String, but keep other reference inner types
            if let syn::Type::Reference(type_ref) = &***ty {
                // Check if this is &str specifically
                if let syn::Type::Path(type_path) = &*type_ref.elem
                    && type_path.path.is_ident("str")
                {
                    // Convert &str to String for deserialization
                    return syn::parse_quote!(String);
                }
                // For other references like &[u8; 32], use the inner type
                (*type_ref.elem).clone()
            } else {
                (***ty).clone()
            }
        })
        .collect();

    // Generate tuple deserialization for all arguments
    let tuple_deserialization = if fn_args.is_empty() {
        // No arguments - skip deserialization
        quote! {}
    } else {
        // Create tuple field extractions with proper reference conversions
        let tuple_field_extractions =
            fn_args
                .iter()
                .enumerate()
                .zip(arg_types.iter())
                .map(|((i, arg_name), original_ty)| {
                    let index = syn::Index::from(i);
                    // If the original type is a reference, we need to convert
                    if let syn::Type::Reference(_) = &***original_ty {
                        quote! {
                            let #arg_name = &args_tuple.#index;
                        }
                    } else {
                        quote! {
                            let #arg_name = args_tuple.#index;
                        }
                    }
                });

        // Deserialize arguments as a tuple (using owned types)
        quote! {
            let args_len = registers.fn_args_registers[0] as usize;
            let args_ptr = registers.fn_args_registers[1] as u32;
            let args_bytes = match get_ecall_arg(memory_accessor, args_len, args_ptr) {
                Ok(bytes) => bytes,
                Err(e) => {
                    error!("Failed to get ecall argument: {e}");
                    registers.fn_args_registers[REGISTER_INDEX_FOR_RETURN_VALUE_LENGTH] = 0;
                    registers.fn_args_registers[REGISTER_INDEX_FOR_ERROR_CODE] = EcallError::InternalError as i32;
                    return;
                }
            };

            let args_tuple: (#(#deserialize_types,)*) = match borsh::from_slice(&args_bytes) {
                Ok(tuple) => tuple,
                Err(_) => {
                    error!("Failed to deserialize argument tuple");
                    registers.fn_args_registers[REGISTER_INDEX_FOR_RETURN_VALUE_LENGTH] = 0;
                    registers.fn_args_registers[REGISTER_INDEX_FOR_ERROR_CODE] = EcallError::InternalError as i32;
                    return;
                }
            };

            #(#tuple_field_extractions)*
        }
    };

    let result_var = if return_type.is_some() {
        syn::Ident::new("result", proc_macro2::Span::call_site())
    } else {
        syn::Ident::new("_", proc_macro2::Span::call_site())
    };

    let result_assignment = get_handle_result_statement(&return_type);
    let wrapper_name = syn::Ident::new(
        &format!("{fn_name}_wrapper"),
        proc_macro2::Span::call_site(),
    );

    let expanded = quote! {
        // Auto-generated wrapper function
        pub fn #wrapper_name(
            ecall_implementation: &mut GvmEcallImplementation,
            memory_accessor: &mut dyn MemoryAccessor,
            registers: &mut RegistersInOut,
        ) {
            #tuple_deserialization

            let gas = match memory_accessor.get_gas() {
                Ok(gas) => gas,
                Err(e) => {
                    error!("Failed to get gas from memory accessor: {e}");
                    registers.fn_args_registers[REGISTER_INDEX_FOR_RETURN_VALUE_LENGTH] = 0;
                    registers.fn_args_registers[REGISTER_INDEX_FOR_ERROR_CODE] = EcallError::InternalError as i32;
                    return;
                }
            };
            ecall_implementation.set_remaining_gas(gas);
            let is_error = ecall_implementation.#fn_name(#(#fn_args),*);
            match is_error {
                Ok(#result_var) => {
                    #result_assignment
                }
                Err(e) => {
                    registers.fn_args_registers[REGISTER_INDEX_FOR_RETURN_VALUE_LENGTH] = 0;
                    registers.fn_args_registers[REGISTER_INDEX_FOR_ERROR_CODE] = e as i32;
                }
            }
        }
    };

    expanded
}

#[cfg(test)]
mod tests {
    use super::*;
    use quote::quote;

    // Mock VM types for testing
    #[expect(dead_code)]
    struct Riscv32Vm {
        registers: [i32; 32],
        mem: MockMemory,
    }

    struct MockMemory;

    impl MockMemory {
        #[expect(dead_code)]
        fn set_mem(&self, _addr: usize, _data: &[u8]) {
            // Mock implementation
        }
    }

    #[test]
    fn test_ecall_macro_generates_correct_wrapper_signature() {
        // Define a test function with the ecall attribute
        let input_fn: TokenStream2 = quote! {
            trait TestEcallImplementation {
                fn test_function(
                    &mut self,
                    key: &str,
                    value: Vec<u8>,
                ) -> Result<String, EcallError> {
                    Ok("success".to_string())
                }
            }
        };

        // Apply the ecall macro
        let item = quote! { #input_fn };
        let result = generate_ecall_wrappers_from_trait(item);

        // Parse the result back to check the generated wrapper
        let generated_code = result.to_string();
        let formatted = prettyplease::unparse(
            &syn::parse_file(&generated_code).expect("Failed to parse generated code"),
        );

        println!("Formatted output:\n{formatted}");

        // Check that the wrapper function name is generated correctly
        assert!(generated_code.contains("test_function_wrapper"));
    }

    #[test]
    fn test_ecall_macro_generates_correct_wrapper_no_args() {
        let input_fn: TokenStream2 = quote! {
            pub trait EcallImplementation {
                fn ecall_debug_message(&mut self) -> Result<(), EcallError>;
            }
        };
        let item = quote! { #input_fn };
        let result = generate_ecall_wrappers_from_trait(item);
        let generated_code = result.to_string();
        println!("Generated code:\n{generated_code}");
        let formatted = prettyplease::unparse(
            &syn::parse_file(&generated_code).expect("Failed to parse generated code"),
        );
        println!("Formatted output:\n{formatted}");
        assert!(generated_code.contains("ecall_debug_message_wrapper"));
        assert!(!formatted.contains("a0"));
    }

    #[test]
    fn test_ecall_macro_with_unit_return_type() {
        // Define a test function that returns Result<(), E>
        let input_fn: TokenStream2 = quote! {
            trait TestEcallImplementation {
                fn test_function_unit(
                &mut self,
                key: &str,
            ) -> Result<(), EcallError> {
                Ok(())
            }
        }
        };

        // Apply the ecall macro
        let item = quote! { #input_fn };
        let result = generate_ecall_wrappers_from_trait(item);

        // Parse the result back to check the generated wrapper
        let generated_code = result.to_string();
        println!("Generated code:\n{generated_code}");
        let formatted = prettyplease::unparse(
            &syn::parse_file(&generated_code).expect("Failed to parse generated code"),
        );

        println!("Formatted output for unit return:\n{formatted}");

        // Check that the wrapper function name is generated correctly
        assert!(generated_code.contains("test_function_unit_wrapper"));
    }

    #[test]
    #[should_panic(expected = "Second generic argument must be EcallError")]
    fn test_ecall_macro_without_correct_error_type() {
        // Define a test function that doesn't return a Result
        let input_fn: TokenStream2 = quote! {
            trait TestEcallImplementation {
                fn test_function_no_result(
                    &mut self,
                    key: &str,
                ) -> Result<(), Error> {
                    ()
                }
            }
        };

        // Apply the ecall macro - this should panic
        let item = quote! { #input_fn };
        let _result = generate_ecall_wrappers_from_trait(item);
    }
    #[test]
    fn test_ecall_macro_many_args_without_return_type() {
        // With tuple serialization, we no longer have argument count limitations
        let input_fn: TokenStream2 = quote! {
            trait TestEcallImplementation {
                fn test_function_no_result(
                    &mut self,
                    key: &str,
                    key2: &str,
                    key3: &str,
                    key4: &str,
                    key5: &str,
                ) -> Result<(), EcallError> {
                    ()
                }
            }
        };

        let item = quote! { #input_fn };
        let result = generate_ecall_wrappers_from_trait(item);
        let generated_code = result.to_string();

        // Should generate successfully without panicking
        assert!(generated_code.contains("test_function_no_result_wrapper"));
        assert!(generated_code.contains("args_tuple"));
    }

    #[test]
    fn test_ecall_macro_many_args_with_return_type() {
        // With tuple serialization, we no longer have argument count limitations
        let input_fn: TokenStream2 = quote! {
            trait TestEcallImplementation {
                fn test_function(
                    &mut self,
                    key: &str,
                    key2: &str,
                    key3: &str,
                    key4: &str,
                    key5: &str,
                ) -> Result<String, EcallError> {
                    Ok("success".to_string())
                }
            }
        };

        let item = quote! { #input_fn };
        let result = generate_ecall_wrappers_from_trait(item);
        let generated_code = result.to_string();

        // Should generate successfully without panicking
        assert!(generated_code.contains("test_function_wrapper"));
        assert!(generated_code.contains("args_tuple"));
    }

    #[test]
    #[should_panic(expected = "Function must return a Result type")]
    fn test_ecall_macro_without_result_return_type() {
        // Define a test function that doesn't return a Result
        let input_fn: TokenStream2 = quote! {
            trait TestEcallImplementation {
            fn test_function_no_result(
                &mut self,
                    key: &str,
                ) -> () {
                    ()
                }
            }
        };

        // Apply the ecall macro - this should panic
        let item = quote! { #input_fn };
        let _result = generate_ecall_wrappers_from_trait(item);
    }

    #[test]
    fn test_trait_macro_generates_correct_interface() {
        let input_trait: TokenStream2 = quote! {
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
        let item = quote! { #input_trait };
        let result = generate_ecall_wrappers_from_trait(item);
        let generated_code = result.to_string();
        println!("Generated code:\n{generated_code}");
        let formatted = prettyplease::unparse(
            &syn::parse_file(&generated_code).expect("Failed to parse generated code"),
        );
        println!("Formatted output:\n{formatted}");
        assert!(generated_code.contains("test_function_wrapper"));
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
                ) -> Result<Option<StorageValueType>, EcallError>;
                // Check if a key exists in storage
                fn ecall_storage_exists(&mut self, key: &StorageKeyType) -> Result<bool, EcallError>;
            }
        };
        let item = quote! { #input_fn };
        let result = generate_ecall_wrappers_from_trait(item.clone());
        let generated_code = result.to_string();
        println!("Generated code:\n{generated_code}");
        let formatted = prettyplease::unparse(
            &syn::parse_file(&generated_code).expect("Failed to parse generated code"),
        );
        println!("Formatted output:\n{formatted}");
        assert!(generated_code.contains("ecall_debug_message_wrapper"));
        assert!(generated_code.contains("ecall_storage_get_wrapper"));
        assert!(generated_code.contains("ecall_storage_exists_wrapper"));
        assert!(generated_code.contains("args_tuple"));
    }
}
