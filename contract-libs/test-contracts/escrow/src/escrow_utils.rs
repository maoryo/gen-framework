use crate::escrow_errors::EscrowError;
use borsh::{BorshDeserialize, BorshSerialize};
use fungible_token::FungibleTokenClient;
use genie::prelude::{Component, Storage};
use genie::{AmountInSubunits, GvmComponentId, GvmContract, Result, ensure};
/// Configuration for escrow operations
///
/// Stores the funding source and holder component IDs for escrow management.
#[derive(BorshSerialize, BorshDeserialize, Clone)]
pub struct EscrowConfig {
    /// Optional funding source component ID that provides tokens for escrow
    pub funding_source: Option<GvmComponentId>,
    /// The holder component that temporarily stores escrowed tokens
    pub my_holder: GvmComponentId,
}

impl EscrowConfig {
    /// Gets the holder and funding source from storage
    ///
    /// # Errors
    ///
    /// Returns error if:
    /// - Configuration cannot be loaded from storage
    /// - No funding source is configured
    pub fn get_holder_and_funding_source_boxed_component()
    -> Result<(GvmComponentId, GvmComponentId)> {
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
        let fungible_token_client: FungibleTokenClient = FungibleTokenClient::new(config.my_holder);
        Ok(fungible_token_client.holder.local.burn(amount)?)
    }

    pub async fn install(holder_system: GvmComponentId) -> Result<()> {
        let my_holder = FungibleTokenClient::installer()
            .holder
            .install(*holder_system.header().contract())
            .await?
            .installed_component;

        Storage::save(EscrowConfig {
            funding_source: None,
            my_holder,
        })?;

        // Set default route: when someone targets this component with the holder's contract
        Component::set_default_route(None, my_holder).await?;

        Ok(())
    }

    pub fn set_funding_source(
        funding_source: GvmComponentId,
        funding_source_local: bool,
    ) -> Result<()> {
        ensure!(
            funding_source_local == Component::is_same_entity(&funding_source),
            EscrowError::FundingSourceMisconfiguration
        );
        ensure!(
            Storage::load::<EscrowConfig>()?
                .my_holder
                .header()
                .contract()
                == funding_source.header().contract(),
            EscrowError::HolderSystemsMismatch
        );
        let mut config = Storage::load_guarded::<EscrowConfig>()?;
        config.funding_source = Some(funding_source);
        Ok(())
    }

    pub fn validate_rebate_balance_and_get_local_client(
        amount: AmountInSubunits,
        burn: Option<AmountInSubunits>,
        my_holder: GvmComponentId,
    ) -> Result<FungibleTokenClient> {
        let fungible_token_client = FungibleTokenClient::new(my_holder);
        let balance = fungible_token_client.holder.local.balance()?;

        let total_required = amount
            .checked_add(burn.unwrap_or(AmountInSubunits::new(0)))
            .ok_or(EscrowError::IntegerArithmeticOverflow)?;
        ensure!(balance >= total_required, EscrowError::InsufficientFunds);
        Ok(fungible_token_client)
    }

    pub fn escrow_balance() -> Result<AmountInSubunits> {
        let config = Storage::load_zero_copy::<EscrowConfig>()?;
        let fungible_token_client = FungibleTokenClient::new(config.my_holder);
        Ok(fungible_token_client.holder.local.balance()?)
    }

    pub fn my_holders_system() -> Result<GvmContract> {
        let config = Storage::load_zero_copy::<EscrowConfig>()?;
        Ok(*config.my_holder.header().contract())
    }
}
