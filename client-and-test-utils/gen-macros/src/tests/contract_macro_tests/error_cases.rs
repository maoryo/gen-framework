//! Tests for error conditions and edge cases

#[cfg(test)]
mod tests {
    use crate::contract_macro::contract_macro_impl;
    use crate::contract_macro::parsing::extract_component_info;
    use crate::contract_macro::validation::validate_install_first_param_return_value;
    use proc_macro2::TokenStream as TokenStream2;
    use quote::quote;
    use syn::{ItemFn, ItemMod, parse_quote};

    /// Test error when root module is missing
    #[test]
    fn protocol_missing_root_module_error() {
        let protocol_module: ItemMod = parse_quote! {
            pub mod error_test {
                pub mod user {
                    use genie::{install, view};

                    pub struct User;

                    impl User {
                        #[install]
                        pub async fn install() -> genie::Result<()> {
                            Ok(())
                        }

                        #[view]
                        pub fn query() -> genie::Result<String> {
                            Ok("data".to_string())
                        }
                    }
                }
            }
        };

        let result = contract_macro_impl(TokenStream2::new(), quote! { #protocol_module });
        let result_str = result.to_string();

        // The macro should either produce a compile error or gracefully handle missing root module
        // If it compiles, verify that user component still gets processed
        assert!(result_str.contains("user") || result_str.contains("compile_error"));
    }

    /// Test contract macro edge cases with minimal valid configurations
    #[test]
    fn contract_macro_legacy_edge_cases() {
        // Case 1: Component with only private methods, no public methods
        let root_only_module: ItemMod = parse_quote! {
            pub mod root {
                use genie::{private, deploy, Result};

                pub struct RootCallbacksOnly;

                impl RootCallbacksOnly {
                    #[deploy]
                    pub async fn deploy() -> Result<Self> {
                        Ok(Self)
                    }

                    #[private]
                    pub fn callback_a() -> Result<bool> {
                        Ok(true)
                    }

                    #[private]
                    pub fn callback_b(value: u32) -> Result<()> {
                        Ok(())
                    }
                }
            }
        };

        let info = extract_component_info(&root_only_module)
            .expect("Failed to extract callbacks-only component");
        assert_eq!(info.private_functions.len(), 2);
        assert_eq!(info.entry_functions.len(), 0);

        // Case 2: Component with only view methods (no state modification)
        let view_only_module: ItemMod = parse_quote! {
            pub mod reader {
                use genie::{view, install, Result};

                pub struct Reader;

                impl Reader {
                    #[install]
                    pub async fn install(
                        _installation_return_value: super::root::InstallConfig,
                    ) -> Result<Self> {
                        Ok(Self)
                    }

                    #[view]
                    pub fn read_a() -> Result<String> {
                        Ok("a".to_string())
                    }

                    #[view]
                    pub fn read_b() -> Result<u64> {
                        Ok(0)
                    }
                }
            }
        };

        let view_info = extract_component_info(&view_only_module)
            .expect("Failed to extract view-only component");
        assert_eq!(view_info.entry_functions.len(), 2);
        assert_eq!(view_info.install_functions.len(), 1);

        // Case 3: Component with mix of async and sync methods
        let mixed_async_module: ItemMod = parse_quote! {
            pub mod worker {
                use genie::{install, view, public, Result};

                pub struct Worker;

                impl Worker {
                    #[install]
                    pub async fn install(
                        _installation_return_value: super::root::InstallConfig,
                    ) -> Result<Self> {
                        Ok(Self)
                    }

                    #[view]
                    pub fn sync_query() -> Result<String> {
                        Ok("sync".to_string())
                    }

                    #[view]
                    pub async fn async_query() -> Result<u32> {
                        Ok(42)
                    }

                    #[public]
                    pub fn sync_action(data: Vec<u8>) -> Result<bool> {
                        Ok(true)
                    }

                    #[public]
                    pub async fn async_action(value: u64) -> Result<()> {
                        Ok(())
                    }
                }
            }
        };

        let mixed_info = extract_component_info(&mixed_async_module)
            .expect("Failed to extract mixed async component");
        assert_eq!(mixed_info.entry_functions.len(), 4);
        assert_eq!(mixed_info.install_functions.len(), 1);

        // Verify async flags
        let async_query = mixed_info
            .entry_functions
            .iter()
            .find(|f| f.name == "async_query")
            .expect("async_query not found");
        assert!(async_query.is_async);

        let sync_query = mixed_info
            .entry_functions
            .iter()
            .find(|f| f.name == "sync_query")
            .expect("sync_query not found");
        assert!(!sync_query.is_async);
    }

    #[test]
    fn reserved_router_builder_method_name_error() {
        let protocol_module: ItemMod = parse_quote! {
            pub mod error_test {
                pub mod root {
                    use genie::{deploy, Result, view};

                    pub struct Root;

                    impl Root {
                        #[deploy]
                        pub async fn deploy() -> Result<Self> {
                            Ok(Self)
                        }

                        #[view]
                        pub fn with_options() -> Result<()> {
                            Ok(())
                        }
                    }
                }
            }
        };

        let result = contract_macro_impl(TokenStream2::new(), quote! { #protocol_module });
        let result_str = result.to_string();

        assert!(
            result_str.contains("Function name `with_options`")
                && result_str.contains("reserved by generated router builders"),
            "Expected reserved router builder method name error, got: {result_str}"
        );
    }

    #[test]
    fn public_method_without_entrypoint_attr_errors() {
        let protocol_module: ItemMod = parse_quote! {
            pub mod missing_attr_test {
                pub mod root {
                    use genie::{deploy, Result};

                    pub struct Root;

                    impl Root {
                        #[deploy]
                        pub async fn deploy() -> Result<Self> {
                            Ok(Self)
                        }

                        pub async fn transfer() -> Result<()> {
                            Ok(())
                        }
                    }
                }
            }
        };

        let result = contract_macro_impl(TokenStream2::new(), quote! { #protocol_module });
        let result_str = result.to_string();

        assert!(
            result_str.contains(
                "Public method `transfer` inside a #[contract] component impl must declare one of"
            ) && result_str.contains("#[genie::allow_pub_on_non_entrypoint]"),
            "Expected missing entrypoint error, got: {result_str}"
        );
    }

    #[test]
    fn allowed_public_non_entrypoint_method_passes() {
        let protocol_module: ItemMod = parse_quote! {
            pub mod allowed_pub_helper_test {
                pub mod root {
                    use genie::{allow_pub_on_non_entrypoint, deploy, Result};

                    pub struct Root;

                    impl Root {
                        #[deploy]
                        pub async fn deploy() -> Result<Self> {
                            Ok(Self)
                        }

                        #[allow_pub_on_non_entrypoint]
                        pub async fn transfer() -> Result<()> {
                            Ok(())
                        }
                    }
                }
            }
        };

        let result = contract_macro_impl(TokenStream2::new(), quote! { #protocol_module });
        let result_str = result.to_string();

        assert!(
            !result_str.contains("compile_error"),
            "Expected allowed helper method to pass, got: {result_str}"
        );
    }

    #[test]
    fn entrypoint_method_without_pub_errors() {
        let protocol_module: ItemMod = parse_quote! {
            pub mod private_entrypoint_test {
                pub mod root {
                    use genie::{deploy, Result};

                    pub struct Root;

                    impl Root {
                        #[deploy]
                        async fn deploy() -> Result<Self> {
                            Ok(Self)
                        }
                    }
                }
            }
        };

        let result = contract_macro_impl(TokenStream2::new(), quote! { #protocol_module });
        let result_str = result.to_string();

        assert!(
            result_str.contains("Entrypoint method `deploy` inside a #[contract] component impl must be declared `pub`"),
            "Expected private entrypoint error, got: {result_str}"
        );
    }

    #[test]
    fn private_non_entrypoint_helper_passes() {
        let protocol_module: ItemMod = parse_quote! {
            pub mod private_helper_test {
                pub mod root {
                    use genie::{deploy, Result};

                    pub struct Root;

                    impl Root {
                        #[deploy]
                        pub async fn deploy() -> Result<Self> {
                            Ok(Self)
                        }

                        fn helper() -> u64 {
                            0
                        }
                    }
                }
            }
        };

        let result = contract_macro_impl(TokenStream2::new(), quote! { #protocol_module });
        let result_str = result.to_string();

        assert!(
            !result_str.contains("compile_error"),
            "Expected private helper method to pass, got: {result_str}"
        );
    }

    #[test]
    fn pub_crate_non_entrypoint_helper_passes() {
        let protocol_module: ItemMod = parse_quote! {
            pub mod pub_crate_helper_test {
                pub mod root {
                    use genie::{deploy, Result};

                    pub struct Root;

                    impl Root {
                        #[deploy]
                        pub async fn deploy() -> Result<Self> {
                            Ok(Self)
                        }

                        pub(crate) fn helper() -> u64 {
                            0
                        }
                    }
                }
            }
        };

        let result = contract_macro_impl(TokenStream2::new(), quote! { #protocol_module });
        let result_str = result.to_string();

        assert!(
            !result_str.contains("compile_error"),
            "Expected pub(crate) helper method to pass, got: {result_str}"
        );
    }

    #[test]
    fn pub_super_non_entrypoint_helper_passes() {
        let protocol_module: ItemMod = parse_quote! {
            pub mod pub_super_helper_test {
                pub mod root {
                    use genie::{deploy, Result};

                    pub struct Root;

                    impl Root {
                        #[deploy]
                        pub async fn deploy() -> Result<Self> {
                            Ok(Self)
                        }

                        pub(super) fn helper() -> u64 {
                            0
                        }
                    }
                }
            }
        };

        let result = contract_macro_impl(TokenStream2::new(), quote! { #protocol_module });
        let result_str = result.to_string();

        assert!(
            !result_str.contains("compile_error"),
            "Expected pub(super) helper method to pass, got: {result_str}"
        );
    }

    #[test]
    fn pub_crate_entrypoint_method_errors() {
        let protocol_module: ItemMod = parse_quote! {
            pub mod pub_crate_entrypoint_test {
                pub mod root {
                    use genie::{deploy, Result};

                    pub struct Root;

                    impl Root {
                        #[deploy]
                        pub(crate) async fn deploy() -> Result<Self> {
                            Ok(Self)
                        }
                    }
                }
            }
        };

        let result = contract_macro_impl(TokenStream2::new(), quote! { #protocol_module });
        let result_str = result.to_string();

        assert!(
            result_str.contains(
                "Entrypoint method `deploy` inside a #[contract] component impl must be declared `pub`"
            ),
            "Expected pub(crate) entrypoint error, got: {result_str}"
        );
    }

    #[test]
    fn pub_super_entrypoint_method_errors() {
        let protocol_module: ItemMod = parse_quote! {
            pub mod pub_super_entrypoint_test {
                pub mod root {
                    use genie::{deploy, Result};

                    pub struct Root;

                    impl Root {
                        #[deploy]
                        pub(super) async fn deploy() -> Result<Self> {
                            Ok(Self)
                        }
                    }
                }
            }
        };

        let result = contract_macro_impl(TokenStream2::new(), quote! { #protocol_module });
        let result_str = result.to_string();

        assert!(
            result_str.contains(
                "Entrypoint method `deploy` inside a #[contract] component impl must be declared `pub`"
            ),
            "Expected pub(super) entrypoint error, got: {result_str}"
        );
    }

    #[test]
    fn multiple_method_validation_errors_are_combined() {
        let protocol_module: ItemMod = parse_quote! {
            pub mod multiple_validation_errors_test {
                pub mod root {
                    use genie::{deploy, Result};

                    pub struct Root;

                    impl Root {
                        #[deploy]
                        async fn deploy() -> Result<Self> {
                            Ok(Self)
                        }

                        pub fn helper_without_entrypoint() -> Result<()> {
                            Ok(())
                        }
                    }
                }
            }
        };

        let result = contract_macro_impl(TokenStream2::new(), quote! { #protocol_module });
        let result_str = result.to_string();

        assert!(
            result_str.contains("Entrypoint method `deploy` inside a #[contract] component impl must be declared `pub`"),
            "Expected private entrypoint error, got: {result_str}"
        );
        assert!(
            result_str.contains(
                "Public method `helper_without_entrypoint` inside a #[contract] component impl must declare one of"
            ),
            "Expected public helper classification error, got: {result_str}"
        );
    }

    // =========================================================================
    // Tests for validate_install_first_param error cases
    // These test the validation of install function first parameter signatures
    // =========================================================================

    /// Test error when install function has no parameters
    #[test]
    fn install_no_params_error() {
        let func: ItemFn = parse_quote! {
            pub async fn install() -> Result<Self> {
                Ok(Self)
            }
        };
        let inputs: Vec<_> = func.sig.inputs.iter().cloned().collect();
        let error_msg =
            validate_install_first_param_return_value(&func.sig.ident, &inputs, "MyReturnType")
                .expect_err("Expected error but got Ok")
                .to_string();
        assert!(
            error_msg.contains("must have at least one parameter"),
            "Error should mention missing install parameters: {error_msg}"
        );
    }

    /// Test error when install function has self as first parameter
    #[test]
    fn install_self_first_param_error() {
        let func: ItemFn = parse_quote! {
            pub async fn install(&self) -> Result<Self> {
                Ok(Self)
            }
        };
        let inputs: Vec<_> = func.sig.inputs.iter().cloned().collect();
        let error_msg =
            validate_install_first_param_return_value(&func.sig.ident, &inputs, "MyReturnType")
                .expect_err("Expected error but got Ok")
                .to_string();
        assert!(
            error_msg.contains("cannot have `self` as the first parameter"),
            "Error should mention self as first parameter: {error_msg}"
        );
    }

    /// Test error when install function first param is not a qualified type
    #[test]
    fn install_non_qualified_type_error() {
        let func: ItemFn = parse_quote! {
            pub async fn install(config: &String) -> Result<Self> {
                Ok(Self)
            }
        };
        let inputs: Vec<_> = func.sig.inputs.iter().cloned().collect();
        let error_msg =
            validate_install_first_param_return_value(&func.sig.ident, &inputs, "MyReturnType")
                .expect_err("Expected error but got Ok")
                .to_string();
        assert!(
            error_msg.contains("Found a non-path type instead."),
            "Error should mention non-path type: {error_msg}"
        );
    }

    /// Test error when install function first param uses wrong associated type
    #[test]
    fn install_wrong_associated_type_error() {
        let func: ItemFn = parse_quote! {
            pub async fn install(
                _value: super::root::WrongType,
            ) -> Result<Self> {
                Ok(Self)
            }
        };
        let inputs: Vec<_> = func.sig.inputs.iter().cloned().collect();
        let error_msg =
            validate_install_first_param_return_value(&func.sig.ident, &inputs, "MyReturnType")
                .expect_err("Expected error but got Ok")
                .to_string();
        assert!(
            error_msg.contains("first parameter must be `super::root::"),
            "Error should mention the required first parameter type: {error_msg}"
        );
    }

    /// Test error when install function first param uses wrong trait
    #[test]
    fn install_wrong_trait_error() {
        let func: ItemFn = parse_quote! {
            pub async fn install(
                _value: super::root::OtherReturnType,
            ) -> Result<Self> {
                Ok(Self)
            }
        };
        let inputs: Vec<_> = func.sig.inputs.iter().cloned().collect();
        let error_msg =
            validate_install_first_param_return_value(&func.sig.ident, &inputs, "MyReturnType")
                .expect_err("Expected error but got Ok")
                .to_string();
        assert!(
            error_msg.contains("first parameter must be `super::root::"),
            "Error should mention the required first parameter type: {error_msg}"
        );
    }

    /// Test error when install function references a different root (not super::root::*)
    #[test]
    fn install_wrong_root_path_error() {
        let func: ItemFn = parse_quote! {
            pub async fn install(
                _value: other_contract::OtherReturnType,
            ) -> Result<Self> {
                Ok(Self)
            }
        };
        let inputs: Vec<_> = func.sig.inputs.iter().cloned().collect();
        let error_msg =
            validate_install_first_param_return_value(&func.sig.ident, &inputs, "MyReturnType")
                .expect_err("Expected error but got Ok")
                .to_string();
        assert!(
            error_msg.contains("first parameter must be `super::root::"),
            "Error should mention the required first parameter type: {error_msg}"
        );
    }

    /// Test that a valid install signature passes validation
    #[test]
    fn install_valid_signature_passes() {
        let module: ItemMod = parse_quote! {
            pub mod worker {
                use genie::{install, Result};

                pub struct Worker;

                impl Worker {
                    #[install]
                    pub async fn install(
                        _installation_return_value: super::root::MyReturnType,
                    ) -> Result<Self> {
                        Ok(Self)
                    }
                }
            }
        };

        let result = extract_component_info(&module);
        assert!(result.is_ok(), "Valid install signature should pass");

        let info = result.expect("Expected Ok");
        assert_eq!(info.install_functions.len(), 1);
    }

    /// Test that a valid install signature with additional params passes validation
    #[test]
    fn install_valid_signature_with_extra_params_passes() {
        let module: ItemMod = parse_quote! {
            pub mod worker {
                use genie::{install, Result};

                pub struct Worker;

                impl Worker {
                    #[install]
                    pub async fn install(
                        _installation_return_value: super::root::MyReturnType,
                        config_value: u32,
                        config_name: String,
                    ) -> Result<Self> {
                        Ok(Self)
                    }
                }
            }
        };

        let result = extract_component_info(&module);
        assert!(
            result.is_ok(),
            "Valid install signature with extra params should pass"
        );

        let info = result.expect("Expected Ok");
        assert_eq!(info.install_functions.len(), 1);
        // First param is the installation_request return value, plus 2 extra params
        assert_eq!(info.install_functions[0].inputs.len(), 3);
    }

    /// Test that a valid install signature with fully qualified return type passes validation
    #[test]
    fn install_valid_signature_with_namespaced_trait_passes() {
        let module: ItemMod = parse_quote! {
            pub mod worker {
                use genie::{install, Result};

                pub struct Worker;

                impl Worker {
                    #[install]
                    pub async fn install(
                        _installation_return_value: super::root::InstallConfig,
                    ) -> Result<Self> {
                        Ok(Self)
                    }
                }
            }
        };

        let result = extract_component_info(&module);
        assert!(
            result.is_ok(),
            "Valid install signature with namespaced trait should pass"
        );

        let info = result.expect("Expected Ok");
        assert_eq!(info.install_functions.len(), 1);
    }

    /// Test error when non-root component defines #[installation_request]
    #[test]
    fn non_root_installation_request_error() {
        let contract_module: ItemMod = parse_quote! {
            pub mod error_test {
                pub mod root {
                    use genie::{deploy, installation_request, Result};

                    pub struct RootComponent;

                    pub struct InstallConfig;

                    impl RootComponent {
                        #[deploy]
                        pub async fn deploy() -> Result<Self> {
                            Ok(Self)
                        }

                        #[installation_request]
                        pub async fn installation_request(
                            &mut self,
                            _component_type: super::ErrorTestComponents,
                        ) -> Result<InstallConfig> {
                            Ok(InstallConfig)
                        }
                    }
                }

                pub mod user {
                    use super::root::InstallConfig;
                    use genie::{install, installation_request, Result};

                    pub struct User;

                    impl User {
                        #[install]
                        pub async fn install(
                            _installation_return_value: InstallConfig,
                        ) -> Result<Self> {
                            Ok(Self)
                        }

                        #[installation_request]
                        pub async fn installation_request(
                            &mut self,
                            _component_type: super::ErrorTestComponents,
                        ) -> Result<super::root::InstallConfig> {
                            Ok(super::root::InstallConfig)
                        }
                    }
                }
            }
        };

        let result = contract_macro_impl(TokenStream2::new(), quote! { #contract_module });
        let result_str = result.to_string();
        assert!(
            result_str.contains(
                "Non-root component 'user' cannot define #[installation_request] functions. Only root components can handle installation requests."
            ),
            "Expected non-root installation_request error, got: {result_str}"
        );
    }

    /// Test error when installation_request component_type is incorrect
    #[test]
    fn installation_request_component_type_mismatch_error() {
        let contract_module: ItemMod = parse_quote! {
            pub mod error_test {
                pub mod root {
                    use genie::{deploy, installation_request, Result};

                    pub struct RootComponent;

                    pub struct InstallConfig;

                    impl RootComponent {
                        #[deploy]
                        pub async fn deploy() -> Result<Self> {
                            Ok(Self)
                        }

                        #[installation_request]
                        pub async fn installation_request(
                            &mut self,
                            _component_type: u32,
                        ) -> Result<InstallConfig> {
                            Ok(InstallConfig)
                        }
                    }
                }

                pub mod user {
                    use genie::{install, Result};

                    pub struct User;

                    impl User {
                        #[install]
                        pub async fn install(
                            _installation_return_value: super::root::InstallConfig,
                        ) -> Result<Self> {
                            Ok(Self)
                        }
                    }
                }
            }
        };

        let result = contract_macro_impl(TokenStream2::new(), quote! { #contract_module });
        let result_str = result.to_string();
        assert!(
            result_str.contains(
                "installation_request component_type parameter must be `ErrorTestComponents`, found `u32`"
            ),
            "installation_request component_type mismatch should report expected enum, got: {result_str}"
        );
    }

    /// Test error when installation_request is missing component_type parameter
    #[test]
    fn installation_request_missing_component_type_error() {
        let contract_module: ItemMod = parse_quote! {
            pub mod error_test {
                pub mod root {
                    use genie::{deploy, installation_request, Result};

                    pub struct RootComponent;

                    pub struct InstallConfig;

                    impl RootComponent {
                        #[deploy]
                        pub async fn deploy() -> Result<Self> {
                            Ok(Self)
                        }

                        #[installation_request]
                        pub async fn installation_request(
                            &mut self,
                        ) -> Result<InstallConfig> {
                            Ok(InstallConfig)
                        }
                    }
                }

                pub mod user {
                    use genie::{install, Result};

                    pub struct User;

                    impl User {
                        #[install]
                        pub async fn install(
                            _installation_return_value: super::root::InstallConfig,
                        ) -> Result<Self> {
                            Ok(Self)
                        }
                    }
                }
            }
        };

        let result = contract_macro_impl(TokenStream2::new(), quote! { #contract_module });
        let result_str = result.to_string();
        assert!(
            result_str.contains(
                "installation_request must have exactly two parameters: &mut self and component_type"
            ),
            "Expected missing component_type error, got: {result_str}"
        );
    }
}
