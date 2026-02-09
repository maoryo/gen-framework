//! Derive macro for generating GVM error handling implementations.
//!
//! # Overview
//!
//! The `#[derive(GvmErrorType)]` macro generates comprehensive error handling
//! implementations for enums that integrate with the Gen error system via `GvmErrorDetails`.
//!
//! # Generated Code
//!
//! The macro generates:
//! - **`code(&self) -> u16`**: Returns the error code for each variant (starting from 1000)
//! - **`name(&self) -> &str`**: Returns the variant name as a string
//! - **`From<Enum> for GvmErrorDetails`**: Serializes the error (including all data) to `GvmErrorDetails`
//! - **`TryFrom<GvmErrorDetails> for Enum`**: Deserializes back to the original error type
//!
//! # Requirements
//!
//! The error enum must:
//! - Derive `BorshSerialize` and `BorshDeserialize` for serialization
//! - Derive or implement `Display` (typically via `thiserror::Error`)
//! - Have `gen_errors` crate available in scope
//!
//! # Example
//!
//! ```rust,ignore
//! use gen_types_macros::GvmErrorType;
//! use gen_errors::gvm_error::GvmErrorDetails;
//! use borsh::{BorshSerialize, BorshDeserialize};
//! use thiserror::Error;
//!
//! #[derive(Error, Debug, Clone, BorshSerialize, BorshDeserialize, GvmErrorType)]
//! enum MyError {
//!     #[error("Invalid input: {0}")]
//!     InvalidInput(String),
//!
//!     #[error("Value out of range: {value}")]
//!     OutOfRange { value: u32 },
//!
//!     #[error("Not found")]
//!     NotFound,
//!
//!     #[error("Sub-error: {0}")]
//!     SubError(GvmErrorDetails),  // Special passthrough handling
//! }
//!
//! // Auto-generated methods:
//! let error = MyError::OutOfRange { value: 999 };
//! assert_eq!(error.code(), 1001);  // Codes start at 1000
//! assert_eq!(error.name(), "OutOfRange");
//!
//! // Perfect round-tripping through GvmErrorDetails:
//! let gvm_error: GvmErrorDetails = error.clone().into();
//! let reconstructed: MyError = gvm_error.try_into().unwrap();
//! assert_eq!(reconstructed, error);
//! ```
//!
//! # Expanded Output (Simplified)
//!
//! For an enum like:
//! ```rust,ignore
//! #[derive(GvmErrorType)]
//! enum MyError {
//!     InvalidInput(String),
//!     NotFound,
//! }
//! ```
//!
//! The macro generates approximately:
//! ```rust,ignore
//! impl MyError {
//!     pub fn code(&self) -> u16 {
//!         match self {
//!             Self::InvalidInput(..) => 1000,
//!             Self::NotFound => 1001,
//!         }
//!     }
//!     pub fn name(&self) -> &str {
//!         match self {
//!             Self::InvalidInput(..) => "InvalidInput",
//!             Self::NotFound => "NotFound",
//!         }
//!     }
//! }
//!
//! impl From<MyError> for ::gen_errors::gvm_error::GvmErrorDetails {
//!     fn from(error: MyError) -> Self {
//!         ::gen_errors::gvm_error::GvmErrorDetails {
//!             code: error.code(),
//!             name: error.name().to_string(),
//!             msg: error.to_string(),
//!             serialized_data: Some(::borsh::to_vec(&error).unwrap()),
//!         }
//!     }
//! }
//!
//! impl TryFrom<::gen_errors::gvm_error::GvmErrorDetails> for MyError {
//!     type Error = &'static str;
//!     fn try_from(gvm: ::gen_errors::gvm_error::GvmErrorDetails) -> Result<Self, Self::Error> {
//!         ::borsh::from_slice(&gvm.serialized_data.ok_or("no data")?)
//!             .map_err(|_| "deserialization failed")
//!     }
//! }
//! ```
//!
//! # Special Handling for `GvmErrorDetails` Variants
//!
//! Variants that wrap `GvmErrorDetails` (e.g., `SubError(GvmErrorDetails)`) are treated specially:
//! - **`code()`** returns the wrapped error's code (passthrough)
//! - **`name()`** returns the wrapped error's name (passthrough)
//! - **`From`** passes through the wrapped error without re-serialization
//!
//! This enables hierarchical error handling where parent errors can wrap child errors.
//!
//! # Limitations
//!
//! - Only works on enums (compile error on structs)
//! - Error codes are auto-assigned starting from 1000 (no custom assignment)
//! - Requires `gen_errors::gvm_error::GvmErrorDetails` path to be valid
//! - Serialization failures in `From` return `None` for `serialized_data` (no panic)
//! - Deserialization failures in `TryFrom` return `Err(&'static str)`
//!
//! # Genie Contract Integration
//!
//! For Genie contracts, combine with `#[error_type]` macro from `gen-macros` to get
//! `GenieError` conversions:
//!
//! ```rust,ignore
//! #[error_type]  // Auto-derives all traits + generates GenieError conversions
//! enum MyError { ... }
//! ```

use proc_macro::TokenStream;
use proc_macro_crate::{FoundCrate, crate_name};
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::{Data, DeriveInput, Fields, Ident, Type, parse_macro_input};

/// Determine the path to `GvmErrorDetails` based on available crates.
///
/// The macro checks which crate provides `GvmErrorDetails`:
/// - If `gen-errors` is a direct dependency, use `::gen_errors::gvm_error::GvmErrorDetails`
/// - If only `genie` is available, use `::genie::GvmErrorDetails` (genie re-exports it)
/// - Falls back to `::gen_errors::gvm_error::GvmErrorDetails` if neither is found
fn get_gvm_error_details_path() -> TokenStream2 {
    // Try gen_errors first (for ecalls and other internal crates)
    if let Ok(found) = crate_name("gen-errors") {
        match found {
            FoundCrate::Itself => quote!(crate::gvm_error::GvmErrorDetails),
            FoundCrate::Name(name) => {
                let ident = Ident::new(&name, proc_macro2::Span::call_site());
                quote!(::#ident::gvm_error::GvmErrorDetails)
            }
        }
    // Fall back to genie (for contracts that only depend on genie)
    } else if let Ok(found) = crate_name("genie") {
        match found {
            FoundCrate::Itself => quote!(crate::GvmErrorDetails),
            FoundCrate::Name(name) => {
                let ident = Ident::new(&name, proc_macro2::Span::call_site());
                quote!(::#ident::GvmErrorDetails)
            }
        }
    } else {
        // Fallback to gen_errors (compile will fail if not available)
        quote!(::gen_errors::gvm_error::GvmErrorDetails)
    }
}

/// Implementation of the GvmError derive macro
pub(crate) fn gvm_error_derive_inner(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);

    let name = &input.ident;

    let Data::Enum(data_enum) = &input.data else {
        return syn::Error::new_spanned(name, "GvmError can only be derived for enums")
            .to_compile_error()
            .into();
    };

    // Extract variant information
    let mut variant_infos = Vec::new();
    // the need and the use of the code is a place holder and will evolve in the next PRs.
    let mut base_code = 1000; // Starting code

    for variant in &data_enum.variants {
        let variant_name = &variant.ident;
        let code = base_code;
        base_code += 1;

        // Check variant type
        let is_unit = matches!(&variant.fields, Fields::Unit);
        let is_struct = matches!(&variant.fields, Fields::Named(_));

        // Check if this variant wraps GvmErrorDetails
        let wraps_gvm_base = matches!(&variant.fields, Fields::Unnamed(fields)
            if fields.unnamed.len() == 1 && is_gvm_base_error(&fields.unnamed[0].ty));

        variant_infos.push(VariantInfo {
            name: variant_name.clone(),
            code,
            is_unit,
            is_struct,
            wraps_gvm_base,
        });
    }

    // Generate the implementations
    let code_impl = generate_code_method(&variant_infos);
    let name_impl = generate_name_method(&variant_infos);
    let from_impl = generate_from_for_gvm_base_error(name);
    let try_from_impl = generate_try_from_gvm_base_error(name, &variant_infos);

    let expanded = quote! {
        impl #name {
            #code_impl
            #name_impl
        }

        #from_impl
        #try_from_impl
    };

    TokenStream::from(expanded)
}

#[derive(Clone)]
struct VariantInfo {
    name: Ident,
    code: u16,
    is_unit: bool,
    is_struct: bool, // Has named fields like { field: Type }
    wraps_gvm_base: bool,
}

/// Check if a type is `gen_errors::gvm_error::GvmErrorDetails`
///
/// Recognizes:
/// - `GvmErrorDetails` (bare identifier, assumes correct import)
/// - `gvm_error::GvmErrorDetails`
/// - `gen_errors::gvm_error::GvmErrorDetails` (fully qualified)
///
/// **Limitation**: Type aliases (e.g., `type MyError = GvmErrorDetails`) are not detected
/// at macro expansion time. Users should use the canonical type name directly.
fn is_gvm_base_error(ty: &Type) -> bool {
    let Type::Path(type_path) = ty else {
        return false;
    };

    let segments: Vec<_> = type_path
        .path
        .segments
        .iter()
        .map(|s| s.ident.to_string())
        .collect();

    let segments_ref: Vec<&str> = segments.iter().map(|s| s.as_str()).collect();

    matches!(
        segments_ref.as_slice(),
        // Bare identifier: GvmErrorDetails (assumes correct import)
        ["GvmErrorDetails"]
        // Two segments: gvm_error::GvmErrorDetails
        | ["gvm_error", "GvmErrorDetails"]
        // Fully qualified: gen_errors::gvm_error::GvmErrorDetails
        | ["gen_errors", "gvm_error", "GvmErrorDetails"]
    )
}

/// Generate the code() method
fn generate_code_method(variants: &[VariantInfo]) -> TokenStream2 {
    let arms: Vec<_> = variants
        .iter()
        .map(|v| {
            let name = &v.name;
            let code = v.code;
            if v.wraps_gvm_base {
                quote! { Self::#name(err) => err.code }
            } else if v.is_unit {
                quote! { Self::#name => #code }
            } else if v.is_struct {
                quote! { Self::#name { .. } => #code }
            } else {
                quote! { Self::#name(..) => #code }
            }
        })
        .collect();

    quote! {
        pub fn code(&self) -> u16 {
            match self {
                #(#arms,)*
            }
        }
    }
}

/// Generate the name() method
fn generate_name_method(variants: &[VariantInfo]) -> TokenStream2 {
    let arms: Vec<_> = variants
        .iter()
        .map(|v| {
            let name = &v.name;
            let name_str = name.to_string();
            if v.wraps_gvm_base {
                quote! { Self::#name(err) => err.name.as_str() }
            } else if v.is_unit {
                quote! { Self::#name => #name_str }
            } else if v.is_struct {
                quote! { Self::#name { .. } => #name_str }
            } else {
                quote! { Self::#name(..) => #name_str }
            }
        })
        .collect();

    quote! {
        pub fn name(&self) -> &str {
            match self {
                #(#arms,)*
            }
        }
    }
}

/// Generate From<ErrorType> for GvmErrorDetails implementation
fn generate_from_for_gvm_base_error(error_name: &Ident) -> TokenStream2 {
    let gvm_error_details_path = get_gvm_error_details_path();

    quote! {
        impl From<#error_name> for #gvm_error_details_path {
            fn from(e: #error_name) -> Self {
                let serialized_data = ::borsh::to_vec(&e).ok();
                #gvm_error_details_path {
                    code: e.code(),
                    name: e.name().to_string(),
                    msg: e.to_string(),
                    serialized_data,
                }
            }
        }
    }
}

/// Generate TryFrom<GvmErrorDetails> for ErrorType implementation
fn generate_try_from_gvm_base_error(error_name: &Ident, variants: &[VariantInfo]) -> TokenStream2 {
    // Collect variant names that don't wrap GvmErrorDetails (for validation)
    let variant_names: Vec<_> = variants.iter().map(|v| v.name.to_string()).collect();

    let variant_name_list = if variant_names.is_empty() {
        quote! { &[] }
    } else {
        quote! { &[#(#variant_names),*] }
    };

    // Generate match arms for unit variants (can be reconstructed by name alone)
    let unit_variant_arms: Vec<_> = variants
        .iter()
        .filter(|v| v.is_unit)
        .map(|v| {
            let name = &v.name;
            let name_str = name.to_string();
            quote! { #name_str => Ok(#error_name::#name) }
        })
        .collect();

    // Generate the fallback for when serialized_data is None
    let no_data_handling = if unit_variant_arms.is_empty() {
        // No unit variants, always error
        quote! {
            let valid_names = #variant_name_list;
            if valid_names.is_empty() || !valid_names.contains(&gvm_base_error.name.as_str()) {
                return Err("GvmErrorDetails does not represent this error type");
            }
            Err("No serialized_data available for reconstruction (variant has data)")
        }
    } else {
        // Try to match unit variants by name
        quote! {
            match gvm_base_error.name.as_str() {
                #(#unit_variant_arms,)*
                _ => {
                    // Not a unit variant, check if it's a valid variant name
                    let valid_names = #variant_name_list;
                    if valid_names.is_empty() || !valid_names.contains(&gvm_base_error.name.as_str()) {
                        Err("GvmErrorDetails does not represent this error type")
                    } else {
                        Err("No serialized_data available for reconstruction (variant has data)")
                    }
                }
            }
        }
    };

    let gvm_error_details_path = get_gvm_error_details_path();

    quote! {
        impl TryFrom<#gvm_error_details_path> for #error_name {
            type Error = &'static str;

            fn try_from(gvm_base_error: #gvm_error_details_path) -> Result<Self, Self::Error> {
                // Try to deserialize from the serialized_data field for perfect reconstruction
                if let Some(ref serialized_data) = gvm_base_error.serialized_data {
                    if let Ok(error) = ::borsh::from_slice(serialized_data) {
                        return Ok(error);
                    }
                    // Deserialization failed (maybe nested/wrapped error)
                    // Fall through to try name-based reconstruction
                }

                // Try to reconstruct by name (for unit variants or when deserialization fails)
                #no_data_handling
            }
        }
    }
}
