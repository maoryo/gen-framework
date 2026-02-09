use proc_macro2::TokenStream as TokenStream2;
use quote::{ToTokens, quote};
use syn::{FnArg, GenericArgument, PathArguments, ReturnType, TraitItemFn, Type};

/// Check if a type is a specific type by comparing token streams
pub(crate) fn is_type<T: ToTokens>(ty: &Type, expected_type: T) -> bool {
    let ty_tokens = quote::quote!(#ty);
    let expected_tokens = quote::quote!(#expected_type);
    ty_tokens.to_string() == expected_tokens.to_string()
}

/// Check if a type is a Result type
pub(crate) fn is_result_type(ty: &Type) -> bool {
    let Type::Path(type_path) = ty else {
        return false;
    };

    let Some(first_segment) = type_path.path.segments.first() else {
        return false;
    };

    first_segment.ident == "Result"
}

/// Check if a type is a unit type (empty tuple)
pub(crate) fn is_unit_type(ty: &Type) -> bool {
    let Type::Tuple(tuple) = ty else {
        return false;
    };

    tuple.elems.is_empty()
}

/// Extract the first generic argument from a Result type
/// Returns None only for Result<(), EcallError> (unit type)
/// Panics for all other invalid cases
pub(crate) fn extract_result_inner_type(ty: &Type) -> Option<Type> {
    // First check if it's a Result type
    if !is_result_type(ty) {
        panic!("Expected a Result type, got non-path type");
    }

    let Type::Path(type_path) = ty else {
        panic!("Expected a Result type, got non-path type");
    };

    let Some(last_segment) = type_path.path.segments.last() else {
        panic!("Result type must have path segments");
    };

    let PathArguments::AngleBracketed(args) = &last_segment.arguments else {
        panic!("Result type must have angle-bracketed generic arguments");
    };

    if args.args.len() != 2 {
        panic!("Result type must have exactly 2 generic type parameters");
    }

    let GenericArgument::Type(error_ty) = &args.args[1] else {
        panic!("Second generic argument must be a type");
    };

    if !is_type(error_ty, quote!(EcallError)) {
        panic!("Second generic argument must be EcallError");
    }

    let GenericArgument::Type(inner_ty) = &args.args[0] else {
        panic!("First generic argument must be a type");
    };

    // Check if it's a unit type - if so, return None
    if is_unit_type(inner_ty) {
        None
    } else {
        Some(inner_ty.clone())
    }
}

pub(crate) fn verify_first_arg_is_mut_self(first_arg: &Option<&FnArg>) {
    match first_arg {
        Some(FnArg::Receiver(receiver)) => {
            if receiver.mutability.is_some() {
                return;
            }
        }
        Some(_) => {
            panic!("First argument must be &mut self");
        }
        None => {
            panic!("First argument must be &mut self");
        }
    }
    panic!("First argument must be &mut self");
}

pub(crate) fn verify_and_extract_return_type(input_fn: &TraitItemFn) -> Option<Box<Type>> {
    // Validate that the function returns a Result type
    let return_type = &input_fn.sig.output;

    let (inner_type, is_unit) = match return_type {
        ReturnType::Default => {
            panic!("Function must return a Result type, got ()");
        }
        ReturnType::Type(_, ty) => {
            // Example of using is_type function for type checking
            // let is_empty_result = is_type(ty, quote!(Result<(), String>));
            // let is_str_result = is_type(ty, quote!(Result<String, String>));

            if !is_result_type(ty) {
                panic!("Function must return a Result type");
            }

            // Extract the inner type from Result<T, E>
            // extract_result_inner_type now panics for invalid cases and returns None only for unit types
            match extract_result_inner_type(ty) {
                Some(inner_ty) => {
                    let is_unit = is_unit_type(&inner_ty);
                    (Some(Box::new(inner_ty)), is_unit)
                }
                None => {
                    // This means it's Result<(), EcallError> - unit type
                    (None, true)
                }
            }
        }
    };

    // Set inner_type to None if it's unit ()
    if is_unit { None } else { inner_type }
}

pub(crate) fn get_handle_result_statement(return_type: &Option<Box<Type>>) -> TokenStream2 {
    if return_type.is_some() {
        quote! {
            let result_data = borsh::to_vec(&result)
                                .expect("failed to serialize result");
            let result_data_addr = registers.fn_args_registers[REGISTER_INDEX_FOR_RETURN_VALUE_DATA] as u32;
            let max_return_size = registers.fn_args_registers[REGISTER_INDEX_FOR_RETURN_VALUE_LENGTH] as usize;
            registers.fn_args_registers[REGISTER_INDEX_FOR_RETURN_VALUE_LENGTH] = result_data.len() as i32;
            if result_data.len() <= max_return_size {
                memory_accessor.write_memory(result_data_addr, &result_data).unwrap_or_else(|_| {
                    registers.fn_args_registers[REGISTER_INDEX_FOR_ERROR_CODE] = EcallError::InternalError as i32;
                });
            } else {
                registers.fn_args_registers[REGISTER_INDEX_FOR_ERROR_CODE] = EcallError::ReturnSizeTooLarge as i32;
            }
        }
    } else {
        quote! {}
    }
}

/// Extract the EcallImplementation trait from a file's content
/// It parses file with the trait definition, extracts the EcallImplementation trait
///
/// # Arguments
/// * `content` - The content of the file containing the EcallImplementation trait
///
/// # Returns
/// * A TokenStream containing the EcallImplementation trait
pub fn extract_ecall_implementation_trait(content: &str) -> TokenStream2 {
    // Parse the entire file as a syn::File
    let file = syn::parse_file(content).expect("Failed to parse interface.rs as Rust file");

    // Find the EcallImplementation trait
    for item in &file.items {
        match item {
            syn::Item::Trait(trait_item) if trait_item.ident == "EcallImplementation" => {
                return trait_item.to_token_stream();
            }
            _ => {}
        }
    }

    panic!("Could not find EcallImplementation trait");
}

#[cfg(test)]
mod tests {
    use super::*;
    use quote::quote;

    #[test]
    fn test_is_type_function() {
        use syn::parse_quote;

        // Test with Result type
        let result_type: Type = parse_quote!(Result<String, String>);
        assert!(is_type(&result_type, quote!(Result<String, String>)));

        // Test with string reference
        let str_ref_type: Type = parse_quote!(&str);
        assert!(is_type(&str_ref_type, quote!(&str)));

        // Test with unit type
        let unit_type: Type = parse_quote!(());
        assert!(is_type(&unit_type, quote!(())));

        // Test with different types (should fail)
        let result_type: Type = parse_quote!(Result<String, String>);
        assert!(!is_type(&result_type, quote!(Result<i32, String>)));
    }

    #[test]
    fn test_extract_result_inner_type_valid_cases() {
        use syn::parse_quote;

        // Test with Result<String, EcallError>
        let result_type: Type = parse_quote!(Result<String, EcallError>);
        let inner_type = extract_result_inner_type(&result_type);
        assert!(inner_type.is_some());
        let inner = inner_type.expect("Inner type is missing");
        assert!(is_type(&inner, quote!(String)));

        // Test with Result<i32, EcallError>
        let result_type: Type = parse_quote!(Result<i32, EcallError>);
        let inner_type = extract_result_inner_type(&result_type);
        assert!(inner_type.is_some());
        let inner = inner_type.expect("Inner type is missing");
        assert!(is_type(&inner, quote!(i32)));

        // Test with Result<Vec<u8>, EcallError>
        let result_type: Type = parse_quote!(Result<Vec<u8>, EcallError>);
        let inner_type = extract_result_inner_type(&result_type);
        assert!(inner_type.is_some());
        let inner = inner_type.expect("Inner type is missing");
        assert!(is_type(&inner, quote!(Vec<u8>)));

        // Test with Result<(), EcallError> (unit type) - should return None
        let result_type: Type = parse_quote!(Result<(), EcallError>);
        let inner_type = extract_result_inner_type(&result_type);
        assert!(inner_type.is_none()); // Unit type should return None

        // Test with Result<Option<String>, EcallError> (nested generic)
        let result_type: Type = parse_quote!(Result<Option<String>, EcallError>);
        let inner_type = extract_result_inner_type(&result_type);
        assert!(inner_type.is_some());
        let inner = inner_type.expect("Inner type is missing");
        assert!(is_type(&inner, quote!(Option<String>)));
    }

    #[test]
    #[should_panic(expected = "Second generic argument must be EcallError")]
    fn test_extract_result_inner_type_wrong_error_type() {
        use syn::parse_quote;

        // Test with Result<String, String> (wrong error type)
        let result_type: Type = parse_quote!(Result<String, String>);
        let _inner_type = extract_result_inner_type(&result_type);
    }

    #[test]
    #[should_panic(expected = "Second generic argument must be EcallError")]
    fn test_extract_result_inner_type_wrong_error_type_i32() {
        use syn::parse_quote;

        // Test with Result<String, i32> (wrong error type)
        let result_type: Type = parse_quote!(Result<String, i32>);
        let _inner_type = extract_result_inner_type(&result_type);
    }

    #[test]
    #[should_panic(expected = "Expected a Result type, got non-path type")]
    fn test_extract_result_inner_type_non_result_type() {
        use syn::parse_quote;

        // Test with non-Result type - should panic
        let string_type: Type = parse_quote!(String);
        let _inner_type = extract_result_inner_type(&string_type);
    }

    #[test]
    #[should_panic(expected = "Result type must have angle-bracketed generic arguments")]
    fn test_extract_result_inner_type_no_generics() {
        use syn::parse_quote;

        // Test with Result type without generic arguments - should panic
        let result_type: Type = parse_quote!(Result);
        let _inner_type = extract_result_inner_type(&result_type);
    }

    #[test]
    #[should_panic(expected = "Result type must have exactly 2 generic type parameters")]
    fn test_extract_result_inner_type_one_generic() {
        use syn::parse_quote;

        // Test with Result type with only one generic argument - should panic
        let result_type: Type = parse_quote!(Result<String>);
        let _inner_type = extract_result_inner_type(&result_type);
    }

    #[test]
    #[should_panic(expected = "Result type must have exactly 2 generic type parameters")]
    fn test_extract_result_inner_type_too_many_generics() {
        use syn::parse_quote;

        // Test with Result type with too many generic arguments - should panic
        let result_type: Type = parse_quote!(Result<String, EcallError, i32>);
        let _inner_type = extract_result_inner_type(&result_type);
    }

    #[test]
    fn test_is_result_type() {
        use syn::parse_quote;

        // Test with valid Result types
        let result_type: Type = parse_quote!(Result<String, EcallError>);
        assert!(is_result_type(&result_type));

        let result_type: Type = parse_quote!(Result<(), EcallError>);
        assert!(is_result_type(&result_type));

        let result_type: Type = parse_quote!(Result<Vec<u8>, EcallError>);
        assert!(is_result_type(&result_type));

        // Test with non-Result types
        let string_type: Type = parse_quote!(String);
        assert!(!is_result_type(&string_type));

        let int_type: Type = parse_quote!(i32);
        assert!(!is_result_type(&int_type));

        let unit_type: Type = parse_quote!(());
        assert!(!is_result_type(&unit_type));

        // Test with similar but not Result types
        let option_type: Type = parse_quote!(Option<String>);
        assert!(!is_result_type(&option_type));

        let vec_type: Type = parse_quote!(Vec<String>);
        assert!(!is_result_type(&vec_type));
    }

    #[test]
    fn test_is_unit_type() {
        use syn::parse_quote;

        // Test with unit type
        let unit_type: Type = parse_quote!(());
        assert!(is_unit_type(&unit_type));

        // Test with non-unit types
        let string_type: Type = parse_quote!(String);
        assert!(!is_unit_type(&string_type));

        let int_type: Type = parse_quote!(i32);
        assert!(!is_unit_type(&int_type));

        let tuple_type: Type = parse_quote!((i32, String));
        assert!(!is_unit_type(&tuple_type));

        let result_type: Type = parse_quote!(Result<String, EcallError>);
        assert!(!is_unit_type(&result_type));
    }

    #[test]
    fn test_extract_ecall_implementation_trait() {
        let content = "trait EcallImplementation {
            fn ecall_debug_message(&mut self, msg: &str) -> Result<(), EcallError>;
            fn ecall_storage_get(&mut self, key: &StorageKeyType) -> Result<Option<StorageValueType>, EcallError>;
            fn ecall_storage_exists(&mut self, key: &StorageKeyType) -> Result<bool, EcallError>;
        }";
        let result = extract_ecall_implementation_trait(content);
        assert!(result.to_string().contains("ecall_debug_message"));
    }
}
