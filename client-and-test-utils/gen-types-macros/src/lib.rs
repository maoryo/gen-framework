//! Derive macros for gen-types.
//!
//! This crate provides derive macros that are specifically designed for use
//! with the gen-types crate, particularly for generating helper enums and
//! implementations for type conversion and parsing.

use proc_macro::TokenStream;

mod gvm_error_derive;
mod standard_permissions_derive;

/// Derive macro that automatically generates a helper enum for standard permission parsing.
///
/// This macro generates a `StandardPermissions` helper enum containing only unit variants
/// (excluding data variants like `Custom(T)`), along with a `From<StandardPermissions>`
/// implementation for the target enum.
///
/// The helper enum is derived with `strum_macros::EnumString`, `strum_macros::Display`,
/// and `strum_macros::VariantNames` with case-insensitive parsing, enabling efficient
/// string-to-enum conversion for standard variants while allowing manual handling of
/// data variants. The `VariantNames` derive allows callers to access all variant names
/// via `StandardPermissions::VARIANTS`.
///
/// # Usage
///
/// ```rust,ignore
/// #[derive(StandardPermissions)]
/// pub enum Permissions {
///     None,
///     Admin,
///     User,
///     Custom(CustomPermissionId), // Automatically excluded
/// }
/// ```
///
/// This generates:
///
/// ```rust,ignore
/// #[derive(strum_macros::EnumString, strum_macros::Display, strum_macros::VariantNames)]
/// #[strum(ascii_case_insensitive)]
/// pub(crate) enum StandardPermissions {
///     None,
///     Admin,
///     User,
/// }
///
/// impl From<StandardPermissions> for Permissions {
///     fn from(standard: StandardPermissions) -> Self {
///         match standard {
///             StandardPermissions::None => Self::None,
///             StandardPermissions::Admin => Self::Admin,
///             StandardPermissions::User => Self::User,
///         }
///     }
/// }
/// **Note**: The example above is verified by the test `test_generated_code_matches_documentation`
/// to ensure the documentation stays in sync with the actual generated code.
#[proc_macro_derive(StandardPermissions)]
pub fn standard_permissions_derive(input: TokenStream) -> TokenStream {
    standard_permissions_derive::standard_permissions_derive_inner(input)
}

/// Derive macro for generating comprehensive error handling implementations.
///
/// This macro automatically generates all the boilerplate code needed for error types
/// that integrate with the Gen error handling system via `GvmErrorDetails`.
///
/// # Generated Code
///
/// The macro generates:
/// - `code()` method: Returns the error code (u16) for each variant
/// - `name()` method: Returns the error name (variant name as &str)
/// - `From<ErrorType> for GvmErrorDetails`: Converts error to GvmErrorDetails with serialization
/// - `TryFrom<GvmErrorDetails> for ErrorType`: Reconstructs original error from GvmErrorDetails
///
/// # Error Code Assignment
///
/// Error codes are automatically assigned starting from 1000, incrementing by 1 for each variant.
/// Variants that wrap `GvmErrorDetails` use the wrapped error's code instead.
///
/// # Special Handling for GvmErrorDetails Variants
///
/// Variants that wrap `GvmErrorDetails` (e.g., `SubError(GvmErrorDetails)`) are treated specially:
/// - `code()` returns the wrapped error's code
/// - `name()` returns the wrapped error's name
/// - `From` implementation passes through the wrapped error without serialization
///
/// # Requirements
///
/// The error enum must:
/// - Derive `BorshSerialize` and `BorshDeserialize` for serialization
/// - Derive or implement `Display` (typically via `thiserror::Error`)
/// - Have `gen_errors` crate in scope
///
/// # Example
///
/// ```rust,ignore
/// use gen_types_macros::GvmErrorType;
/// use gen_errors::gvm_error::GvmErrorDetails;
/// use borsh::{BorshSerialize, BorshDeserialize};
/// use thiserror::Error;
///
/// #[derive(Error, Debug, Clone, BorshSerialize, BorshDeserialize, GvmErrorType)]
/// enum MyError {
///     #[error("Invalid input: {0}")]
///     InvalidInput(String),
///
///     #[error("Value out of range: {0}")]
///     OutOfRange(u32),
///
///     #[error("Sub-error: {0}")]
///     SubError(GvmErrorDetails),
/// }
/// ```
///
/// This generates implementations equivalent to:
///
/// ```rust,ignore
/// impl MyError {
///     pub fn code(&self) -> u16 {
///         match self {
///             Self::InvalidInput(..) => 1000,
///             Self::OutOfRange(..) => 1001,
///             Self::SubError(ref err) => err.code,  // Uses wrapped error's code
///         }
///     }
///
///     pub fn name(&self) -> &str {
///         match self {
///             Self::InvalidInput(..) => "InvalidInput",
///             Self::OutOfRange(..) => "OutOfRange",
///             Self::SubError(ref err) => err.name.as_str(),  // Uses wrapped error's name
///         }
///     }
/// }
///
/// impl From<MyError> for GvmErrorDetails {
///     fn from(error: MyError) -> Self {
///         match error {
///             MyError::InvalidInput(..) | MyError::OutOfRange(..) => {
///                 let serialized_data = borsh::to_vec(&error).ok();
///                 GvmErrorDetails {
///                     code: error.code(),
///                     name: error.name().to_string(),
///                     msg: error.to_string(),
///                     serialized_data,
///                 }
///             }
///             MyError::SubError(err) => err,  // Pass through
///         }
///     }
/// }
///
/// impl TryFrom<GvmErrorDetails> for MyError {
///     type Error = &'static str;
///
///     fn try_from(gvm_base_error: GvmErrorDetails) -> Result<Self, Self::Error> {
///         if let Some(serialized_data) = gvm_base_error.serialized_data {
///             borsh::from_slice(&serialized_data)
///                 .map_err(|_| "Failed to deserialize")
///         } else {
///             Err("No serialized_data available")
///         }
///     }
/// }
/// ```
#[proc_macro_derive(GvmErrorType)]
pub fn gvm_error_type_derive(input: TokenStream) -> TokenStream {
    gvm_error_derive::gvm_error_derive_inner(input)
}
