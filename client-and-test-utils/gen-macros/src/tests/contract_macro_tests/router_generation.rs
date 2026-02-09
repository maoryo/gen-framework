//! Tests for router generation (local, remote, callbacks)

#[cfg(test)]
mod tests {
    use crate::contract_macro::contract_macro_impl;
    use crate::tests::custom_matchers::{compiles, contains_patterns};
    use googletest::prelude::*;
    use proc_macro2::TokenStream as TokenStream2;
    use quote::quote;
    use syn::{ItemMod, parse_quote};

    /// Test router method generation for async/sync separation
    #[test]
    fn test_router_async_sync_method_separation() {
        let protocol_module: ItemMod = parse_quote! {
            pub mod router_test {
                pub mod root {
                    use genie::{private, view, deploy, Result};

                    pub struct RouterTest;

                    impl RouterTest {
                        #[deploy]
                        pub async fn deploy() -> Result<Self> {
                            Ok(Self)
                        }

                        #[view]
                        pub fn sync_method(param: u64) -> Result<String> {
                            Ok(format!("sync_{}", param))
                        }

                        #[view]
                        pub async fn async_method(param: String) -> Result<bool> {
                            Ok(!param.is_empty())
                        }

                        #[private]
                        pub fn sync_system_method() -> Result<u32> {
                            Ok(42)
                        }

                        #[private]
                        pub async fn async_system_method() -> Result<bool> {
                            Ok(true)
                        }
                    }
                }
            }
        };

        let result = contract_macro_impl(TokenStream2::new(), quote! { #protocol_module });
        let output_str = result.to_string();

        assert_that!(&result, compiles());

        // Local routers should have sync methods (public entry methods + pub(crate) private methods)
        assert_that!(
            output_str.as_str(),
            contains_patterns(&[
                "RootEntryLocalRouter",
                "pub fn sync_method",
                "pub (crate) fn sync_system_method",
            ])
        );

        // Remote routers should have methods returning ComponentCallFuture
        assert_that!(
            output_str.as_str(),
            contains_patterns(&[
                "RootEntryRemoteRouter",
                "pub fn sync_method",
                "pub fn async_method",
                "ComponentCallFuture",
                "pub (crate) fn sync_system_method",
                "pub (crate) fn async_system_method",
            ])
        );
    }

    /// Test that all necessary derives are present
    #[test]
    fn test_router_derives() {
        let protocol_module: ItemMod = parse_quote! {
            pub mod derive_test {
                pub mod root {
                    use genie::{view, deploy};

                    pub struct DeriveTest;

                    impl DeriveTest {
                        #[deploy]
                        pub async fn deploy() -> Result<Self> {
                            Ok(Self)
                        }

                        #[view]
                        pub fn test_method() -> genie::Result<String> {
                            Ok("test".to_string())
                        }
                    }
                }
            }
        };

        let result = contract_macro_impl(TokenStream2::new(), quote! { #protocol_module });
        let output_str = result.to_string();

        assert_that!(&result, compiles());

        // Check that all routers have required derives - looking for derive without spacing
        assert_that!(
            output_str.as_str(),
            contains_patterns(&[
                "derive (Clone , Debug , borsh :: BorshSerialize , borsh :: BorshDeserialize)",
                "pub struct RootEntryLocalRouter",
                "pub struct RootEntryRemoteRouter",
                "pub struct RootEntryRouter",
            ])
        );
    }

    /// Test parameter handling in generated router methods
    #[test]
    fn test_parameter_prefixing() {
        let protocol_module: ItemMod = parse_quote! {
            pub mod param_test {
                pub mod root {
                    use genie::{view, deploy};

                    pub struct ParamTest;

                    impl ParamTest {
                        #[deploy]
                        pub async fn deploy() -> genie::Result<Self> {
                            Ok(Self)
                        }

                        #[view]
                        pub fn method_with_params(param1: u64, param2: String, param3: bool) -> genie::Result<String> {
                            Ok(format!("{}_{}", param1, param2))
                        }
                    }
                }
            }
        };

        let result = contract_macro_impl(TokenStream2::new(), quote! { #protocol_module });
        let output_str = result.to_string();

        assert_that!(&result, compiles());

        // Check that parameters are used without underscore prefix in generated methods
        assert_that!(
            output_str.as_str(),
            contains_patterns(&["param1 : u64", "param2 : String", "param3 : bool",])
        );
    }
}
