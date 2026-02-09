use genie::contract;

/// Implementation of the escrow protocol
///
/// Provides secure token holding capabilities with both local and remote
/// escrow operations, including funding source management and token lifecycle control.
#[contract]
pub mod escrow {
    pub mod root {
        use genie::prelude::Storage;
        use genie::{Result, deploy, installation_request};

        /// Escrow system implementation
        pub struct EscrowRoot;

        // Re-export GvmComponentId as the installation_request return type so it's accessible as super::root::GvmComponentId
        pub use genie::GvmComponentId;

        impl EscrowRoot {
            /// Deploys the escrow system with a holder system
            ///
            /// # Errors
            ///
            /// Returns error if storage operations fail
            #[deploy]
            pub async fn deploy(holder_system: GvmComponentId) -> Result<Self> {
                Storage::save(holder_system)?;
                Ok(Self)
            }

            /// Called when a component requests installation.
            ///
            /// Tells the escrow component which holder system to use.
            #[installation_request]
            pub async fn installation_request(
                &mut self,
                _component_type: EscrowComponents,
            ) -> Result<GvmComponentId> {
                let holder_system = Storage::load::<GvmComponentId>()?;
                Ok(holder_system)
            }
        }
    }

    /// Local escrow implementation for same-context operations
    pub mod local_escrow {
        use crate::escrow_utils::{EscrowCommon, EscrowConfig};
        use fungible_token::FungibleTokenClient;
        use genie::{AmountInSubunits, GvmContract, Result, install, owner, view};

        /// Local escrow implementation struct
        pub struct LocalEscrow;

        impl LocalEscrow {
            #[owner]
            pub fn escrow(amount: AmountInSubunits) -> Result<()> {
                // load my holder
                let (my_holder, funding_source) =
                    EscrowConfig::get_holder_and_funding_source_boxed_component()?;
                // get fungible token client:
                let fungible_token_client = FungibleTokenClient::new(funding_source);
                fungible_token_client
                    .holder
                    .local
                    .transfer_same_entity(amount, my_holder)?;
                Ok(())
            }

            #[owner]
            pub fn rebate(amount: AmountInSubunits, burn: Option<AmountInSubunits>) -> Result<()> {
                let (my_holder, funding_source) =
                    EscrowConfig::get_holder_and_funding_source_boxed_component()?;

                // create a client for the sub component holder
                let fungible_token_client =
                    EscrowCommon::validate_rebate_balance_and_get_local_client(
                        amount, burn, my_holder,
                    )?;

                fungible_token_client
                    .holder
                    .local
                    .transfer_same_entity(amount, funding_source)?;

                if let Some(burn) = burn {
                    fungible_token_client.holder.local.burn(burn)?;
                }
                Ok(())
            }

            #[owner]
            pub fn burn(amount: AmountInSubunits) -> Result<()> {
                EscrowCommon::burn(amount)
            }

            #[owner]
            pub fn set_funding_source(funding_source: GvmComponentId) -> Result<()> {
                EscrowCommon::set_funding_source(funding_source, true)
            }

            #[view]
            pub fn escrow_balance() -> Result<AmountInSubunits> {
                EscrowCommon::escrow_balance()
            }

            #[view]
            pub fn my_holders_system() -> Result<GvmContract> {
                EscrowCommon::my_holders_system()
            }

            /// Installs the local escrow component
            ///
            /// # Errors
            ///
            /// Returns error if:
            /// - Storage operations fail
            /// - Funding source validation fails
            /// - Component installation fails
            #[install]
            pub async fn install(holder_system: GvmComponentId) -> Result<Self> {
                EscrowCommon::install(holder_system).await?;
                Ok(Self)
            }
        }
    }

    /// Remote escrow implementation for cross-context operations
    pub mod remote_escrow {
        use crate::escrow_utils::{EscrowCommon, EscrowConfig};
        use fungible_token::FungibleTokenClient;
        use genie::{AmountInSubunits, GvmContract, Result, install, owner, view};

        /// Remote escrow implementation struct
        pub struct RemoteEscrow;

        impl RemoteEscrow {
            #[owner]
            pub async fn escrow(amount: AmountInSubunits) -> Result<()> {
                // load my holder
                let (my_holder, funding_source) =
                    EscrowConfig::get_holder_and_funding_source_boxed_component()?;
                // get fungible token client:
                let fungible_token_client = FungibleTokenClient::new(funding_source);
                fungible_token_client
                    .holder
                    .remote
                    .transfer(amount, my_holder, true)
                    .await?;
                Ok(())
            }

            #[owner]
            pub async fn rebate(
                amount: AmountInSubunits,
                burn: Option<AmountInSubunits>,
            ) -> Result<()> {
                let (my_holder, funding_source) =
                    EscrowConfig::get_holder_and_funding_source_boxed_component()?;

                // create a client for the sub component holder
                let escrow_my_holder_ft_client =
                    EscrowCommon::validate_rebate_balance_and_get_local_client(
                        amount, burn, my_holder,
                    )?;

                escrow_my_holder_ft_client
                    .holder
                    .remote
                    .transfer(
                        amount,
                        funding_source,
                        false, // no need to wait for confirmation
                    )
                    .spawn();

                if let Some(burn) = burn {
                    escrow_my_holder_ft_client.holder.local.burn(burn)?;
                }

                Ok(())
            }

            #[owner]
            pub fn burn(amount: AmountInSubunits) -> Result<()> {
                EscrowCommon::burn(amount)
            }

            #[owner]
            pub fn set_funding_source(funding_source: GvmComponentId) -> Result<()> {
                EscrowCommon::set_funding_source(funding_source, false)
            }

            #[view]
            pub fn escrow_balance() -> Result<AmountInSubunits> {
                EscrowCommon::escrow_balance()
            }

            #[view]
            pub fn my_holders_system() -> Result<GvmContract> {
                EscrowCommon::my_holders_system()
            }

            /// Installs the remote escrow component
            ///
            /// # Errors
            ///
            /// Returns error if:
            /// - Storage operations fail
            /// - Funding source validation fails
            /// - Component installation fails
            #[install]
            pub async fn install(holder_system: GvmComponentId) -> Result<Self> {
                EscrowCommon::install(holder_system).await?;
                Ok(Self)
            }
        }
    }
}
