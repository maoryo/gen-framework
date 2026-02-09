//! Tests for callback CallbackResult<T> deserialization (GVM-389)
//!
//! Verifies that callbacks with CallbackResult<T> parameters deserialize the declared
//! type directly without relying on temporary Vec<u8> conversions.

#[cfg(test)]
mod tests {
    use crate::contract_macro::contract_macro_impl;
    use crate::tests::custom_matchers::{compiles, contains_patterns};
    use googletest::prelude::*;
    use proc_macro2::TokenStream as TokenStream2;
    use quote::quote;
    use syn::{ItemMod, parse_quote};

    /// Test callback CallbackResult<T> type conversion with various types
    #[test]
    fn test_callback_result_type_conversion() {
        let protocol_module: ItemMod = parse_quote! {
            pub mod callback_test {
                pub mod root {
                    use genie::{deploy, owner, private, CallbackResult, Result};
                    use alloc::string::String;
                    use alloc::vec::Vec;

                    pub struct CallbackTest;

                    #[derive(borsh::BorshSerialize, borsh::BorshDeserialize)]
                    pub struct CustomData {
                        pub value: u64,
                        pub name: String,
                    }

                    impl CallbackTest {
                        #[deploy]
                        pub async fn deploy() -> Result<Self> {
                            Ok(Self { value: 0, name: String::new() })
                        }

                        #[owner]
                        pub fn returns_bool() -> Result<bool> {
                            Ok(true)
                        }

                        #[owner]
                        pub fn returns_u64() -> Result<u64> {
                            Ok(42)
                        }

                        #[owner]
                        pub fn returns_string() -> Result<String> {
                            Ok("test".into())
                        }

                        #[owner]
                        pub fn returns_vec_u8() -> Result<Vec<u8>> {
                            Ok(vec![1, 2, 3])
                        }

                        #[owner]
                        pub fn returns_custom() -> Result<CustomData> {
                            Ok(CustomData {
                                value: 100,
                                name: "custom".into(),
                            })
                        }

                        #[owner]
                        pub fn returns_option() -> Result<Option<String>> {
                            Ok(Some("optional".into()))
                        }

                        // Callback with CallbackResult<bool> - should get conversion
                        #[private]
                        pub fn on_bool_result(result: CallbackResult<bool>, extra_arg: u32) -> Result<()> {
                            Ok(())
                        }

                        // Callback with CallbackResult<u64> - should get conversion
                        #[private]
                        pub fn on_u64_result(result: CallbackResult<u64>) -> Result<()> {
                            Ok(())
                        }

                        // Callback with CallbackResult<String> - should get conversion
                        #[private]
                        pub fn on_string_result(result: CallbackResult<String>, flag: bool) -> Result<()> {
                            Ok(())
                        }

                        // Callback with CallbackResult<Vec<u8>> - should NOT get conversion (stays as-is)
                        #[private]
                        pub fn on_vec_u8_result(result: CallbackResult<Vec<u8>>) -> Result<()> {
                            Ok(())
                        }

                        // Callback with CallbackResult<CustomData> - should get conversion
                        #[private]
                        pub fn on_custom_result(result: CallbackResult<CustomData>) -> Result<()> {
                            Ok(())
                        }

                        // Callback with CallbackResult<Option<String>> - should get conversion
                        #[private]
                        pub fn on_option_result(result: CallbackResult<Option<String>>) -> Result<()> {
                            Ok(())
                        }
                    }
                }
            }
        };

        let result: TokenStream2 =
            contract_macro_impl(TokenStream2::new(), quote! { #protocol_module });
        let output_str = result.to_string();

        // Test that code compiles
        assert_that!(&result, compiles());

        // Ensure no conversion helper code is generated
        assert_that!(
            output_str.as_str(),
            not(contains_substring(
                "Failed to deserialize CallbackResult inner value"
            ))
        );
        assert_eq!(output_str.matches("and_then").count(), 0);

        // Verify all callback entry points are generated
        assert_that!(
            output_str.as_str(),
            contains_patterns(&[
                "on_bool_result",
                "on_u64_result",
                "on_string_result",
                "on_vec_u8_result",
                "on_custom_result",
                "on_option_result",
            ])
        );

        // Verify callbacks router has the entry point names
        assert_that!(
            output_str.as_str(),
            contains_patterns(&[
                "RootEntryCallbacksRouter",
                "on_bool_result",
                "on_u64_result",
                "on_string_result",
                "on_vec_u8_result",
                "on_custom_result",
                "on_option_result",
            ])
        );

        // Verify that tuple deserialization includes the extra args
        assert_that!(
            output_str.as_str(),
            contains_patterns(&["extra_arg : u32", "flag : bool",])
        );
    }

    /// Test that no conversion helpers are emitted when multiple CallbackResult params exist.
    #[test]
    fn test_result_conversion_only_first_param() {
        let protocol_module: ItemMod = parse_quote! {
            pub mod first_param_test {
                pub mod root {
                    use genie::{deploy, private, CallbackResult, Result};
                    use alloc::string::String;

                    pub struct FirstParamTest;

                    impl FirstParamTest {
                        #[deploy]
                        pub async fn deploy() -> Result<Self> {
                            Ok(Self)
                        }

                        // First param is CallbackResult<bool> - should get conversion
                        // Second param is also CallbackResult<u64> but should NOT get conversion
                        #[private]
                        pub fn callback_with_multiple_results(
                            first: CallbackResult<bool>,
                            second: CallbackResult<u64>
                        ) -> Result<()> {
                            Ok(())
                        }
                    }
                }
            }
        };

        let result = contract_macro_impl(TokenStream2::new(), quote! { #protocol_module });
        let output_str = result.to_string();

        assert_that!(&result, compiles());

        // Ensure no conversion helpers are emitted
        assert_that!(
            output_str.as_str(),
            not(contains_substring(
                "Failed to deserialize CallbackResult inner value"
            ))
        );
        assert_eq!(output_str.matches("and_then").count(), 0);
    }

    /// Test edge case: callback with only CallbackResult parameter (no additional args) also
    /// avoid emitting conversion helpers.
    #[test]
    fn test_result_conversion_single_param() {
        let protocol_module: ItemMod = parse_quote! {
            pub mod single_param_test {
                pub mod root {
                    use genie::{deploy, private, CallbackResult, Result};

                    pub struct SingleParamTest;

                    impl SingleParamTest {
                        #[deploy]
                        pub async fn deploy() -> Result<Self> {
                            Ok(Self)
                        }

                        #[private]
                        pub fn callback_single_bool(result: CallbackResult<bool>) -> Result<()> {
                            Ok(())
                        }

                        #[private]
                        pub fn callback_single_string(result: CallbackResult<alloc::string::String>) -> Result<()> {
                            Ok(())
                        }
                    }
                }
            }
        };

        let result = contract_macro_impl(TokenStream2::new(), quote! { #protocol_module });
        let output_str = result.to_string();

        assert_that!(&result, compiles());

        // No conversion helpers should be present
        assert_that!(
            output_str.as_str(),
            not(contains_substring(
                "Failed to deserialize CallbackResult inner value"
            ))
        );
        assert_eq!(output_str.matches("and_then").count(), 0);
    }

    /// Test that qualified Vec paths (alloc::vec::Vec<u8>) do not trigger conversion
    /// helpers either.
    #[test]
    fn test_qualified_vec_u8_detection() {
        let protocol_module: ItemMod = parse_quote! {
            pub mod qualified_vec_test {
                pub mod root {
                    use genie::{deploy, private, CallbackResult, Result};

                    pub struct QualifiedVecTest;

                    impl QualifiedVecTest {
                        #[deploy]
                        pub async fn deploy() -> Result<Self> {
                            Ok(Self)
                        }

                        // CallbackResult<Vec<u8>> with unqualified Vec - should NOT get conversion
                        #[private]
                        pub fn callback_unqualified(result: CallbackResult<Vec<u8>>) -> Result<()> {
                            Ok(())
                        }

                        // CallbackResult<alloc::vec::Vec<u8>> with qualified Vec - should NOT get conversion
                        #[private]
                        pub fn callback_qualified(result: CallbackResult<alloc::vec::Vec<u8>>) -> Result<()> {
                            Ok(())
                        }

                        // CallbackResult<alloc::vec::Vec<alloc::string::String>> - should GET conversion
                        #[private]
                        pub fn callback_vec_string(result: CallbackResult<alloc::vec::Vec<alloc::string::String>>) -> Result<()> {
                            Ok(())
                        }
                    }
                }
            }
        };

        let result = contract_macro_impl(TokenStream2::new(), quote! { #protocol_module });
        let output_str = result.to_string();

        assert_that!(&result, compiles());

        // Both unqualified and qualified Vec<u8> should be treated the same:
        // deserialize directly as Result<Vec<u8>> without conversion
        // They should NOT have the conversion code

        // Check that the callbacks are generated
        let unqualified_count = output_str.matches("callback_unqualified").count();
        let qualified_count = output_str.matches("callback_qualified").count();
        assert!(
            unqualified_count > 0,
            "callback_unqualified should be generated"
        );
        assert!(
            qualified_count > 0,
            "callback_qualified should be generated"
        );

        // No conversion helpers should be emitted for any Result<T>
        assert_that!(
            output_str.as_str(),
            not(contains_substring(
                "Failed to deserialize CallbackResult inner value"
            ))
        );
        assert_eq!(output_str.matches("and_then").count(), 0);
    }
}
