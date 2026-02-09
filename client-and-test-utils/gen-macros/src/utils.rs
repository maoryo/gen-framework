//! Shared utilities for macro generation
//!
//! This module provides common utilities used across the macro system including
//! parameter extraction, attribute filtering, and component identification.

use crate::attribute_names::FILTERED_MACRO_ATTRIBUTES;
use syn::{Attribute, ItemMod, Signature};

/// Configuration for attribute filtering behavior
#[derive(Debug, Clone)]
pub(crate) struct AttributeFilterConfig {
    /// Specific attribute to exclude (e.g., the triggering attribute)
    pub exclude_specific: Option<String>,
    /// Whether to exclude all macro attributes that could cause recursion
    pub exclude_macro_attributes: bool,
}

impl AttributeFilterConfig {
    /// Configuration for async generation (excludes triggering attribute and common macro attributes)
    pub(crate) fn for_async_generation(triggering_attribute: &str) -> Self {
        Self {
            exclude_specific: Some(triggering_attribute.to_string()),
            exclude_macro_attributes: true,
        }
    }
}

/// Get the last segment of an attribute path as a string
/// Handles both bare attributes (e.g., `#[gas]`) and namespaced attributes (e.g., `#[genie::gas]`)
fn get_attribute_name(attr: &Attribute) -> Option<String> {
    // Try to get single identifier first
    if let Some(ident) = attr.path().get_ident() {
        return Some(ident.to_string());
    }

    // Otherwise get the last segment for namespaced attributes
    attr.path()
        .segments
        .last()
        .map(|segment| segment.ident.to_string())
}

/// Filters attributes based on configuration to prevent recursion and unwanted attribute propagation
pub(crate) fn filter_attributes_with_config(
    attrs: &[Attribute],
    config: AttributeFilterConfig,
) -> Vec<Attribute> {
    attrs
        .iter()
        .filter(|attr| {
            if let Some(attr_name) = get_attribute_name(attr) {
                // Check if this is the specific attribute to exclude
                if let Some(ref exclude_specific) = config.exclude_specific
                    && attr_name == *exclude_specific
                {
                    return false;
                }

                // Check if we should exclude macro attributes
                if config.exclude_macro_attributes {
                    // macro attributes that could cause recursion
                    let is_macro_attribute =
                        FILTERED_MACRO_ATTRIBUTES.contains(&attr_name.as_str());

                    if is_macro_attribute {
                        return false;
                    }
                }

                true
            } else {
                // Keep attributes without identifiable names
                true
            }
        })
        .cloned()
        .collect()
}

/// Convenience function for async generation attribute filtering
pub(crate) fn filter_attributes_for_async_generation(
    attrs: &[Attribute],
    triggering_attribute: &str,
) -> Vec<Attribute> {
    filter_attributes_with_config(
        attrs,
        AttributeFilterConfig::for_async_generation(triggering_attribute),
    )
}

/// Check if a method signature is async
pub(crate) fn is_method_async(sig: &Signature) -> bool {
    sig.asyncness.is_some()
}

/// Check if attributes contain the target attribute
/// Supports both bare attributes (e.g., `#[gas]`) and namespaced attributes (e.g., `#[genie::gas]`)
pub(crate) fn has_target_attribute(attrs: &[Attribute], target: &str) -> bool {
    attrs
        .iter()
        .any(|attr| get_attribute_name(attr).is_some_and(|name| name == target))
}

/// Extract module name as string from ItemMod
pub(crate) fn get_module_name(module: &ItemMod) -> String {
    module.ident.to_string()
}

/// Check if a module is a root component based on its name
pub(crate) fn is_root_component(module: &ItemMod) -> bool {
    get_module_name(module) == crate::attribute_names::ROOT_MODULE_NAME
}

#[cfg(test)]
mod tests {
    use super::*;
    use googletest::prelude::*;
    use syn::{ItemFn, parse_quote};

    /// Test AttributeFilterConfig for async generation
    #[test]
    fn test_attribute_filter_config_for_async_generation() {
        let config = AttributeFilterConfig::for_async_generation("test_attr");

        assert_that!(config.exclude_specific, some(eq("test_attr")));
        assert_that!(config.exclude_macro_attributes, eq(true));
    }

    /// Test filter_attributes_with_config excluding specific attribute
    #[test]
    fn test_filter_attributes_with_config_exclude_specific() {
        let item: ItemFn = parse_quote! {
            #[test_attr]
            #[allow(dead_code)]
            #[view]
            fn test_function() {}
        };

        let config = AttributeFilterConfig {
            exclude_specific: Some("test_attr".to_string()),
            exclude_macro_attributes: false,
        };
        let filtered = filter_attributes_with_config(&item.attrs, config);

        // Should exclude test_attr but keep others
        assert_eq!(filtered.len(), 2);
        let attr_names: Vec<String> = filtered
            .iter()
            .map(|attr| {
                attr.path()
                    .get_ident()
                    .expect("Expected simple attribute identifier")
                    .to_string()
            })
            .collect();
        assert_that!(attr_names, contains(eq("allow")));
        assert_that!(attr_names, contains(eq("view")));
        assert_that!(attr_names, not(contains(eq("test_attr"))));
    }

    /// Test filter_attributes_with_config excluding macro attributes
    #[test]
    fn test_filter_attributes_with_config_exclude_macro_attributes() {
        let item: ItemFn = parse_quote! {
            #[allow(dead_code)]
            #[view]
            #[install]
            fn test_function() {}
        };

        let config = AttributeFilterConfig {
            exclude_specific: None,
            exclude_macro_attributes: true,
        };
        let filtered = filter_attributes_with_config(&item.attrs, config);

        // Should exclude macro attributes (view, install) but keep allow
        assert_eq!(filtered.len(), 1);
        let attr_name = filtered[0]
            .path()
            .get_ident()
            .expect("Expected simple attribute identifier")
            .to_string();
        assert_eq!(attr_name, "allow");
    }

    /// Test filter_attributes_for_async_generation convenience function
    #[test]
    fn test_filter_attributes_for_async_generation() {
        let item: ItemFn = parse_quote! {
            #[view]
            #[allow(dead_code)]
            #[install]
            fn test_function() {}
        };

        let filtered = filter_attributes_for_async_generation(&item.attrs, "view");

        // Should exclude view (triggering attribute) and install (macro attribute)
        assert_eq!(filtered.len(), 1);
        let attr_name = filtered[0]
            .path()
            .get_ident()
            .expect("Expected simple attribute identifier")
            .to_string();
        assert_eq!(attr_name, "allow");
    }

    /// Test is_method_async with async method
    #[test]
    fn test_is_method_async_with_async_method() {
        let func: ItemFn = parse_quote! {
            async fn test_function() -> String {
                "test".to_string()
            }
        };

        assert_that!(is_method_async(&func.sig), eq(true));
    }

    /// Test is_method_async with sync method
    #[test]
    fn test_is_method_async_with_sync_method() {
        let func: ItemFn = parse_quote! {
            fn test_function() -> String {
                "test".to_string()
            }
        };

        assert_that!(is_method_async(&func.sig), eq(false));
    }

    /// Test has_target_attribute when attribute exists
    #[test]
    fn test_has_target_attribute_exists() {
        let item: ItemFn = parse_quote! {
            #[view]
            #[allow(dead_code)]
            fn test_function() {}
        };

        assert_that!(has_target_attribute(&item.attrs, "view"), eq(true));
        assert_that!(has_target_attribute(&item.attrs, "allow"), eq(true));
    }

    /// Test has_target_attribute when attribute doesn't exist
    #[test]
    fn test_has_target_attribute_not_exists() {
        let item: ItemFn = parse_quote! {
            #[view]
            #[allow(dead_code)]
            fn test_function() {}
        };

        assert_that!(has_target_attribute(&item.attrs, "entry"), eq(false));
        assert_that!(has_target_attribute(&item.attrs, "nonexistent"), eq(false));
    }

    /// Test has_target_attribute with namespaced attributes (e.g., genie::gas)
    #[test]
    fn test_has_target_attribute_namespaced() {
        let item: ItemFn = parse_quote! {
            #[genie::gas(min_gas = 1000)]
            #[genie::view]
            #[allow(dead_code)]
            fn test_function() {}
        };

        // Should match the last segment of namespaced attributes
        assert_that!(has_target_attribute(&item.attrs, "gas"), eq(true));
        assert_that!(has_target_attribute(&item.attrs, "view"), eq(true));
        assert_that!(has_target_attribute(&item.attrs, "allow"), eq(true));

        // Should not match the namespace itself
        assert_that!(has_target_attribute(&item.attrs, "genie"), eq(false));
        assert_that!(has_target_attribute(&item.attrs, "entry"), eq(false));
    }

    /// Test filter_attributes_with_config with namespaced attributes
    #[test]
    fn test_filter_attributes_with_config_namespaced() {
        let item: ItemFn = parse_quote! {
            #[genie::view]
            #[allow(dead_code)]
            #[genie::gas(min_gas = 1000)]
            fn test_function() {}
        };

        let config = AttributeFilterConfig {
            exclude_specific: Some("gas".to_string()),
            exclude_macro_attributes: true,
        };
        let filtered = filter_attributes_with_config(&item.attrs, config);

        // Should exclude genie::view (macro attribute) and genie::gas (specific exclusion)
        // Should keep allow
        assert_eq!(filtered.len(), 1);
        assert_that!(has_target_attribute(&filtered, "allow"), eq(true));
        assert_that!(has_target_attribute(&filtered, "view"), eq(false));
        assert_that!(has_target_attribute(&filtered, "gas"), eq(false));
    }

    /// Test get_module_name
    #[test]
    fn test_get_module_name() {
        let module: ItemMod = parse_quote! {
            pub mod test_module {
                fn test_function() {}
            }
        };

        assert_that!(get_module_name(&module), eq("test_module"));
    }

    /// Test is_root_component with root module
    #[test]
    fn test_is_root_component_true() {
        let module: ItemMod = parse_quote! {
            pub mod root {
                fn test_function() {}
            }
        };

        assert_that!(is_root_component(&module), eq(true));
    }

    /// Test is_root_component with non-root module
    #[test]
    fn test_is_root_component_false() {
        let module: ItemMod = parse_quote! {
            pub mod worker {
                fn test_function() {}
            }
        };

        assert_that!(is_root_component(&module), eq(false));
    }
}
