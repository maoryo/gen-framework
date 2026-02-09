#![no_std]

//! # Two Components Test Contract
//!
//! This crate contains a test contract with advanced multi-role functionality,
//! demonstrating two roles (root, remote) and testing component interaction and communication.

extern crate alloc;

use genie::contract;

/// Implementation of the two components protocol
///
/// Provides the simplest possible implementation demonstrating basic contract functionality.
/// This serves as a minimal example and regression test for the contract system.
#[contract]
pub mod two_components {
    pub mod root {
        use alloc::string::{String, ToString};
        use genie::{Result, deploy, gas, installation_request, private, view};

        /// Root implementation struct for hello world operations
        pub struct TwoComponentsRoot;

        impl TwoComponentsRoot {
            #[view]
            pub fn hello_world() -> Result<String> {
                TwoComponentsRoot::hello_world_inner()
            }

            /// Deploys the two components contract.
            ///
            /// Persists the provided reply into Storage for subsequent hello_world calls.
            #[deploy]
            pub async fn deploy() -> Result<Self> {
                Ok(Self)
            }

            /// Called when a component requests installation.
            #[installation_request]
            pub async fn installation_request(
                &mut self,
                _component_type: TwoComponentsComponents,
            ) -> Result<()> {
                Ok(())
            }

            fn hello_world_inner() -> Result<String> {
                let message = "hello world";
                Ok(message.to_string())
            }

            // Example of a private function with gas configuration as a separate attribute
            #[private]
            #[gas(min_gas = 500, max_gas = 100000000)]
            pub fn return_hello_world() -> Result<String> {
                TwoComponentsRoot::hello_world_inner()
            }
        }
    }

    pub mod remote_component {
        use alloc::format;
        use alloc::string::String;
        use genie::prelude::{Component, Debug};
        use genie::{Result, install, view};

        pub struct RemoteComponent {
            config_value: u32,
            config_name: String,
        }

        impl RemoteComponent {
            // Example of a view function with gas configuration as an inline attribute
            #[view(min_gas = 1000, max_gas = 100000000)]
            pub async fn remote_two_components_call() -> Result<String> {
                let caller = Component::current_operation_context();
                let client = super::TwoComponentsClient::new(caller.to.root_component_id());
                Debug::log(alloc::format!(
                    "caller.to.root_component_id() {:?}",
                    caller.to.root_component_id()
                ));
                Ok(client.root.remote.return_hello_world().await?)
            }

            /// Returns the config_name stored during installation.
            #[view]
            pub fn get_config_name(&self) -> Result<String> {
                Ok(self.config_name.clone())
            }

            /// Returns the config_value stored during installation.
            #[view]
            pub fn get_config_value(&self) -> Result<u32> {
                Ok(self.config_value)
            }

            /// Install with additional parameters to test the multi-param install flow.
            #[install]
            pub async fn install(
                _metadata: (),
                config_value: u32,
                config_name: String,
            ) -> Result<Self> {
                Debug::log(format!(
                    "RemoteComponent::install called with config_value={config_value}, config_name={config_name}"
                ));
                Ok(Self {
                    config_value,
                    config_name,
                })
            }
        }
    }
}
