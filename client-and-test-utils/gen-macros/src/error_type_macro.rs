//! Error type macro implementation
//!
//! The `#[error_type]` attribute macro marks an error enum as the canonical error type
//! for a component and generates conversions to/from GenieError and GvmError.
//!
//! The macro automatically derives all required traits, so users only need:
//! ```rust,ignore
//! #[error_type]
//! pub enum MyError {
//!     #[error("something went wrong")]
//!     SomeVariant,
//! }
//! ```

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::{Attribute, Data, DeriveInput, parse_quote, parse2};

/// Implementation of the #[error_type] attribute macro
///
/// This macro:
/// 1. Marks the error enum as the component's error type (for future ABI generation)
/// 2. Automatically derives: `Error`, `Debug`, `PartialEq`, `Eq`, `Clone`,
///    `BorshSerialize`, `BorshDeserialize`, `GvmErrorType`
/// 3. Generates `From<ErrorType> for GenieError` implementation
/// 4. Generates `TryFrom<GenieError> for ErrorType` implementation
/// 5. Generates `TryFrom<GvmError> for ErrorType` implementation (direct conversion)
///
/// The macro enforces that exactly one error type exists per component (enforcement
/// will be added in the protocol macro processor).
///
/// Users do not need to add `#[derive(...)]` for the traits listed above — the
/// macro injects them automatically. Adding a duplicate derive will be caught by
/// the Rust compiler with a "conflicting implementations" error (E0119).
pub(crate) fn error_type_impl(_attr: TokenStream2, item: TokenStream2) -> TokenStream2 {
    let mut input = match parse2::<DeriveInput>(item) {
        Ok(input) => input,
        Err(e) => {
            // Return the original parse error with proper span information
            return e.to_compile_error();
        }
    };

    // Verify it's an enum
    if !matches!(input.data, Data::Enum(_)) {
        return quote! {
            compile_error!("#[error_type] can only be applied to enums, found struct or union");
        };
    }

    // Inject required derives
    let error_derives: Attribute = parse_quote!(#[derive(
        ::thiserror::Error,
        ::core::fmt::Debug,
        ::core::cmp::PartialEq,
        ::core::cmp::Eq,
        ::core::clone::Clone,
        ::borsh::BorshSerialize,
        ::borsh::BorshDeserialize,
        ::genie::GvmErrorType,
    )]);
    input.attrs.push(error_derives);

    let error_name = &input.ident;

    // Generate the From<ErrorType> for GenieError implementation
    let from_genie_error = quote! {
        impl From<#error_name> for genie::GenieError {
            fn from(error: #error_name) -> Self {
                // Convert to GvmErrorDetails (which serializes the error) then wrap in GenieError::Custom
                genie::GenieError::Custom(error.into())
            }
        }
    };

    // Generate the TryFrom<GenieError> for ErrorType implementation
    let try_from_genie_error = quote! {
        impl TryFrom<genie::GenieError> for #error_name {
            type Error = &'static str;

            fn try_from(genie_error: genie::GenieError) -> Result<Self, Self::Error> {
                // Extract GvmErrorDetails from GenieError::Custom variant
                match genie_error {
                    genie::GenieError::Custom(gvm_base_error) => {
                        // Use the existing TryFrom<GvmErrorDetails> implementation
                        gvm_base_error.try_into()
                    }
                    _ => Err("GenieError is not a Custom variant containing this error type"),
                }
            }
        }
    };

    // Generate the TryFrom<GvmError> for ErrorType implementation (direct conversion)
    let try_from_gvm_error = quote! {
        impl TryFrom<genie::GvmError> for #error_name {
            type Error = &'static str;

            fn try_from(gvm_error: genie::GvmError) -> Result<Self, Self::Error> {
                match gvm_error {
                    genie::GvmError::ExecutionError(details) => details.try_into(),
                    _ => Err("Cannot convert non-ExecutionError GvmError to this error type"),
                }
            }
        }
    };

    // Return the modified input (with injected derives) plus the generated implementations
    quote! {
        #input

        #from_genie_error
        #try_from_genie_error
        #try_from_gvm_error
    }
}
