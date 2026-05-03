//! Comprehensive integration tests for the protocol macro

#[cfg(test)]
mod tests {
    use crate::contract_macro::contract_macro_impl;
    use crate::tests::custom_matchers::{compiles, contains_patterns};
    use googletest::prelude::*;
    use proc_macro2::TokenStream as TokenStream2;
    use quote::quote;
    use syn::{ItemMod, parse_quote};

    /// Comprehensive test with multiple components and various features
    #[test]
    fn test_protocol_macro_comprehensive_two_components() {
        let protocol_module: ItemMod = parse_quote! {
            pub mod comprehensive_test {
                pub mod root {
                    use genie::{deploy, installation_request, private, view};
                    use genie::Result;

                    pub struct RootStruct;

                    pub struct InstallationData;

                    impl RootStruct {
                        #[installation_request]
                        pub async fn installation_request(
                            &mut self,
                            _component_type: ComprehensiveTestComponents,
                        ) -> Result<InstallationData> {
                            Ok(InstallationData)
                        }

                        #[deploy]
                        pub async fn deploy(name: String, initial_supply: u64) -> Result<Self> {
                            Ok(Self)
                        }

                        #[view]
                        pub fn get_balance() -> Result<u64> {
                            Ok(0)
                        }

                        #[private]
                        pub async fn internal_call(value: u32) -> Result<bool> {
                            Ok(true)
                        }
                    }
                }

                pub mod worker {
                    use genie::{install, view, owner, public};
                    use genie::Result;

                    pub struct Worker;

                    impl Worker {
                        #[view]
                        pub fn get_status() -> Result<String> {
                            Ok("working".to_string())
                        }

                        #[public]
                        pub async fn perform_work(data: Vec<u8>) -> Result<bool> {
                            Ok(!data.is_empty())
                        }

                        #[owner]
                        pub async fn admin_action(action: String) -> Result<()> {
                            Ok(())
                        }

                        #[install]
                        pub async fn install(
                            _installation_return_value: super::root::InstallationData,
                            config: String,
                        ) -> Result<Self> {
                            Ok(Self)
                        }
                    }
                }

                pub mod manager {
                    use genie::{install, view, public};
                    use genie::Result;

                    pub struct Manager;

                    impl Manager {
                        #[view]
                        pub fn get_manager_info() -> Result<u64> {
                            Ok(123)
                        }

                        #[public]
                        pub fn assign_task(worker_id: u64, task: String) -> Result<()> {
                            Ok(())
                        }

                        #[install]
                        pub async fn install(
                            _installation_return_value: super::root::InstallationData,
                        ) -> Result<Self> {
                            Ok(Self)
                        }
                    }
                }
            }
        };

        let result = contract_macro_impl(TokenStream2::new(), quote! { #protocol_module });
        let output_str = result.to_string();

        // Test that code compiles
        assert_that!(&result, compiles());

        // Test client generation
        assert_that!(
            output_str.as_str(),
            contains_patterns(&["pub struct ComprehensiveTestClient",])
        );

        // Test entry router generation (now includes root methods)
        assert_that!(
            output_str.as_str(),
            contains_patterns(&[
                "pub struct RootEntryLocalRouter",
                "pub struct RootEntryLocalRouterConfigured",
                "pub struct RootEntryRemoteRouter",
                "pub struct RootEntryRemoteRouterConfigured",
            ])
        );

        // Test entry router generation
        assert_that!(
            output_str.as_str(),
            contains_patterns(&[
                "pub struct RootEntryRouter",
                "pub struct WorkerEntryRouter",
                "pub struct ManagerEntryRouter",
            ])
        );

        // Test installer generation
        assert_that!(
            output_str.as_str(),
            contains_patterns(&[
                "pub struct WorkerInstaller",
                "pub struct ManagerInstaller",
                "pub struct ComprehensiveTestInstaller",
            ])
        );

        // Test contract traits generation
        assert_that!(
            output_str.as_str(),
            contains_patterns(&[
                "pub enum ComprehensiveTestProtocol",
                "pub trait RootComponentProtocol",
                "pub trait WorkerComponentProtocol",
                "pub trait ManagerComponentProtocol",
            ])
        );

        // Test component struct generation
        assert_that!(
            output_str.as_str(),
            contains_patterns(&[
                "pub struct ComprehensiveTestRootComponent",
                "pub struct ComprehensiveTestWorkerComponent",
                "pub struct ComprehensiveTestManagerComponent",
            ])
        );

        // Test roles enum generation
        assert_that!(
            output_str.as_str(),
            contains_patterns(&["pub enum ComprehensiveTestComponents", "Worker", "Manager",])
        );

        // Test component client methods generation
        // Each component should have both client() and contract_client() methods
        assert_that!(
            output_str.as_str(),
            contains_patterns(&[
                // Component-scoped client (returns the component's own router)
                "pub fn client (dest : :: genie :: GvmComponentId) -> super :: root :: RootEntryRouter",
                "pub fn client (dest : :: genie :: GvmComponentId) -> super :: worker :: WorkerEntryRouter",
                "pub fn client (dest : :: genie :: GvmComponentId) -> super :: manager :: ManagerEntryRouter",
                // Contract client (returns full contract client)
                "pub fn contract_client (dest : :: genie :: GvmComponentId) -> super :: ComprehensiveTestClient",
            ])
        );

        assert_that!(
            output_str.as_str(),
            contains_patterns(&[
                "pub async fn set_default_route (route_to : :: genie :: GvmComponentId) -> :: genie :: Result < () >",
                "pub async fn get_default_route (gvm_contract : :: genie :: GvmContract) -> :: genie :: Result < Option < :: genie :: GvmComponentIndex",
                "pub async fn remove_default_route (gvm_contract : :: genie :: GvmContract) -> :: genie :: Result < () >",
            ])
        );
        assert_that!(
            output_str.as_str(),
            not(contains_substring("with_default_route"))
        );

        // Test root_client method is generated (since root has entry points)
        assert_that!(
            output_str.as_str(),
            contains_patterns(&["pub fn root_client () -> super :: root :: RootEntryRouter",])
        );
    }

    /// Test protocol with minimal root-only configuration
    #[test]
    fn test_minimal_protocol() {
        let minimal_protocol: ItemMod = parse_quote! {
            pub mod minimal {
                pub mod root {
                    use genie::{allow_pub_on_non_entrypoint, deploy, view};
                    pub struct MinimalSystem;
                    impl MinimalSystem {
                        #[deploy]
                        pub async fn deploy() -> genie::Result<Self> {
                            Ok(Self)
                        }

                        #[view]
                        pub fn get_info() -> genie::Result<String> {
                            Ok("info".to_string())
                        }
                    }
                }
            }
        };

        let result = contract_macro_impl(TokenStream2::new(), quote! { #minimal_protocol });
        assert_that!(&result, compiles());

        let output_str = result.to_string();
        assert_that!(
            output_str.as_str(),
            contains_patterns(&[
                "pub struct MinimalClient",
                "pub enum MinimalProtocol",
                "pub trait RootComponentProtocol",
            ])
        );
    }

    /// Test that client() is not generated for components without entry/private functions
    #[test]
    fn test_client_not_generated_for_empty_component() {
        let protocol: ItemMod = parse_quote! {
            pub mod empty_component_test {
                pub mod root {
                    use genie::{deploy, installation_request, view};
                    pub struct Root;
                    impl Root {
                        #[deploy]
                        pub async fn deploy() -> genie::Result<Self> {
                            Ok(Self)
                        }

                        #[installation_request]
                        pub async fn installation_request(
                            &mut self,
                            _component_type: EmptyComponentTestComponents,
                        ) -> genie::Result<()> {
                            Ok(())
                        }

                        #[view]
                        pub fn get_value() -> genie::Result<u64> {
                            Ok(42)
                        }
                    }
                }

                // Component with only install function, no entry/private functions
                pub mod empty_worker {
                    use genie::install;
                    pub struct EmptyWorker;
                    impl EmptyWorker {
                        #[install]
                        pub async fn install(_installation_return_value: ()) -> genie::Result<Self> {
                            Ok(Self)
                        }
                    }
                }
            }
        };

        let result = contract_macro_impl(TokenStream2::new(), quote! { #protocol });
        assert_that!(&result, compiles());

        let output_str = result.to_string();

        // Root should have client() since it has entry points (view)
        assert_that!(
            output_str.as_str(),
            contains_patterns(&[
                "pub fn client (dest : :: genie :: GvmComponentId) -> super :: root :: RootEntryRouter",
            ])
        );

        // EmptyWorker should NOT have client() since it has no entry/private functions
        // (only #[install] which doesn't count)
        assert_that!(
            output_str.as_str(),
            not(contains_substring(
                "pub fn client (dest : genie :: GvmComponentId) -> super :: empty_worker :: EmptyWorkerEntryRouter"
            ))
        );

        // But contract_client should still be generated for all components
        assert_that!(
            output_str.as_str(),
            contains_patterns(&[
                "pub fn contract_client (dest : :: genie :: GvmComponentId) -> super :: EmptyComponentTestClient",
            ])
        );
    }

    /// Test that root_client() is not generated when root has no entry points
    #[test]
    fn test_root_client_not_generated_without_entry_points() {
        let protocol: ItemMod = parse_quote! {
            pub mod no_root_entries {
                pub mod root {
                    use genie::{deploy, installation_request};
                    pub struct Root;
                    impl Root {
                        #[deploy]
                        pub async fn deploy() -> genie::Result<Self> {
                            Ok(Self)
                        }

                        #[installation_request]
                        pub async fn installation_request(
                            &mut self,
                            _component_type: NoRootEntriesComponents,
                        ) -> genie::Result<()> {
                            Ok(())
                        }
                    }
                }

                pub mod worker {
                    use genie::{install, view};
                    pub struct Worker;
                    impl Worker {
                        #[install]
                        pub async fn install(_installation_return_value: ()) -> genie::Result<Self> {
                            Ok(Self)
                        }

                        #[view]
                        pub fn get_status() -> genie::Result<u64> {
                            Ok(0)
                        }
                    }
                }
            }
        };

        let result = contract_macro_impl(TokenStream2::new(), quote! { #protocol });
        assert_that!(&result, compiles());

        let output_str = result.to_string();

        // root_client should NOT be generated since root has no entry/private functions
        assert_that!(
            output_str.as_str(),
            not(contains_substring("pub fn root_client"))
        );

        // Worker should still have client() since it has entry points
        assert_that!(
            output_str.as_str(),
            contains_patterns(&[
                "pub fn client (dest : :: genie :: GvmComponentId) -> super :: worker :: WorkerEntryRouter",
            ])
        );

        // contract_client should still be generated
        assert_that!(
            output_str.as_str(),
            contains_patterns(&[
                "pub fn contract_client (dest : :: genie :: GvmComponentId) -> super :: NoRootEntriesClient",
            ])
        );
    }

    /// Test protocol naming conventions
    #[test]
    fn test_protocol_naming_conventions() {
        let protocol_module: ItemMod = parse_quote! {
            pub mod my_test_protocol {
                pub mod root {
                    use genie::{deploy, installation_request, view};

                    pub struct RootStruct;

                    pub struct InstallationData;

                    pub enum MyTestProtocolComponents {
                        Root,
                    }

                    impl RootStruct {
                        #[installation_request]
                        pub async fn installation_request(
                            &mut self,
                            _component_type: MyTestProtocolComponents,
                        ) -> genie::Result<InstallationData> {
                            Ok(InstallationData)
                        }

                        #[deploy]
                        pub async fn deploy() -> genie::Result<Self> {
                            Ok(Self)
                        }

                        #[view]
                        pub fn get_info() -> genie::Result<String> {
                            Ok("info".to_string())
                        }
                    }
                }

                pub mod test_worker {
                    use genie::{install, view};

                    pub struct TestWorker;

                    impl TestWorker {
                        #[install]
                        pub async fn install(
                            _installation_return_value: super::root::InstallationData,
                        ) -> genie::Result<Self> {
                            Ok(Self)
                        }

                        #[view]
                        pub fn get_status() -> genie::Result<u64> {
                            Ok(100)
                        }
                    }
                }
            }
        };

        let result = contract_macro_impl(TokenStream2::new(), quote! { #protocol_module });
        let output_str = result.to_string();

        assert_that!(&result, compiles());

        // Test snake_case to PascalCase conversion for protocol name
        assert_that!(
            output_str.as_str(),
            contains_patterns(&[
                "pub struct MyTestProtocolClient",
                "pub struct MyTestProtocolInstaller",
                "pub enum MyTestProtocolProtocol",
            ])
        );

        // Test component name conversion (test_worker -> TestWorker)
        assert_that!(
            output_str.as_str(),
            contains_patterns(&[
                "pub struct TestWorkerEntryRouter",
                "pub trait TestWorkerComponentProtocol",
                "pub struct MyTestProtocolTestWorkerComponent",
            ])
        );
    }

    /// Test component code preservation
    #[test]
    fn test_component_code_preservation() {
        let protocol_module: ItemMod = parse_quote! {
            pub mod preservation_test {
                pub mod root {
                    use genie::{view, deploy};

                    /// Original documentation
                    pub struct PreservationTest {
                        pub field: u64,
                    }

                    impl PreservationTest {
                        #[deploy]
                        pub async fn deploy() -> genie::Result<Self> {
                            Ok(Self { field: 0 })
                        }

                        /// Original method documentation
                        #[view]
                        pub fn test_method() -> genie::Result<String> {
                            Ok("original implementation".to_string())
                        }

                        /// Non-macro method that should be preserved
                        #[allow_pub_on_non_entrypoint]
                        pub fn helper_method(&self) -> u64 {
                            self.field
                        }
                    }

                    /// Standalone function that should be preserved
                    pub fn standalone_function() -> bool {
                        true
                    }
                }
            }
        };

        let result = contract_macro_impl(TokenStream2::new(), quote! { #protocol_module });
        let output_str = result.to_string();

        assert_that!(&result, compiles());

        // Check that original code is preserved (looking for spaced format)
        assert_that!(
            output_str.as_str(),
            contains_patterns(&[
                "Original documentation",
                "pub struct PreservationTest",
                "pub field : u64",
                "Original method documentation",
                "\"original implementation\"",
                "Non-macro method that should be preserved",
                "pub fn helper_method",
                "Standalone function that should be preserved",
                "pub fn standalone_function",
            ])
        );
    }

    /// Test that install functions can omit the first parameter when installation_request returns ()
    /// Both syntaxes should work:
    /// 1. `fn install() -> Result<Self>` (omit parameter)
    /// 2. `fn install(_install_data: ()) -> Result<Self>` (explicit unit parameter)
    #[test]
    fn test_install_unit_parameter_both_syntaxes() {
        // Syntax 1: Omit the parameter entirely
        let protocol_module_omitted: ItemMod = parse_quote! {
            pub mod install_omit_test {
                pub mod root {
                    use genie::{deploy, installation_request, Result};

                    pub struct Root;

                    impl Root {
                        #[installation_request]
                        pub async fn installation_request(
                            &mut self,
                            _component_type: InstallOmitTestComponents,
                        ) -> Result<()> {
                            Ok(())
                        }

                        #[deploy]
                        pub async fn deploy() -> Result<Self> {
                            Ok(Self)
                        }
                    }
                }

                pub mod worker {
                    use genie::{install, view, Result};

                    pub struct Worker;

                    impl Worker {
                        // Syntax 1: No parameter - omit the unit type entirely
                        #[install]
                        pub async fn install() -> Result<Self> {
                            Ok(Self)
                        }

                        #[view]
                        pub fn status() -> Result<String> {
                            Ok("active".to_string())
                        }
                    }
                }
            }
        };

        let result_omitted =
            contract_macro_impl(TokenStream2::new(), quote! { #protocol_module_omitted });
        assert_that!(&result_omitted, compiles(),);

        // Syntax 2: Explicit () parameter
        let protocol_module_explicit: ItemMod = parse_quote! {
            pub mod install_explicit_test {
                pub mod root {
                    use genie::{deploy, installation_request, Result};

                    pub struct Root;

                    impl Root {
                        #[installation_request]
                        pub async fn installation_request(
                            &mut self,
                            _component_type: InstallExplicitTestComponents,
                        ) -> Result<()> {
                            Ok(())
                        }

                        #[deploy]
                        pub async fn deploy() -> Result<Self> {
                            Ok(Self)
                        }
                    }
                }

                pub mod worker {
                    use genie::{install, view, Result};

                    pub struct Worker;

                    impl Worker {
                        // Syntax 2: Explicit () parameter - backwards compatible
                        #[install]
                        pub async fn install(_install_data: ()) -> Result<Self> {
                            Ok(Self)
                        }

                        #[view]
                        pub fn status() -> Result<String> {
                            Ok("active".to_string())
                        }
                    }
                }
            }
        };

        let result_explicit =
            contract_macro_impl(TokenStream2::new(), quote! { #protocol_module_explicit });
        assert_that!(&result_explicit, compiles(),);
    }
}
