//! # Parse Permission Macro
//!
//! This macro provides a convenient way to parse string literals into `Permissions` enum values
//! at compile time or runtime.
//!
//! ## Usage
//!
//! ```rust,ignore
//! use gen_macros::parse_permission;
//! use genie::Permissions;
//!
//! // Parse a basic permission
//! let perm = parse_permission!("Admin");
//! assert_eq!(perm, Permissions::Admin);
//!
//! // Parse a custom permission
//! let custom_perm = parse_permission!("Custom(123)");
//! assert_eq!(custom_perm, Permissions::Custom(CustomPermissionId::new(123)));
//! ```
//!
//! ## Error Handling
//!
//! The macro will generate a compile-time error for invalid permission strings when used with
//! string literals, or a runtime error when used with variables.

use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::{Expr, LitStr, parse_macro_input};

pub(crate) fn parse_permission_impl(input: TokenStream) -> TokenStream {
    let input_expr = parse_macro_input!(input as Expr);

    // Check if it's a string literal for compile-time parsing
    if let Expr::Lit(expr_lit) = &input_expr
        && let syn::Lit::Str(lit_str) = &expr_lit.lit
    {
        // Compile-time parsing for string literals
        return parse_permission_compile_time(lit_str);
    }

    // Runtime parsing for variables
    parse_permission_runtime(input_expr)
}

fn parse_permission_compile_time(lit_str: &LitStr) -> TokenStream {
    let permission_str = lit_str.value();

    // Parse the permission at compile time
    match parse_permission_str(&permission_str) {
        Ok(tokens) => tokens.into(),
        Err(error_msg) => {
            // Generate a compile-time error
            syn::Error::new_spanned(lit_str, error_msg)
                .to_compile_error()
                .into()
        }
    }
}

fn parse_permission_runtime(input_expr: Expr) -> TokenStream {
    let tokens = quote! {
        {
            use ::core::str::FromStr;
            let __s: &str = ::core::convert::AsRef::<str>::as_ref(&#input_expr);
            match ::genie::Permissions::from_str(__s) {
                Ok(permission) => permission,
                Err(error) => panic!("Failed to parse permission: {}", error),
            }
        }
    };
    tokens.into()
}

pub(crate) fn parse_permission_str(s: &str) -> Result<TokenStream2, String> {
    // For compile-time parsing, we'll generate code that uses the runtime parsing
    // This ensures we stay in sync with the runtime implementation automatically
    let input = s.trim();
    // Try to parse as a custom permission first (case-insensitive)
    if let Some(result) = try_parse_custom_permission(input) {
        return result;
    }

    // For standard permission variants, generate code that uses the runtime parser
    // but also validate at compile time that the permission is valid
    match validate_standard_permission(input) {
        Ok(variant_name) => {
            let variant_ident = syn::Ident::new(variant_name, proc_macro2::Span::call_site());
            Ok(quote! { ::genie::Permissions::#variant_ident })
        }
        Err(err) => Err(err),
    }
}
/// Validate a standard permission string by attempting to parse it using the same logic as runtime
/// Returns the canonical variant name if valid
fn validate_standard_permission(s: &str) -> Result<&'static str, String> {
    // Use the same approach as the runtime implementation
    use core::str::FromStr;

    // Try to parse using the runtime FromStr implementation
    match gen_permissions::Permissions::from_str(s) {
        Ok(permission) => {
            // Use strum's Display to get the canonical string representation
            let canonical_name = permission.to_string();
            // We need to return a static str, so we'll map back to the known variants
            // This uses the exported standard permission variants constant
            for &variant in gen_permissions::STANDARD_PERMISSION_VARIANTS {
                if canonical_name.eq_ignore_ascii_case(variant) {
                    return Ok(variant);
                }
            }
            Err(format!(
                "Internal error: unexpected variant after parsing: {canonical_name}",
            ))
        }
        Err(_) => {
            // If parsing failed, generate error with all valid options from the exported constant
            let standard_variants = gen_permissions::STANDARD_PERMISSION_VARIANTS.to_vec();
            let variant_list = standard_variants.join(", ");
            Err(format!(
                "Unknown permission: '{s}'. Valid permissions are: {variant_list}, Custom(value) (case-insensitive)"
            ))
        }
    }
}

/// Try to parse a custom permission in the format "custom(value)" (case-insensitive)
fn try_parse_custom_permission(s: &str) -> Option<Result<TokenStream2, String>> {
    match gen_permissions::parse_custom_permission_value(s) {
        Some(Ok(value)) => Some(Ok(quote! {
            ::genie::Permissions::Custom(::genie::CustomPermissionId::new(#value))
        })),
        Some(Err(err)) => Some(Err(err)),
        None => None,
    }
}
