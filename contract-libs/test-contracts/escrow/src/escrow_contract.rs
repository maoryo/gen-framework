use genie::contract;

/// Implementation of the escrow protocol
///
/// Provides secure token holding capabilities with both local and remote
/// escrow operations, including funding source management and token lifecycle control.
#[contract]
pub mod escrow {
    pub mod root {
        use fungible_token::fungible_token_contract::instance::GenToken;
        use genie::prelude::Storage;
        use genie::{Result, deploy, installation_request};

        /// Escrow system implementation
        pub struct EscrowRoot;

        impl EscrowRoot {
            /// Deploys the escrow system with a holder system
            ///
            /// # Errors
            ///
            /// Returns error if storage operations fail
            #[deploy]
            pub async fn deploy(holder_system: GenToken) -> Result<Self> {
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
            ) -> Result<GenToken> {
                let holder_system = Storage::load::<GenToken>()?;
                Ok(holder_system)
            }
        }
    }

    /// Local escrow implementation for same-context operations
    pub mod local_escrow {
        use crate::escrow_utils::{EscrowCommon, EscrowConfig};
        use fungible_token::fungible_token_contract::instance::GenToken;
        use fungible_token::fungible_token_contract::instance::gen_token::Holder;
        use genie::{AmountInSubunits, GvmContract, Result, install, owner, view};

        /// Local escrow implementation struct
        pub struct LocalEscrow;

        impl LocalEscrow {
            #[owner]
            pub fn escrow(amount: AmountInSubunits) -> Result<()> {
                let (my_holder, funding_source) = EscrowConfig::get_holder_and_funding_source()?;
                funding_source
                    .local
                    .transfer_same_entity(amount, my_holder)?;
                Ok(())
            }

            #[owner]
            pub fn rebate(amount: AmountInSubunits, burn: Option<AmountInSubunits>) -> Result<()> {
                let (my_holder, funding_source) = EscrowConfig::get_holder_and_funding_source()?;
                EscrowCommon::validate_rebate_balance(amount, burn, &my_holder)?;

                my_holder
                    .local
                    .transfer_same_entity(amount, funding_source)?;

                if let Some(burn) = burn {
                    my_holder.local.burn(burn)?;
                }
                Ok(())
            }

            #[owner]
            pub fn burn(amount: AmountInSubunits) -> Result<()> {
                EscrowCommon::burn(amount)
            }

            #[owner]
            pub fn set_funding_source(funding_source: Holder) -> Result<()> {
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
            pub async fn install(holder_system: GenToken) -> Result<Self> {
                EscrowCommon::install(holder_system).await?;
                Ok(Self)
            }
        }
    }

    /// Remote escrow implementation for cross-context operations
    pub mod remote_escrow {
        use crate::escrow_utils::{EscrowCommon, EscrowConfig};
        use fungible_token::fungible_token_contract::instance::GenToken;
        use fungible_token::fungible_token_contract::instance::gen_token::Holder;
        use genie::{AmountInSubunits, GvmContract, Result, install, owner, view};

        /// Remote escrow implementation struct
        pub struct RemoteEscrow;

        impl RemoteEscrow {
            #[owner]
            pub async fn escrow(amount: AmountInSubunits) -> Result<()> {
                let (my_holder, funding_source) = EscrowConfig::get_holder_and_funding_source()?;
                funding_source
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
                let (my_holder, funding_source) = EscrowConfig::get_holder_and_funding_source()?;
                EscrowCommon::validate_rebate_balance(amount, burn, &my_holder)?;

                my_holder
                    .remote
                    .transfer(amount, funding_source, false)
                    .spawn();

                if let Some(burn) = burn {
                    my_holder.local.burn(burn)?;
                }

                Ok(())
            }

            #[owner]
            pub fn burn(amount: AmountInSubunits) -> Result<()> {
                EscrowCommon::burn(amount)
            }

            #[owner]
            pub fn set_funding_source(funding_source: Holder) -> Result<()> {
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
            pub async fn install(holder_system: GenToken) -> Result<Self> {
                EscrowCommon::install(holder_system).await?;
                Ok(Self)
            }
        }
    }
}
