//! Tests for the parse_permission! macro
//!
//! Note: These tests are mainly compile-time tests to ensure the macro generates
//! valid code. Full functionality tests are in the gen-types crate and the example.

use crate::parse_permission_macro::parse_permission_str;
use quote::{ToTokens, quote};
use syn::{Expr, Lit, Path, parse2};

/// Helper function to compare two TokenStreams by parsing them as expressions
fn assert_tokens_equal(actual: proc_macro2::TokenStream, expected: proc_macro2::TokenStream) {
    let actual_expr: Expr = parse2(actual).expect("Failed to parse actual tokens as expression");
    let expected_expr: Expr =
        parse2(expected).expect("Failed to parse expected tokens as expression");

    // Compare the AST structures directly
    assert_expr_equal(&actual_expr, &expected_expr);
}

/// Compare two expressions for structural equality
fn assert_expr_equal(actual: &Expr, expected: &Expr) {
    match (actual, expected) {
        (Expr::Path(actual_path), Expr::Path(expected_path)) => {
            assert_path_equal(&actual_path.path, &expected_path.path);
        }
        (Expr::Call(actual_call), Expr::Call(expected_call)) => {
            assert_expr_equal(&actual_call.func, &expected_call.func);
            assert_eq!(actual_call.args.len(), expected_call.args.len());
            for (actual_arg, expected_arg) in actual_call.args.iter().zip(expected_call.args.iter())
            {
                assert_expr_equal(actual_arg, expected_arg);
            }
        }
        (Expr::Lit(actual_lit), Expr::Lit(expected_lit)) => {
            assert_lit_equal(&actual_lit.lit, &expected_lit.lit);
        }
        _ => {
            // Fallback to string comparison for complex cases
            assert_eq!(
                actual.to_token_stream().to_string(),
                expected.to_token_stream().to_string()
            );
        }
    }
}

/// Compare two paths for equality
fn assert_path_equal(actual: &Path, expected: &Path) {
    assert_eq!(actual.segments.len(), expected.segments.len());
    for (actual_seg, expected_seg) in actual.segments.iter().zip(expected.segments.iter()) {
        assert_eq!(actual_seg.ident, expected_seg.ident);
    }
}

/// Compare two literals for equality
fn assert_lit_equal(actual: &Lit, expected: &Lit) {
    match (actual, expected) {
        (Lit::Int(actual_int), Lit::Int(expected_int)) => {
            assert_eq!(actual_int.base10_digits(), expected_int.base10_digits());
        }
        _ => {
            assert_eq!(
                actual.to_token_stream().to_string(),
                expected.to_token_stream().to_string()
            );
        }
    }
}

#[test]
fn test_parse_permission_str_basic_permissions() {
    // Test that parse_permission_str correctly generates tokens for basic permissions

    let admin_result = parse_permission_str("Admin").expect("Admin should parse");
    let admin_expected = quote! { genie::Permissions::Admin };
    assert_tokens_equal(admin_result, admin_expected);

    let user_result = parse_permission_str("User").expect("User should parse");
    let user_expected = quote! { genie::Permissions::User };
    assert_tokens_equal(user_result, user_expected);

    let none_result = parse_permission_str("None").expect("None should parse");
    let none_expected = quote! { genie::Permissions::None };
    assert_tokens_equal(none_result, none_expected);
}

#[test]
fn test_parse_permission_str_custom_permissions() {
    // Test that parse_permission_str correctly generates tokens for custom permissions

    // Test uppercase Custom
    let custom123_result = parse_permission_str("Custom(123)").expect("Custom(123) should parse");
    let custom123_expected = quote! {
        genie::Permissions::Custom(genie::CustomPermissionId::new(123u32))
    };
    assert_tokens_equal(custom123_result, custom123_expected);

    let custom0_result = parse_permission_str("Custom(0)").expect("Custom(0) should parse");
    let custom0_expected = quote! {
        genie::Permissions::Custom(genie::CustomPermissionId::new(0u32))
    };
    assert_tokens_equal(custom0_result, custom0_expected);

    // Test lowercase custom
    let custom_lower123_result =
        parse_permission_str("custom(123)").expect("custom(123) should parse");
    let custom_lower123_expected = quote! {
        genie::Permissions::Custom(genie::CustomPermissionId::new(123u32))
    };
    assert_tokens_equal(custom_lower123_result, custom_lower123_expected);

    let custom_lower0_result = parse_permission_str("custom(0)").expect("custom(0) should parse");
    let custom_lower0_expected = quote! {
        genie::Permissions::Custom(genie::CustomPermissionId::new(0u32))
    };
    assert_tokens_equal(custom_lower0_result, custom_lower0_expected);
}

#[test]
fn test_parse_permission_str_error_cases() {
    // Test that invalid permission strings return errors
    assert!(parse_permission_str("InvalidPermission").is_err());
    assert!(parse_permission_str("UNKNOWN_PERM").is_err()); // completely invalid permission
    assert!(parse_permission_str("Admin_Role").is_err()); // underscore not supported
    assert!(parse_permission_str("Custom").is_err());
    assert!(parse_permission_str("Custom()").is_err());
    assert!(parse_permission_str("Custom(abc)").is_err());
    assert!(parse_permission_str("").is_err());
}

#[test]
fn test_parse_permission_str_all_basic_variants() {
    // Test all basic permission variants (uppercase and lowercase)
    let basic_permissions = vec![
        ("None", "None"),
        ("All", "All"),
        ("System", "System"),
        ("Owner", "Owner"),
        ("Admin", "Admin"),
        ("User", "User"),
        ("Temporary", "Temporary"),
        ("none", "None"),
        ("all", "All"),
        ("system", "System"),
        ("owner", "Owner"),
        ("admin", "Admin"),
        ("user", "User"),
        ("temporary", "Temporary"),
        ("ADMIN", "Admin"),   // all caps should work too
        ("SYSTEM", "System"), // all caps should work too
    ];

    for (input, expected_variant) in basic_permissions {
        let result = parse_permission_str(input);
        assert!(result.is_ok(), "Failed to parse basic permission: {input}");

        // Create the expected token stream for this variant
        let expected = match expected_variant {
            "None" => quote! { genie::Permissions::None },
            "All" => quote! { genie::Permissions::All },
            "System" => quote! { genie::Permissions::System },
            "Owner" => quote! { genie::Permissions::Owner },
            "Admin" => quote! { genie::Permissions::Admin },
            "User" => quote! { genie::Permissions::User },
            "Temporary" => quote! { genie::Permissions::Temporary },
            _ => panic!("Unknown variant: {expected_variant}"),
        };

        // Compare the generated tokens with the expected structure
        let generated = result.expect("Should have parsed successfully");
        assert_tokens_equal(generated, expected);
    }
}

#[test]
fn test_parse_permission_str_custom_edge_cases() {
    // Test edge cases for custom permissions

    let max_result =
        parse_permission_str("Custom(4294967295)").expect("Custom(u32::MAX) should parse");
    let max_expected = quote! {
        genie::Permissions::Custom(genie::CustomPermissionId::new(4294967295u32))
    };

    // Compare the generated tokens with the expected structure
    assert_tokens_equal(max_result, max_expected);

    // Test with u32::MAX (lowercase)
    let max_lower_result =
        parse_permission_str("custom(4294967295)").expect("custom(u32::MAX) should parse");
    let max_lower_expected = quote! {
        genie::Permissions::Custom(genie::CustomPermissionId::new(4294967295u32))
    };
    assert_tokens_equal(max_lower_result, max_lower_expected);

    // Whitespace tolerated
    let ws_result = parse_permission_str("custom( 123 )").expect("custom( 123 ) should parse");
    let ws_expected = quote! {
        genie::Permissions::Custom(genie::CustomPermissionId::new(123u32))
    };
    assert_tokens_equal(ws_result, ws_expected);

    // Test that values larger than u32::MAX fail
    assert!(parse_permission_str("Custom(4294967296)").is_err());
    assert!(parse_permission_str("custom(4294967296)").is_err());

    // Test negative values fail
    assert!(parse_permission_str("Custom(-1)").is_err());
    assert!(parse_permission_str("custom(-1)").is_err());
}
