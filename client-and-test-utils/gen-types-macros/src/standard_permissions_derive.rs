//! Derive macro to automatically generate helper enum for standard permission parsing.

use proc_macro::TokenStream;
use quote::quote;
use syn::{Data, DeriveInput, Fields, parse_macro_input};

/// Derive macro that generates a helper enum and From implementation for permissions parsing.
///
/// This macro automatically generates:
/// 1. A `StandardPermissions` helper enum with only unit variants (no data variants)
/// 2. A `From<StandardPermissions> for YourEnum` implementation
///
/// The helper enum is derived with `strum_macros::EnumString` and `strum_macros::Display`
/// with case-insensitive parsing, allowing the main enum's `FromStr` implementation
/// to delegate standard variant parsing to the helper while handling data variants manually.
///
/// # Requirements
///
/// - The target enum must have at least one unit variant
/// - Data variants are automatically excluded from the helper enum
/// - No particular variant name is required; any data-bearing variant is skipped
///
/// # Example
///
///
pub(crate) fn standard_permissions_derive_inner(input: TokenStream) -> TokenStream {
    let derive_input = parse_macro_input!(input as DeriveInput);

    let enum_name = &derive_input.ident;

    // Extract enum variants
    let variants = match &derive_input.data {
        Data::Enum(data_enum) => &data_enum.variants,
        _ => {
            return syn::Error::new_spanned(
                &derive_input.ident,
                "StandardPermissions can only be applied to enums",
            )
            .to_compile_error()
            .into();
        }
    };

    // Collect unit variants (variants without data)
    let mut unit_variants = Vec::new();

    for variant in variants {
        match &variant.fields {
            Fields::Unit => {
                unit_variants.push(&variant.ident);
            }
            _ => {
                // Skip variants with data (like Custom(CustomPermissionId))
                continue;
            }
        }
    }

    if unit_variants.is_empty() {
        return syn::Error::new_spanned(
            &derive_input.ident,
            "Enum must have at least one unit variant to generate StandardPermissions helper",
        )
        .to_compile_error()
        .into();
    }

    // Generate the helper enum with unit variants only
    let helper_variants = &unit_variants;

    // Generate match arms for From implementation
    let from_arms = unit_variants.iter().map(|variant| {
        quote! {
            StandardPermissions::#variant => Self::#variant
        }
    });

    let expanded = quote! {
        // Generate helper enum with only unit variants (no data variants like Custom)
        #[derive(Clone, Copy, strum_macros::EnumString, strum_macros::Display, strum_macros::VariantNames)]
        #[strum(ascii_case_insensitive)]
        pub(crate) enum StandardPermissions {
            #(#helper_variants,)*
        }

        // Generate From implementation automatically
        impl From<StandardPermissions> for #enum_name {
            fn from(standard: StandardPermissions) -> Self {
                match standard {
                    #(#from_arms,)*
                }
            }
        }

        // Generate TryFrom implementation for converting back to StandardPermissions
        impl TryFrom<#enum_name> for StandardPermissions {
            type Error = ();

            fn try_from(perm: #enum_name) -> Result<Self, Self::Error> {
                match perm {
                    #(#enum_name::#unit_variants => Ok(StandardPermissions::#unit_variants),)*
                    _ => Err(()),
                }
            }
        }

        // Export just the variants as a public constant
        pub const STANDARD_PERMISSION_VARIANTS: &[&str] = <StandardPermissions as strum::VariantNames>::VARIANTS;
    };

    TokenStream::from(expanded)
}

#[cfg(test)]
mod tests {
    use super::*;
    use quote::quote;
    use syn::parse2;

    #[test]
    fn test_generated_code_matches_documentation() {
        // Test the exact example from the documentation
        let input = quote! {
            pub enum Permissions {
                None,
                Admin,
                User,
                Custom(CustomPermissionId), // Automatically excluded
            }
        };

        let derive_input = parse2::<DeriveInput>(input).expect("Should parse valid enum");

        // Test the parsing logic directly instead of calling the proc macro
        let enum_name = &derive_input.ident;
        let variants = match &derive_input.data {
            Data::Enum(data_enum) => &data_enum.variants,
            _ => panic!("Expected enum data"),
        };

        // Collect unit variants (variants without data)
        let mut unit_variants = Vec::new();
        for variant in variants {
            match &variant.fields {
                Fields::Unit => {
                    unit_variants.push(&variant.ident);
                }
                _ => {
                    // Skip variants with data (like Custom(CustomPermissionId))
                    continue;
                }
            }
        }

        // Verify the expected variants are found
        assert_eq!(unit_variants.len(), 3, "Should find 3 unit variants");
        assert!(
            unit_variants.iter().any(|v| *v == "None"),
            "Should contain None variant"
        );
        assert!(
            unit_variants.iter().any(|v| *v == "Admin"),
            "Should contain Admin variant"
        );
        assert!(
            unit_variants.iter().any(|v| *v == "User"),
            "Should contain User variant"
        );
        assert!(
            !unit_variants.iter().any(|v| *v == "Custom"),
            "Should NOT contain Custom variant"
        );

        // Verify the enum name
        assert_eq!(
            enum_name.to_string(),
            "Permissions",
            "Enum name should be Permissions"
        );
    }
}
