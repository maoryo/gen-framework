//! # Async Generation Module
//!
//! This module handles attribute processing for entry functions.
//! It's used internally by other macros to process method attributes and add semantic information.
//!
//! ## Processing Behavior
//!
//! Functions marked with entry attributes (`#[view]`, `#[entry]`, `#[owner]`, etc.) are processed to:
//! - Remove the triggering attribute to prevent recursion
//! - Add appropriate semantic attributes
//! - For traits: add default implementations
//! - Preserve the original function signature
//!
//! ## Key Features
//! - Preserves original function signatures unchanged
//! - Adds semantic attributes without duplication
//! - Handles traits, impls, and standalone functions
//! - Maintains all non-triggering attributes and documentation

use crate::attribute_names::{ENTRY, OWNER, PRIVATE, PUBLIC, READ_ONLY, VIEW};
use crate::utils::{filter_attributes_for_async_generation, has_target_attribute};
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::{Attribute, Item, ItemFn, ItemImpl, ItemTrait, TraitItem, TraitItemFn, parse_quote};

/// Process entry function attributes and add semantic information
pub(crate) fn handle_entry_function(
    _attr: TokenStream2,
    item: TokenStream2,
    attribute_name: &str,
) -> TokenStream2 {
    let parsed_item: Item = match syn::parse2(item.clone()) {
        Ok(it) => it,
        Err(_) => {
            // Pass through unchanged for unsupported targets like trait methods
            return item;
        }
    };

    match parsed_item {
        Item::Fn(item_fn) => {
            let result = process_standalone_function(item_fn, attribute_name);
            quote! { #result }
        }
        Item::Trait(mut item_trait) => {
            process_trait_methods(&mut item_trait, attribute_name);
            quote! { #item_trait }
        }
        Item::Impl(mut item_impl) => {
            process_impl_methods(&mut item_impl, attribute_name);
            quote! { #item_impl }
        }
        _ => {
            // Pass through unchanged for unsupported targets, gracefully handling them.
            quote! { #parsed_item }
        }
    }
}

/// Process a standalone function with entry attributes
fn process_standalone_function(item_fn: ItemFn, _attribute_name: &str) -> TokenStream2 {
    quote! { #item_fn }
}
/// Process trait methods to add default implementations
fn process_trait_methods(item_trait: &mut ItemTrait, attribute_name: &str) {
    for item in &mut item_trait.items {
        if let TraitItem::Fn(trait_fn) = item
            && has_target_attribute(&trait_fn.attrs, attribute_name)
        {
            // Generate default implementation
            let default_impl = generate_default_trait_implementation(trait_fn, attribute_name);

            // Add default block to the trait method
            trait_fn.default = Some(
                syn::parse2(default_impl).expect("Failed to parse default trait implementation"),
            );
        }
    }
}

/// Process impl methods to add semantic attributes
fn process_impl_methods(item_impl: &mut ItemImpl, attribute_name: &str) {
    for item in &mut item_impl.items {
        if let syn::ImplItem::Fn(impl_fn) = item
            && has_target_attribute(&impl_fn.attrs, attribute_name)
        {
            // Remove the triggering attribute and add semantic attributes
            impl_fn.attrs = filter_attributes_for_async_generation(&impl_fn.attrs, attribute_name);
            add_semantic_attributes_to_impl_fn(impl_fn, attribute_name);
        }
    }
}

/// Generate default implementation for trait method
fn generate_default_trait_implementation(
    trait_fn: &TraitItemFn,
    _attribute_name: &str,
) -> TokenStream2 {
    let fn_name = &trait_fn.sig.ident;

    quote! {
        {
            // TODO: This is a temporary "unimplemented!" to allow the protocol to compile.
            // https://linear.app/genlabs/issue/GF-127/runtime-genie-genlib-integration-and-negotiation-4-6-weeks

            // Default implementation - this should be overridden in impl blocks
            unimplemented!("Default implementation for {} should be overridden", stringify!(#fn_name))
        }
    }
}

/// Generic function to add semantic attributes without the triggering macro attribute to prevent recursion
fn add_semantic_attributes_generic(attrs: &mut Vec<Attribute>, attribute_name: &str) {
    match attribute_name {
        // Add entry(Owner) instead of owner to prevent recursion
        OWNER if !has_entry_attribute(attrs) => {
            let entry_attr = parse_quote! { #[entry(Owner)] };
            attrs.push(entry_attr);
        }
        PUBLIC if !has_entry_attribute(attrs) => {
            let entry_attr = parse_quote! { #[entry(None)] };
            attrs.push(entry_attr);
        }
        PRIVATE => {
            // For private, we generate entry methods directly without adding entry attribute
            // This is handled in the process_trait_methods function
        }
        // For view, we only add read_only since it already has the view processing
        VIEW if !has_target_attribute(attrs, READ_ONLY) => {
            let read_only_attr = parse_quote! { #[read_only] };
            attrs.push(read_only_attr);
        }
        _ => {}
    }
}

/// Add semantic attributes to impl function without the triggering macro attribute to prevent recursion
fn add_semantic_attributes_to_impl_fn(impl_fn: &mut syn::ImplItemFn, attribute_name: &str) {
    add_semantic_attributes_generic(&mut impl_fn.attrs, attribute_name);
}

/// Check if attributes contain entry attribute
fn has_entry_attribute(attrs: &[Attribute]) -> bool {
    has_target_attribute(attrs, ENTRY)
}

#[cfg(test)]
mod tests {
    use super::{OWNER, PUBLIC, VIEW, has_entry_attribute, has_target_attribute};
    use crate::utils::{filter_attributes_for_async_generation, is_method_async};
    use googletest::prelude::*;
    use proc_macro2::TokenStream as TokenStream2;
    use quote::{format_ident, quote};
    use syn::{Attribute, FnArg, ImplItemFn, ItemFn, Signature, TraitItemFn, parse_quote, parse2};

    /// Extracts parameter names from function inputs for async generation
    fn extract_param_names_for_async(
        inputs: &syn::punctuated::Punctuated<FnArg, syn::token::Comma>,
    ) -> syn::Result<Vec<TokenStream2>> {
        let mut param_names = Vec::new();

        for input in inputs {
            match input {
                FnArg::Receiver(_) => {
                    param_names.push(quote! { self });
                }
                FnArg::Typed(pat_type) => {
                    if let syn::Pat::Ident(pat_ident) = pat_type.pat.as_ref() {
                        let ident = &pat_ident.ident;
                        param_names.push(quote! { #ident });
                    } else {
                        return Err(syn::Error::new_spanned(
                            &pat_type.pat,
                            "Complex parameter patterns are not currently supported for async generation. \
                             Please use simple parameter names like 'data: MyType' instead of destructuring patterns like '(x, y): (i32, i32)'. \
                             Consider extracting the values inside the function body instead.",
                        ));
                    }
                }
            }
        }

        Ok(param_names)
    }

    /// Generate async version of a standalone function
    fn generate_async_function(original_fn: &ItemFn, attribute_name: &str) -> TokenStream2 {
        let original_name = &original_fn.sig.ident;
        let async_name = format_ident!("{}_async", original_name);
        let vis = &original_fn.vis;
        let inputs = &original_fn.sig.inputs;
        let output = &original_fn.sig.output;
        let generics = &original_fn.sig.generics;

        // Extract parameter names for the call
        let param_names = match extract_param_names_for_async(inputs) {
            Ok(names) => names,
            Err(error) => return error.to_compile_error(),
        };

        // Create the async function but DO NOT add the triggering attribute to prevent recursion
        // Only copy non-triggering attributes
        let attrs = filter_attributes_for_async_generation(&original_fn.attrs, attribute_name);

        quote! {
            #(#attrs)*
            #vis async fn #async_name #generics(#inputs) #output {
                Self::#original_name(#(#param_names),*)
            }
        }
    }

    /// Generate async version of a trait function
    fn generate_async_trait_function(
        original_fn: &TraitItemFn,
        attribute_name: &str,
    ) -> syn::Result<TraitItemFn> {
        let original_name = &original_fn.sig.ident;
        let async_name = format_ident!("{}_async", original_name);
        let inputs = &original_fn.sig.inputs;
        let output = &original_fn.sig.output;
        let generics = &original_fn.sig.generics;

        // Extract parameter names for the call
        let param_names = extract_param_names_for_async(inputs)?;

        // Create the async trait function but DO NOT add the triggering attribute to prevent recursion
        let attrs = filter_attributes_for_async_generation(&original_fn.attrs, attribute_name);

        let default_impl = quote! { { self.#original_name(#(#param_names),*) } };

        Ok(parse_quote! {
            #(#attrs)*
            async fn #async_name #generics(#inputs) #output #default_impl
        })
    }

    /// Generate async version of an impl function
    fn generate_async_impl_function(
        original_fn: &ImplItemFn,
        attribute_name: &str,
    ) -> syn::Result<ImplItemFn> {
        let original_name = &original_fn.sig.ident;
        let async_name = format_ident!("{}_async", original_name);
        let vis = &original_fn.vis;
        let inputs = &original_fn.sig.inputs;
        let output = &original_fn.sig.output;
        let generics = &original_fn.sig.generics;

        // Extract parameter names for the call
        let param_names = extract_param_names_for_async(inputs)?;

        // Create the async function but DO NOT add the triggering attribute to prevent recursion
        let attrs = filter_attributes_for_async_generation(&original_fn.attrs, attribute_name);

        Ok(parse_quote! {
            #(#attrs)*
            #vis async fn #async_name #generics(#inputs) #output {
                #original_name(#(#param_names),*)
            }
        })
    }

    /// Test that generate_async_function creates a proper async version
    #[test]
    fn test_generate_async_function() {
        let sync_fn: ItemFn = parse_quote! {
            fn transfer(amount: u64, recipient: String) -> Result<()> {
                Ok(())
            }
        };

        let async_fn = generate_async_function(&sync_fn, OWNER);
        let async_fn_str = async_fn.to_string();

        assert_that!(
            async_fn_str.as_str(),
            contains_substring("async fn transfer_async")
        );
        assert_that!(
            async_fn_str.as_str(),
            contains_substring("transfer (amount , recipient)")
        );
    }

    /// Test sync function detection
    #[test]
    fn test_is_function_sync() {
        let sync_sig = parse_quote! { fn sync_function() -> Result<()> };
        let async_sig = parse_quote! { async fn async_function() -> Result<()> };

        assert!(!is_method_async(&sync_sig));
        assert!(is_method_async(&async_sig));
    }

    /// Test parameter extraction for different function signatures
    #[test]
    fn test_extract_param_names() {
        let sig: Signature = parse_quote! {
            fn test_function(self, amount: u64, recipient: String, data: &[u8]) -> Result<()>
        };

        let param_names = extract_param_names_for_async(&sig.inputs)
            .expect("Should extract param names for simple patterns");

        assert_eq!(param_names.len(), 4);
        assert_eq!(param_names[0].to_string(), "self");
        assert_eq!(param_names[1].to_string(), "amount");
        assert_eq!(param_names[2].to_string(), "recipient");
        assert_eq!(param_names[3].to_string(), "data");
    }

    /// Test that non-triggering attributes are copied correctly
    #[test]
    fn test_filter_attributes_for_async_generation() {
        let attrs: Vec<Attribute> = vec![
            parse_quote! { #[owner] },
            parse_quote! { #[doc = "Test function"] },
            parse_quote! { #[inline] },
            parse_quote! { #[public] },
        ];

        let filtered = filter_attributes_for_async_generation(&attrs, OWNER);

        // Should filter out owner and public, keep doc and inline
        assert!(
            filtered.len() >= 2,
            "Expected at least 2 attributes, got {}",
            filtered.len()
        );

        let attr_names: Vec<String> = filtered
            .iter()
            .map(|attr| {
                if let Some(ident) = attr.path().get_ident() {
                    ident.to_string()
                } else if attr.path().segments.len() == 1 && attr.path().segments[0].ident == "doc"
                {
                    "doc".to_string()
                } else {
                    "unknown".to_string()
                }
            })
            .collect();

        assert_that!(attr_names, contains(eq("doc")));
        assert_that!(attr_names, contains(eq("inline")));
    }

    /// Test attribute detection helpers
    #[test]
    fn test_has_target_attribute() {
        let attrs: Vec<Attribute> = vec![
            parse_quote! { #[owner] },
            parse_quote! { #[doc = "Test"] },
            parse_quote! { #[inline] },
        ];

        assert!(has_target_attribute(&attrs, OWNER));
        assert!(has_target_attribute(&attrs, "inline"));
        assert!(!has_target_attribute(&attrs, PUBLIC));
    }

    /// Test entry attribute detection
    #[test]
    fn test_has_entry_attribute() {
        let with_entry: Vec<Attribute> = vec![
            parse_quote! { #[entry(Owner)] },
            parse_quote! { #[doc = "Test"] },
        ];

        let without_entry: Vec<Attribute> =
            vec![parse_quote! { #[owner] }, parse_quote! { #[doc = "Test"] }];

        assert!(has_entry_attribute(&with_entry));
        assert!(!has_entry_attribute(&without_entry));
    }

    /// Test that complex function signatures work with async generation
    #[test]
    fn test_generate_async_function_complex_signature() {
        let complex_fn: ItemFn = parse_quote! {
            pub fn complex_function<T: Clone + Send>(
                &self,
                data: T,
                callback: impl Fn(T) -> Result<String>,
                options: Option<&str>
            ) -> Result<impl Iterator<Item = String>> {
                Ok(std::iter::empty())
            }
        };

        let async_fn = generate_async_function(&complex_fn, OWNER);
        let async_fn_str = async_fn.to_string();

        // Validate function name and async keyword
        assert_that!(
            async_fn_str.as_str(),
            contains_substring("pub async fn complex_function_async")
        );

        // Validate generics are preserved
        assert_that!(
            async_fn_str.as_str(),
            contains_substring("< T : Clone + Send >")
        );

        // Validate parameter types are preserved
        assert_that!(async_fn_str.as_str(), contains_substring("& self"));
        assert_that!(async_fn_str.as_str(), contains_substring("data : T"));
        assert_that!(
            async_fn_str.as_str(),
            contains_substring("callback : impl Fn (T) -> Result < String >")
        );
        assert_that!(
            async_fn_str.as_str(),
            contains_substring("options : Option < & str >")
        );

        // Validate return type is preserved
        assert_that!(
            async_fn_str.as_str(),
            contains_substring("-> Result < impl Iterator < Item = String > >")
        );

        // Validate the function call with correct parameter names
        assert_that!(
            async_fn_str.as_str(),
            contains_substring("complex_function (self , data , callback , options)")
        );
    }

    /// Test async function generation for different return types
    #[test]
    fn test_generate_async_function_different_return_types() {
        let cases = vec![
            (quote! { fn test() -> Result<()> { Ok(()) } }, "test_async"),
            (quote! { fn get_value() -> u64 { 42 } }, "get_value_async"),
            (
                quote! { fn process(data: String) { println!("{}", data); } },
                "process_async",
            ),
        ];

        for (input, expected_name) in cases {
            let func: ItemFn = parse2(input).expect("Failed to parse function");
            let async_fn = generate_async_function(&func, OWNER);
            let parsed_async_fn: ItemFn =
                parse2(async_fn.clone()).expect("Should parse generated async function");
            assert_eq!(parsed_async_fn.sig.ident.to_string(), expected_name);
            assert!(
                is_method_async(&parsed_async_fn.sig),
                "Generated function should be async"
            );
        }
    }

    /// Test that functions with self parameter work correctly
    #[test]
    fn test_generate_async_function_with_self() {
        let self_fn: ItemFn = parse_quote! {
            fn method(&self, amount: u64) -> Result<()> {
                Ok(())
            }
        };

        let async_fn = generate_async_function(&self_fn, OWNER);
        let async_fn_str = async_fn.to_string();

        assert_that!(
            async_fn_str.as_str(),
            contains_substring("async fn method_async")
        );
        assert_that!(
            async_fn_str.as_str(),
            contains_substring("method (self , amount)")
        );
    }

    /// Test functions with no parameters
    #[test]
    fn test_generate_async_function_no_params() {
        let no_param_fn: ItemFn = parse_quote! {
            fn get_data() -> String {
                "data".to_string()
            }
        };

        let async_fn = generate_async_function(&no_param_fn, VIEW);
        let async_fn_str = async_fn.to_string();

        assert_that!(
            async_fn_str.as_str(),
            contains_substring("async fn get_data_async")
        );
        assert_that!(async_fn_str.as_str(), contains_substring("get_data ()"));
    }

    /// Test sync function detection edge cases
    #[test]
    fn test_is_function_sync_edge_cases() {
        // Test function with lifetime parameters
        let lifetime_sig = parse_quote! {
            fn test<'a>(data: &'a str) -> &'a str
        };
        assert!(!is_method_async(&lifetime_sig));

        // Test async function with generics
        let async_generic_sig = parse_quote! {
            async fn test<T: Send>(data: T) -> Result<T>
        };
        assert!(is_method_async(&async_generic_sig));
    }

    /// Test that complex parameter patterns cause async generation to fail gracefully
    #[test]
    fn test_generate_async_function_with_complex_patterns_fails() {
        let complex_pattern_fn: ItemFn = parse_quote! {
            fn process_data((x, y): (i32, i32), [a, b, c]: [u8; 3]) -> Result<()> {
                println!("Processing: {}, {}, {}, {}, {}", x, y, a, b, c);
                Ok(())
            }
        };

        // This should fail because of complex parameter patterns
        let result =
            std::panic::catch_unwind(|| generate_async_function(&complex_pattern_fn, OWNER));

        // The function should not panic, but the generated code should contain an error
        assert!(result.is_ok());

        let generated_code = result.expect("Function should not panic");
        let generated_str = generated_code.to_string();

        // The generated code should contain a compile error about complex patterns
        assert_that!(
            generated_str.as_str(),
            contains_substring("Complex parameter patterns are not currently supported")
        );
    }

    /// Test that functions with mixed simple and complex patterns fail appropriately
    #[test]
    fn test_generate_async_function_mixed_patterns_fails() {
        let mixed_pattern_fn: ItemFn = parse_quote! {
            fn mixed_params(
                &self,
                amount: u64,
                (min, max): (u64, u64),
                recipient: String
            ) -> Result<()> {
                Ok(())
            }
        };

        // This should fail because one parameter has a complex pattern
        let result =
            std::panic::catch_unwind(|| generate_async_function(&mixed_pattern_fn, PUBLIC));

        assert!(result.is_ok());
        let generated_code = result.expect("Function should not panic");
        let generated_str = generated_code.to_string();

        // Should contain error message about the tuple destructuring
        assert_that!(
            generated_str.as_str(),
            contains_substring("Complex parameter patterns are not currently supported")
        );
        assert_that!(
            generated_str.as_str(),
            contains_substring("(x, y): (i32, i32)")
        );
    }

    /// Test async generation for trait functions
    #[test]
    fn test_generate_async_trait_function() {
        // Test basic trait function
        let trait_fn: TraitItemFn = parse_quote! {
            fn process_data(&self, data: Vec<u8>) -> Result<String>;
        };

        let async_trait_fn = generate_async_trait_function(&trait_fn, OWNER)
            .expect("Should generate async trait function");
        let fn_str = quote!(#async_trait_fn).to_string();

        // Validate async trait function generation
        assert_that!(
            fn_str.as_str(),
            contains_substring("async fn process_data_async")
        );
        assert_that!(fn_str.as_str(), contains_substring("& self"));
        assert_that!(fn_str.as_str(), contains_substring("data : Vec < u8 >"));
        assert_that!(fn_str.as_str(), contains_substring("-> Result < String >"));
        assert_that!(
            fn_str.as_str(),
            contains_substring("process_data (self , data)")
        );
    }

    /// Test async generation for trait functions with complex signatures
    #[test]
    fn test_generate_async_trait_function_complex() {
        let complex_trait_fn: TraitItemFn = parse_quote! {
            fn complex_trait_method<T: Send + Sync>(
                &mut self,
                data: T,
                callback: impl Fn(T) -> Result<String>
            ) -> Result<impl Iterator<Item = T>>;
        };

        let async_trait_fn = generate_async_trait_function(&complex_trait_fn, VIEW)
            .expect("Should generate complex async trait function");
        let fn_str = quote!(#async_trait_fn).to_string();

        // Validate complex trait function generation
        assert_that!(
            fn_str.as_str(),
            contains_substring("async fn complex_trait_method_async")
        );
        assert_that!(fn_str.as_str(), contains_substring("< T : Send + Sync >"));
        assert_that!(fn_str.as_str(), contains_substring("& mut self"));
        assert_that!(fn_str.as_str(), contains_substring("data : T"));
        assert_that!(
            fn_str.as_str(),
            contains_substring("callback : impl Fn (T) -> Result < String >")
        );
        assert_that!(
            fn_str.as_str(),
            contains_substring("-> Result < impl Iterator < Item = T > >")
        );
        assert_that!(
            fn_str.as_str(),
            contains_substring("complex_trait_method (self , data , callback)")
        );
    }

    /// Test async generation for impl functions
    #[test]
    fn test_generate_async_impl_function() {
        // Test basic impl function
        let impl_fn: ImplItemFn = parse_quote! {
            pub fn update_state(&mut self, new_value: i32) -> Result<()> {
                self.value = new_value;
                Ok(())
            }
        };

        let async_impl_fn = generate_async_impl_function(&impl_fn, PUBLIC)
            .expect("Should generate async impl function");
        let fn_str = quote!(#async_impl_fn).to_string();

        // Validate async impl function generation
        assert_that!(
            fn_str.as_str(),
            contains_substring("pub async fn update_state_async")
        );
        assert_that!(fn_str.as_str(), contains_substring("& mut self"));
        assert_that!(fn_str.as_str(), contains_substring("new_value : i32"));
        assert_that!(fn_str.as_str(), contains_substring("-> Result < () >"));
        assert_that!(
            fn_str.as_str(),
            contains_substring("update_state (self , new_value)")
        );
    }

    /// Test async generation for impl functions with different self types
    #[test]
    fn test_generate_async_impl_function_self_variants() {
        // Test owned self
        let owned_self_impl: ImplItemFn = parse_quote! {
            fn consume(self) -> String {
                "consumed".to_string()
            }
        };
        let async_impl_fn = generate_async_impl_function(&owned_self_impl, OWNER)
            .expect("Should generate async impl function");
        let fn_str = quote!(#async_impl_fn).to_string();
        assert_that!(
            fn_str.as_str(),
            contains_substring("async fn consume_async")
        );
        assert_that!(fn_str.as_str(), contains_substring("(self)"));
        assert_that!(fn_str.as_str(), contains_substring("consume (self)"));

        // Test custom self type
        let custom_self_impl: ImplItemFn = parse_quote! {
            fn from_box(self: Box<Self>, data: u64) -> u64 {
                data
            }
        };
        let custom_async_impl_fn = generate_async_impl_function(&custom_self_impl, VIEW)
            .expect("Should generate async impl function");
        let custom_fn_str = quote!(#custom_async_impl_fn).to_string();
        assert_that!(
            custom_fn_str.as_str(),
            contains_substring("async fn from_box_async")
        );
        assert_that!(
            custom_fn_str.as_str(),
            contains_substring("self : Box < Self >")
        );
        assert_that!(custom_fn_str.as_str(), contains_substring("data : u64"));
        assert_that!(
            custom_fn_str.as_str(),
            contains_substring("from_box (self , data)")
        );
    }

    /// Test async generation for impl functions with generics and lifetimes
    #[test]
    fn test_generate_async_impl_function_generics_lifetimes() {
        let generic_impl_fn: ImplItemFn = parse_quote! {
            pub fn process_with_lifetime<'a, T: Clone>(
                &'a self,
                data: &'a T,
                handler: impl Fn(&T) -> String
            ) -> Result<&'a str> {
                Ok("processed")
            }
        };

        let async_impl_fn = generate_async_impl_function(&generic_impl_fn, PUBLIC)
            .expect("Should generate async impl function with generics");
        let fn_str = quote!(#async_impl_fn).to_string();

        // Validate generics and lifetimes preservation
        assert_that!(
            fn_str.as_str(),
            contains_substring("pub async fn process_with_lifetime_async")
        );
        assert_that!(fn_str.as_str(), contains_substring("< 'a , T : Clone >"));
        assert_that!(fn_str.as_str(), contains_substring("& 'a self"));
        assert_that!(fn_str.as_str(), contains_substring("data : & 'a T"));
        assert_that!(
            fn_str.as_str(),
            contains_substring("handler : impl Fn (& T) -> String")
        );
        assert_that!(
            fn_str.as_str(),
            contains_substring("-> Result < & 'a str >")
        );
        assert_that!(
            fn_str.as_str(),
            contains_substring("process_with_lifetime (self , data , handler)")
        );
    }

    /// Test async generation for static functions (no self)
    #[test]
    fn test_generate_async_static_functions() {
        // Test trait static function
        let static_trait_fn: TraitItemFn = parse_quote! {
            fn create_instance(config: Config) -> Result<Self>;
        };
        let async_trait_fn = generate_async_trait_function(&static_trait_fn, OWNER)
            .expect("Should generate async static trait function");
        let fn_str = quote!(#async_trait_fn).to_string();
        assert_that!(
            fn_str.as_str(),
            contains_substring("async fn create_instance_async")
        );
        assert_that!(fn_str.as_str(), contains_substring("config : Config"));
        assert_that!(
            fn_str.as_str(),
            contains_substring("create_instance (config)")
        );

        // Test impl static function
        let static_impl_fn: ImplItemFn = parse_quote! {
            pub fn new(value: i32) -> Self {
                Self { value }
            }
        };
        let static_async_impl_fn = generate_async_impl_function(&static_impl_fn, PUBLIC)
            .expect("Should generate async static impl function");
        let static_fn_str = quote!(#static_async_impl_fn).to_string();
        assert_that!(
            static_fn_str.as_str(),
            contains_substring("pub async fn new_async")
        );
        assert_that!(static_fn_str.as_str(), contains_substring("value : i32"));
        assert_that!(static_fn_str.as_str(), contains_substring("new (value)"));
    }
}
