#![no_std]

//! # Install Remote Component Test Contract
//!
//! This test contract demonstrates installing a component from another protocol
//! with additional install parameters. It uses the `two-components` protocol's
//! `RemoteComponent` installer to verify that extra install params are properly
//! serialized and passed through the entity manager.

extern crate alloc;

use genie::contract;

#[contract]
pub mod install_remote_component {
    pub mod root {
        use alloc::{format, string::String};
        use genie::prelude::{Debug, Storage};
        use genie::{GvmComponentId, Result, deploy, installation_request, owner, view};
        use two_components::two_components::TwoComponentsClient;

        pub struct InstallRemoteRoot;

        impl InstallRemoteRoot {
            #[deploy]
            pub async fn deploy() -> Result<Self> {
                Ok(Self)
            }

            /// Called when a component requests installation.
            #[installation_request]
            pub async fn installation_request(
                &mut self,
                _component_type: RootComponent,
            ) -> Result<()> {
                Ok(())
            }

            /// Install a RemoteComponent from two-components protocol with custom parameters.
            ///
            /// This function tests the multi-param install flow by:
            /// 1. Using the TwoComponentsClient installer
            /// 2. Passing a u32 config_value and String config_name
            /// 3. The RemoteComponent::install logs these values
            /// 4. We store and return the installed component ID
            #[owner]
            pub async fn install_remote_with_params(
                two_components_system: GvmComponentId,
                config_value: u32,
                config_name: String,
            ) -> Result<GvmComponentId> {
                Debug::log(format!(
                    "Installing RemoteComponent with config_value={config_value}, config_name={config_name}"
                ));

                // Prepare install arguments with descriptive names
                let target_contract = *two_components_system.header().contract();
                let installation_result = TwoComponentsClient::installer()
                    .remote_component
                    .install(target_contract, config_value, config_name)
                    .await?;

                let installed_component_id = installation_result.installed_component;

                Debug::log(format!(
                    "RemoteComponent installed: {installed_component_id:?}"
                ));

                // Store the installed component ID for later retrieval
                Storage::save(installed_component_id)?;

                Ok(installed_component_id)
            }

            /// Returns the ID of the installed RemoteComponent.
            ///
            /// # Returns
            /// The GvmComponentId of the last installed component.
            ///
            /// # Errors
            /// Returns an error if no component has been installed.
            #[view]
            pub fn get_installed_component() -> Result<GvmComponentId> {
                Storage::load()
            }
        }
    }
}
