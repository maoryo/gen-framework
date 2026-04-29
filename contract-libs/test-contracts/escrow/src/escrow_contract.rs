use genie::contract;

/// Implementation of the escrow protocol
///
/// Provides secure token holding capabilities with both local and remote
/// escrow operations, including funding source management and token lifecycle control.
#[contract]
pub mod escrow {
    pub mod root {
        use genie::prelude::Storage;
        use genie::{GvmContract, Result, deploy, installation_request};

        /// Escrow system implementation
        pub struct EscrowRoot;

        impl EscrowRoot {
            /// Deploys the escrow system with a holder system
            ///
            /// # Errors
            ///
            /// Returns error if storage operations fail
            #[deploy]
            pub async fn deploy(holder_system: GvmContract) -> Result<Self> {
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
            ) -> Result<GvmContract> {
                let holder_system = Storage::load::<GvmContract>()?;
                Ok(holder_system)
            }
        }
    }

    /// Local escrow implementation for same-context operations
    pub mod local_escrow {
        use crate::escrow_utils::{EscrowCommon, EscrowConfig};
        use fungible_token::fungible_token_contract::implementation::implementation as ft_impl;
        use genie::prelude::Component;
        use genie::{AmountInSubunits, GvmComponentId, GvmContract, Result, install, owner, view};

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

                if let Some(unwrapped_burn) = burn {
                    my_holder.local.burn(unwrapped_burn)?;
                }
                Ok(())
            }

            #[owner]
            pub fn burn(amount: AmountInSubunits) -> Result<()> {
                EscrowCommon::burn(amount)
            }

            #[owner]
            pub fn set_funding_source(funding_source: ft_impl::Holder) -> Result<()> {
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

            #[owner]
            pub async fn set_custom_route(route_to: GvmComponentId) -> Result<()> {
                Component::set_default_route(route_to).await
            }

            #[owner]
            pub async fn clear_custom_route() -> Result<()> {
                Component::remove_default_route(EscrowCommon::my_holders_system()?).await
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
            pub async fn install(holder_system: GvmContract) -> Result<Self> {
                EscrowCommon::install(holder_system).await?;
                Ok(Self)
            }
        }
    }

    /// Remote escrow implementation for cross-context operations
    pub mod remote_escrow {
        use crate::escrow_utils::{EscrowCommon, EscrowConfig};
        use fungible_token::fungible_token_contract::implementation::implementation as ft_impl;
        use genie::{AmountInSubunits, GvmContract, Result, install, owner, view};

        /// Remote escrow implementation struct
        pub struct RemoteEscrow;

        impl RemoteEscrow {
            #[owner]
            pub async fn escrow(amount: AmountInSubunits) -> Result<()> {
                let (my_holder, funding_source) = EscrowConfig::get_holder_and_funding_source()?;
                funding_source
                    .remote
                    .transfer_with_confirmation(amount, my_holder)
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

                my_holder.remote.transfer(amount, funding_source).spawn();

                if let Some(unwrapped_burn) = burn {
                    my_holder.local.burn(unwrapped_burn)?;
                }

                Ok(())
            }

            #[owner]
            pub fn burn(amount: AmountInSubunits) -> Result<()> {
                EscrowCommon::burn(amount)
            }

            #[owner]
            pub fn set_funding_source(funding_source: ft_impl::Holder) -> Result<()> {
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
            pub async fn install(holder_system: GvmContract) -> Result<Self> {
                EscrowCommon::install(holder_system).await?;
                Ok(Self)
            }
        }
    }
}
