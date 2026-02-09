#![no_std]

//! # Remote Contract Deploy Test Contract
//!
//! This test contract validates the deploy functionality through the installer.
//! It tests deploying contracts and installing components from those deployed contracts.
//!
//! ## Test Flow
//!
//! 1. Root's deploy:
//!    - Deploys a fungible token contract
//!    - Installs a holder from that deployed FT
//!
//! 2. Helper's install:
//!    - Receives the FT contract reference from root
//!    - Deploys another fungible token contract
//!    - Installs a holder from that newly deployed contract
//!    - Installs another holder from the root's FT

extern crate alloc;

use genie::contract;

#[contract]
pub mod remote_contract_deploy {
    pub mod root {
        use alloc::format;
        use alloc::string::String;
        use borsh::{BorshDeserialize, BorshSerialize};
        use fungible_token::FungibleTokenClient;
        use fungible_token::token_store::{Decimals, Uris};
        use genie::prelude::Debug;
        use genie::{
            GenieError, GvmComponentId, GvmContract, GvmContractCodeId, Result, deploy,
            installation_request, owner, view,
        };

        /// Metadata passed to helper during installation
        #[derive(Clone, Debug, BorshSerialize, BorshDeserialize)]
        pub struct DeployedFtInfo {
            /// The contract reference for the FT deployed by root
            pub ft_contract: GvmContract,
            /// The code ID used to deploy (for helper to deploy its own)
            pub ft_code_id: GvmContractCodeId,
        }

        /// Root component that deploys FT and installs a holder
        #[derive(Clone, BorshSerialize, BorshDeserialize)]
        pub struct RemoteContractDeployRoot {
            /// The deployed fungible token contract
            deployed_ft_contract: Option<GvmContract>,
            /// The holder component installed on this root
            holder_id: Option<GvmComponentId>,
            /// The FT code ID for passing to helper
            ft_code_id: Option<GvmContractCodeId>,
        }

        impl RemoteContractDeployRoot {
            /// Deploys the contract with a fungible token deployment.
            ///
            /// # Arguments
            ///
            /// * `ft_code_id` - The code ID of the pushed fungible token contract to deploy
            /// * `ft_name` - Name for the fungible token
            /// * `ft_symbol` - Symbol for the fungible token
            #[deploy]
            pub async fn deploy(
                ft_code_id: GvmContractCodeId,
                ft_name: String,
                ft_symbol: String,
            ) -> Result<Self> {
                Debug::log(format!(
                    "RemoteContractDeployRoot::deploy - deploying FT with code_id={ft_code_id:?}"
                ));

                // Deploy the fungible token contract
                let deploy_result = FungibleTokenClient::deploy(
                    ft_code_id,
                    ft_name,
                    ft_symbol,
                    Decimals::new(18),
                    Uris::new(None, None),
                    None,
                    None,
                )
                .await?;

                Debug::log(format!(
                    "FT deployed: contract={:?}, component={:?}",
                    deploy_result.contract, deploy_result.deployed_component
                ));

                // Install a holder from the deployed FT on our entity
                let holder_result = FungibleTokenClient::installer()
                    .holder
                    .install(deploy_result.contract)
                    .await?;

                Debug::log(format!(
                    "Holder installed: {:?}",
                    holder_result.installed_component
                ));

                Ok(Self {
                    deployed_ft_contract: Some(deploy_result.contract),
                    holder_id: Some(holder_result.installed_component),
                    ft_code_id: Some(ft_code_id),
                })
            }

            /// Get the deployed FT contract reference
            #[view]
            pub fn get_deployed_ft_contract(&self) -> Result<Option<GvmContract>> {
                Ok(self.deployed_ft_contract)
            }

            /// Get the holder component ID
            #[view]
            pub fn get_holder_id(&self) -> Result<Option<GvmComponentId>> {
                Ok(self.holder_id)
            }

            /// Install the helper component
            #[owner]
            pub async fn install_helper(&mut self) -> Result<GvmComponentId> {
                let install_result = super::RemoteContractDeployClient::installer()
                    .helper
                    .install(*Self::context().to.header().contract())
                    .await?;

                Debug::log(format!(
                    "Helper installed: {:?}",
                    install_result.installed_component
                ));

                Ok(install_result.installed_component)
            }

            /// Called when a component requests installation.
            ///
            /// Passes the deployed FT info to helper components.
            #[installation_request]
            pub async fn installation_request(
                &mut self,
                _component_type: RemoteContractDeployComponents,
            ) -> Result<DeployedFtInfo> {
                // Pass the deployed FT info to helper components
                let ft_contract = self.deployed_ft_contract.ok_or_else(|| {
                    GenieError::StorageError("FT contract not deployed yet".into())
                })?;
                let ft_code_id = self
                    .ft_code_id
                    .ok_or_else(|| GenieError::StorageError("FT code ID not set".into()))?;
                Ok(DeployedFtInfo {
                    ft_contract,
                    ft_code_id,
                })
            }
        }
    }

    pub mod helper {
        use alloc::format;
        use borsh::{BorshDeserialize, BorshSerialize};
        use fungible_token::FungibleTokenClient;
        use fungible_token::token_store::{Decimals, Uris};
        use genie::prelude::Debug;
        use genie::{GvmComponentId, GvmContract, Result, install, view};

        /// Helper component that deploys its own FT and installs holders
        #[derive(Clone, BorshSerialize, BorshDeserialize)]
        pub struct Helper {
            /// The FT contract deployed by helper
            helper_deployed_ft: Option<GvmContract>,
            /// Holder from helper's deployed FT
            helper_ft_holder: Option<GvmComponentId>,
            /// Holder from root's deployed FT
            root_ft_holder: Option<GvmComponentId>,
        }

        impl Helper {
            /// Install the helper component.
            ///
            /// This will:
            /// 1. Deploy a new fungible token contract
            /// 2. Install a holder from that newly deployed contract
            /// 3. Install another holder from the root's FT (from installation return value)
            #[install]
            pub async fn install(ft_info: DeployedFtInfo) -> Result<Self> {
                Debug::log(format!(
                    "Helper::install - received ft_info: contract={:?}, code_id={:?}",
                    ft_info.ft_contract, ft_info.ft_code_id
                ));

                // 1. Deploy another fungible token contract using the same code ID
                let helper_deploy_result = FungibleTokenClient::deploy(
                    ft_info.ft_code_id,
                    "HelperToken".into(),
                    "HELP".into(),
                    Decimals::new(18),
                    Uris::new(None, None),
                    None,
                    None,
                )
                .await?;

                Debug::log(format!(
                    "Helper deployed its own FT: contract={:?}",
                    helper_deploy_result.contract
                ));

                // 2. Install a holder from helper's deployed FT
                let helper_holder_result = FungibleTokenClient::installer()
                    .holder
                    .install(helper_deploy_result.contract)
                    .await?;

                Debug::log(format!(
                    "Helper installed holder from its FT: {:?}",
                    helper_holder_result.installed_component
                ));

                // 3. Install another holder from root's FT
                let root_holder_result = FungibleTokenClient::installer()
                    .holder
                    .install(ft_info.ft_contract)
                    .await?;

                Debug::log(format!(
                    "Helper installed holder from root's FT: {:?}",
                    root_holder_result.installed_component
                ));

                Ok(Self {
                    helper_deployed_ft: Some(helper_deploy_result.contract),
                    helper_ft_holder: Some(helper_holder_result.installed_component),
                    root_ft_holder: Some(root_holder_result.installed_component),
                })
            }

            /// Get the FT contract deployed by helper
            #[view]
            pub fn get_helper_deployed_ft(&self) -> Result<Option<GvmContract>> {
                Ok(self.helper_deployed_ft)
            }

            /// Get the holder from helper's deployed FT
            #[view]
            pub fn get_helper_ft_holder(&self) -> Result<Option<GvmComponentId>> {
                Ok(self.helper_ft_holder)
            }

            /// Get the holder from root's deployed FT
            #[view]
            pub fn get_root_ft_holder(&self) -> Result<Option<GvmComponentId>> {
                Ok(self.root_ft_holder)
            }
        }
    }
}
