use crate::escrow_errors::EscrowError;
use borsh::{BorshDeserialize, BorshSerialize};
use fungible_token::FungibleTokenClient;
use fungible_token::fungible_token_contract::instance::GenToken;
use fungible_token::fungible_token_contract::instance::gen_token::Holder;
use genie::prelude::{Component, Storage};
use genie::{AmountInSubunits, GvmContract, Result, ensure};

/// Configuration for escrow operations
///
/// Stores the funding source and holder contract refs for escrow management.
#[derive(BorshSerialize, BorshDeserialize, Clone)]
pub struct EscrowConfig {
    /// Optional funding source holder that provides tokens for escrow
    pub funding_source: Option<Holder>,
    /// The holder component that temporarily stores escrowed tokens
    pub my_holder: Holder,
}

impl EscrowConfig {
    /// Gets the holder and funding source from storage
    ///
    /// # Errors
    ///
    /// Returns error if:
    /// - Configuration cannot be loaded from storage
    /// - No funding source is configured
    pub fn get_holder_and_funding_source() -> Result<(Holder, Holder)> {
        let config = Storage::load::<EscrowConfig>()?;
        match config.funding_source {
            Some(funding_source) => Ok((config.my_holder, funding_source)),
            None => Err(EscrowError::NoFundingSourceIsSet.into()),
        }
    }
}

pub struct EscrowCommon;

impl EscrowCommon {
    pub fn burn(amount: AmountInSubunits) -> Result<()> {
        let config = Storage::load::<EscrowConfig>()?;
        Ok(config.my_holder.local.burn(amount)?)
    }

    pub async fn install(holder_system: GenToken) -> Result<()> {
        let installed = FungibleTokenClient::installer()
            .holder
            .install(*holder_system.component_id().header().contract())
            .await?;
        let my_holder: Holder = installed.installed_component.try_into()?;

        Component::set_default_route(None, *my_holder.component_id()).await?;

        Storage::save(EscrowConfig {
            funding_source: None,
            my_holder,
        })?;

        Ok(())
    }

    pub fn set_funding_source(funding_source: Holder, funding_source_local: bool) -> Result<()> {
        let funding_source_component_id = funding_source.component_id();
        ensure!(
            funding_source_local == Component::is_same_entity(funding_source_component_id),
            EscrowError::FundingSourceMisconfiguration
        );
        ensure!(
            Storage::load::<EscrowConfig>()?
                .my_holder
                .component_id()
                .header()
                .contract()
                == funding_source_component_id.header().contract(),
            EscrowError::HolderSystemsMismatch
        );
        let mut config = Storage::load_guarded::<EscrowConfig>()?;
        config.funding_source = Some(funding_source);
        Ok(())
    }

    pub fn validate_rebate_balance(
        amount: AmountInSubunits,
        burn: Option<AmountInSubunits>,
        my_holder: &Holder,
    ) -> Result<()> {
        let balance = my_holder.local.balance()?;

        let total_required = amount
            .checked_add(burn.unwrap_or(AmountInSubunits::new(0)))
            .ok_or(EscrowError::IntegerArithmeticOverflow)?;
        ensure!(balance >= total_required, EscrowError::InsufficientFunds);
        Ok(())
    }

    pub fn escrow_balance() -> Result<AmountInSubunits> {
        let config = Storage::load_zero_copy::<EscrowConfig>()?;
        Ok(config.my_holder.local.balance()?)
    }

    pub fn my_holders_system() -> Result<GvmContract> {
        let config = Storage::load_zero_copy::<EscrowConfig>()?;
        Ok(*config.my_holder.component_id().header().contract())
    }
}
