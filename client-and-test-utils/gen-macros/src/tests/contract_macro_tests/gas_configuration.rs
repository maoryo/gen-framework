//! Tests for gas configuration (min_gas, max_gas)

#[cfg(test)]
mod tests {
    use crate::contract_macro::parsing::extract_component_info;
    use crate::tests::custom_matchers::contains_patterns;
    use googletest::prelude::*;
    use syn::{ItemMod, parse_quote};

    /// Test inline gas configuration variations (none, min only, max only, both)
    #[test]
    fn test_inline_gas_config_variations() {
        let module: ItemMod = parse_quote! {
            pub mod test {
                use genie::{view, Result};

                pub struct Test;

                impl Test {
                    #[view]
                    pub fn no_gas() -> Result<String> {
                        Ok("none".to_string())
                    }

                    #[view(min_gas=100)]
                    pub fn min_only() -> Result<String> {
                        Ok("min".to_string())
                    }

                    #[view(max_gas=1000)]
                    pub fn max_only() -> Result<String> {
                        Ok("max".to_string())
                    }

                    #[view(min_gas=100, max_gas=1000)]
                    pub fn both() -> Result<String> {
                        Ok("both".to_string())
                    }
                }
            }
        };

        let info = extract_component_info(&module).expect("Failed to extract component info");
        assert_eq!(info.entry_functions.len(), 4);

        let no_gas = info
            .entry_functions
            .iter()
            .find(|f| f.name == "no_gas")
            .unwrap();
        assert_eq!(no_gas.min_gas, None);
        assert_eq!(no_gas.max_gas, None);

        let min_only = info
            .entry_functions
            .iter()
            .find(|f| f.name == "min_only")
            .unwrap();
        assert_eq!(min_only.min_gas, Some(100));
        assert_eq!(min_only.max_gas, None);

        let max_only = info
            .entry_functions
            .iter()
            .find(|f| f.name == "max_only")
            .unwrap();
        assert_eq!(max_only.min_gas, None);
        assert_eq!(max_only.max_gas, Some(1000));

        let both = info
            .entry_functions
            .iter()
            .find(|f| f.name == "both")
            .unwrap();
        assert_eq!(both.min_gas, Some(100));
        assert_eq!(both.max_gas, Some(1000));
    }

    /// Test standalone gas configuration variations (min only, max only, both)
    #[test]
    fn test_standalone_gas_config_variations() {
        let module: ItemMod = parse_quote! {
            pub mod test {
                use genie::{view, Result};

                pub struct Test;

                impl Test {
                    #[view]
                    #[gas(min_gas=100)]
                    pub fn min_only() -> Result<String> {
                        Ok("min".to_string())
                    }

                    #[view]
                    #[gas(max_gas=1000)]
                    pub fn max_only() -> Result<String> {
                        Ok("max".to_string())
                    }

                    #[view]
                    #[gas(min_gas=100, max_gas=1000)]
                    pub fn both() -> Result<String> {
                        Ok("both".to_string())
                    }
                }
            }
        };

        let info = extract_component_info(&module).expect("Failed to extract component info");
        assert_eq!(info.entry_functions.len(), 3);

        let min_only = info
            .entry_functions
            .iter()
            .find(|f| f.name == "min_only")
            .unwrap();
        assert_eq!(min_only.min_gas, Some(100));
        assert_eq!(min_only.max_gas, None);

        let max_only = info
            .entry_functions
            .iter()
            .find(|f| f.name == "max_only")
            .unwrap();
        assert_eq!(max_only.min_gas, None);
        assert_eq!(max_only.max_gas, Some(1000));

        let both = info
            .entry_functions
            .iter()
            .find(|f| f.name == "both")
            .unwrap();
        assert_eq!(both.min_gas, Some(100));
        assert_eq!(both.max_gas, Some(1000));
    }

    /// Test that gas configuration works on all entry point types
    #[test]
    fn test_gas_on_all_entry_point_types() {
        let module: ItemMod = parse_quote! {
            pub mod test {
                use genie::{view, owner, public, private, Result};

                pub struct Test;

                impl Test {
                    #[view(min_gas=50, max_gas=500)]
                    pub fn view_method() -> Result<String> {
                        Ok("view".to_string())
                    }

                    #[owner]
                    #[gas(min_gas=100, max_gas=1000)]
                    pub fn owner_method() -> Result<()> {
                        Ok(())
                    }

                    #[public(min_gas=200, max_gas=2000)]
                    pub fn public_method() -> Result<u64> {
                        Ok(42)
                    }

                    #[private]
                    #[gas(min_gas=300, max_gas=3000)]
                    pub fn system_method() -> Result<bool> {
                        Ok(true)
                    }
                }
            }
        };

        let info = extract_component_info(&module).expect("Failed to extract component info");

        let view_func = info
            .entry_functions
            .iter()
            .find(|f| f.name == "view_method")
            .unwrap();
        assert_eq!(view_func.min_gas, Some(50));
        assert_eq!(view_func.max_gas, Some(500));

        let owner_func = info
            .entry_functions
            .iter()
            .find(|f| f.name == "owner_method")
            .unwrap();
        assert_eq!(owner_func.min_gas, Some(100));
        assert_eq!(owner_func.max_gas, Some(1000));

        let public_func = info
            .entry_functions
            .iter()
            .find(|f| f.name == "public_method")
            .unwrap();
        assert_eq!(public_func.min_gas, Some(200));
        assert_eq!(public_func.max_gas, Some(2000));

        let system_func = info
            .private_functions
            .iter()
            .find(|f| f.name == "system_method")
            .unwrap();
        assert_eq!(system_func.min_gas, Some(300));
        assert_eq!(system_func.max_gas, Some(3000));
    }

    /// Test conflict detection: inline and standalone gas attributes cannot be mixed
    #[test]
    fn test_gas_conflict_inline_vs_standalone() {
        let module: ItemMod = parse_quote! {
            pub mod test {
                use genie::{view, Result};

                pub struct Test;

                impl Test {
                    #[view(min_gas=50)]
                    #[gas(max_gas=500)]
                    pub fn test_method() -> Result<String> {
                        Ok("test".to_string())
                    }
                }
            }
        };

        let result = extract_component_info(&module);
        assert!(result.is_err());
        if let Err(err) = result {
            let err_msg = err.to_string();
            assert_that!(
                err_msg.as_str(),
                contains_patterns(&[
                    "Cannot use both inline gas configuration",
                    "and separate #[gas(...)] attribute"
                ])
            );
        }
    }

    /// Test mixing bare and namespaced attributes in the same module
    #[test]
    fn test_mixed_bare_and_namespaced_attributes() {
        let module: ItemMod = parse_quote! {
            pub mod test {
                use genie::Result;

                pub struct Test;

                impl Test {
                    // Bare attribute with inline gas
                    #[view(min_gas=100, max_gas=1000)]
                    pub fn bare_view_inline() -> Result<String> {
                        Ok("bare_view_inline".to_string())
                    }

                    // Namespaced attribute with inline gas
                    #[genie::view(min_gas=200, max_gas=2000)]
                    pub fn namespaced_view_inline() -> Result<String> {
                        Ok("namespaced_view_inline".to_string())
                    }

                    // Bare attribute with standalone gas
                    #[owner]
                    #[gas(min_gas=300)]
                    pub fn bare_owner_standalone() -> Result<String> {
                        Ok("bare_owner_standalone".to_string())
                    }

                    // Namespaced attribute with standalone namespaced gas
                    #[genie::owner]
                    #[genie::gas(max_gas=4000)]
                    pub fn namespaced_owner_standalone() -> Result<String> {
                        Ok("namespaced_owner_standalone".to_string())
                    }

                    // Bare attribute with namespaced standalone gas
                    #[public]
                    #[genie::gas(min_gas=500, max_gas=5000)]
                    pub fn bare_public_with_namespaced_gas() -> Result<String> {
                        Ok("bare_public_with_namespaced_gas".to_string())
                    }

                    // Namespaced attribute with bare standalone gas
                    #[genie::public]
                    #[gas(min_gas=600)]
                    pub fn namespaced_public_with_bare_gas() -> Result<String> {
                        Ok("namespaced_public_with_bare_gas".to_string())
                    }

                    // No gas configuration (bare)
                    #[view]
                    pub fn bare_view_no_gas() -> Result<String> {
                        Ok("bare_view_no_gas".to_string())
                    }

                    // No gas configuration (namespaced)
                    #[genie::view]
                    pub fn namespaced_view_no_gas() -> Result<String> {
                        Ok("namespaced_view_no_gas".to_string())
                    }
                }
            }
        };

        let info = extract_component_info(&module)
            .expect("Failed to extract component info with mixed attributes");

        // All should be recognized as entry functions
        assert_eq!(info.entry_functions.len(), 8);

        // Test bare inline
        let bare_inline = info
            .entry_functions
            .iter()
            .find(|f| f.name == "bare_view_inline")
            .expect("bare_view_inline not found");
        assert_eq!(bare_inline.min_gas, Some(100));
        assert_eq!(bare_inline.max_gas, Some(1000));

        // Test namespaced inline
        let namespaced_inline = info
            .entry_functions
            .iter()
            .find(|f| f.name == "namespaced_view_inline")
            .expect("namespaced_view_inline not found");
        assert_eq!(namespaced_inline.min_gas, Some(200));
        assert_eq!(namespaced_inline.max_gas, Some(2000));

        // Test bare with standalone bare gas
        let bare_standalone = info
            .entry_functions
            .iter()
            .find(|f| f.name == "bare_owner_standalone")
            .expect("bare_owner_standalone not found");
        assert_eq!(bare_standalone.min_gas, Some(300));
        assert_eq!(bare_standalone.max_gas, None);

        // Test namespaced with standalone namespaced gas
        let namespaced_standalone = info
            .entry_functions
            .iter()
            .find(|f| f.name == "namespaced_owner_standalone")
            .expect("namespaced_owner_standalone not found");
        assert_eq!(namespaced_standalone.min_gas, None);
        assert_eq!(namespaced_standalone.max_gas, Some(4000));

        // Test bare with namespaced gas
        let bare_with_namespaced = info
            .entry_functions
            .iter()
            .find(|f| f.name == "bare_public_with_namespaced_gas")
            .expect("bare_public_with_namespaced_gas not found");
        assert_eq!(bare_with_namespaced.min_gas, Some(500));
        assert_eq!(bare_with_namespaced.max_gas, Some(5000));

        // Test namespaced with bare gas
        let namespaced_with_bare = info
            .entry_functions
            .iter()
            .find(|f| f.name == "namespaced_public_with_bare_gas")
            .expect("namespaced_public_with_bare_gas not found");
        assert_eq!(namespaced_with_bare.min_gas, Some(600));
        assert_eq!(namespaced_with_bare.max_gas, None);

        // Test bare without gas
        let bare_no_gas = info
            .entry_functions
            .iter()
            .find(|f| f.name == "bare_view_no_gas")
            .expect("bare_view_no_gas not found");
        assert_eq!(bare_no_gas.min_gas, None);
        assert_eq!(bare_no_gas.max_gas, None);

        // Test namespaced without gas
        let namespaced_no_gas = info
            .entry_functions
            .iter()
            .find(|f| f.name == "namespaced_view_no_gas")
            .expect("namespaced_view_no_gas not found");
        assert_eq!(namespaced_no_gas.min_gas, None);
        assert_eq!(namespaced_no_gas.max_gas, None);
    }

    /// Test validation: min_gas must be less than or equal to max_gas
    #[test]
    fn test_gas_validation_min_greater_than_max() {
        let module: ItemMod = parse_quote! {
            pub mod test {
                use genie::{view, Result};

                pub struct Test;

                impl Test {
                    #[view(min_gas=1000, max_gas=100)]
                    pub fn invalid_gas() -> Result<String> {
                        Ok("invalid".to_string())
                    }
                }
            }
        };

        let result = extract_component_info(&module);
        assert!(result.is_err());
        if let Err(err) = result {
            let err_msg = err.to_string();
            assert_that!(
                err_msg.as_str(),
                contains_patterns(&["min_gas", "cannot be greater than", "max_gas"])
            );
        }
    }
}
