use crate::safe_swap_errors::SafeSwapError;
use borsh::{BorshDeserialize, BorshSerialize};
use fungible_token::FungibleTokenClient;
use genie::prelude::{Component, Storage};
use genie::{AmountInSubunits, CallerIdentity, GvmComponentId, GvmContract, Result, ensure};

/// Stores the two token holder component IDs for order management.
#[derive(BorshSerialize, BorshDeserialize, Clone)]
pub struct OrderConfig {
    /// The holder component for the first token type
    pub holder_token_a: GvmComponentId,
    /// The holder component for the second token type
    pub holder_token_b: GvmComponentId,
}

/// Represents a single swap order. Only one order can be active at a time per Order component.
#[derive(BorshSerialize, BorshDeserialize, Clone)]
pub struct OrderState {
    /// If true, the owner is offering token A, otherwise offering token B
    pub a2b: bool,
    /// Amount of the token being offered
    pub give_amount: AmountInSubunits,
    /// Amount of the token wanted in return
    pub want_amount: AmountInSubunits,
}

/// Exchange state tracking
///
/// Tracks whether an exchange is in progress and partner information.
#[derive(BorshSerialize, BorshDeserialize, Clone)]
pub struct ExchangeState {
    /// Whether an exchange is currently in progress
    pub in_exchange: bool,
    /// Expected partner order component ID
    pub expected_partner_component: Option<GvmComponentId>,
}

pub struct OrderCommon;

impl OrderCommon {
    /// Installs an order component with two token holders
    ///
    /// Creates two sub-component holders, one for each token type.
    ///
    /// # Arguments
    ///
    /// * `token_a_system` - The system for the first token type
    /// * `token_b_system` - The system for the second token type
    ///
    /// # Errors
    ///
    /// Returns error if:
    /// - Storage operations fail
    /// - Component installation fails
    pub async fn install(token_a_root: GvmContract, token_b_root: GvmContract) -> Result<()> {
        let holder_token_a = FungibleTokenClient::installer()
            .holder
            .install(token_a_root)
            .await?
            .installed_component;

        let holder_token_b = FungibleTokenClient::installer()
            .holder
            .install(token_b_root)
            .await?
            .installed_component;

        Storage::save(OrderConfig {
            holder_token_a,
            holder_token_b,
        })?;

        Storage::save(Option::<OrderState>::None)?;
        Storage::save(ExchangeState {
            in_exchange: false,
            expected_partner_component: None,
        })?;

        Ok(())
    }

    /// Creates or updates an order
    ///
    /// Validates that the order component has sufficient balance of the token being offered,
    /// then saves the order state. If an order already exists, it is replaced. Cannot replace
    /// an order if an exchange is currently in progress.
    ///
    /// # Arguments
    ///
    /// * `a2b` - If true, swap direction is A→B (offering token A, wanting token B), otherwise B→A
    /// * `give_amount` - Amount of the token being offered
    /// * `want_amount` - Amount of the token wanted in return
    ///
    /// # Errors
    ///
    /// Returns error if:
    /// - Exchange is in progress
    /// - Configuration cannot be loaded
    /// - Insufficient balance of the token being offered
    /// - Storage operations fail
    pub fn make_order(
        a2b: bool,
        give_amount: AmountInSubunits,
        want_amount: AmountInSubunits,
    ) -> Result<()> {
        // Check that exchange is not in progress
        let exchange_state = Storage::load::<ExchangeState>()?;
        ensure!(
            !exchange_state.in_exchange,
            SafeSwapError::ExchangeInProgress
        );

        let config = Storage::load::<OrderConfig>()?;
        let holder_to_check = if a2b {
            config.holder_token_a
        } else {
            config.holder_token_b
        };

        let fungible_token_client = FungibleTokenClient::new(holder_to_check);
        let balance = fungible_token_client.holder.local.balance()?;
        ensure!(balance >= give_amount, SafeSwapError::InsufficientFunds);

        Storage::save(Some(OrderState {
            a2b,
            give_amount,
            want_amount,
        }))?;

        Ok(())
    }

    /// Gets the current order state
    ///
    /// Returns `Some(OrderState)` if an order is set, `None` if no order is active.
    ///
    /// # Errors
    ///
    /// Returns error if storage operations fail
    pub fn get_order() -> Result<Option<OrderState>> {
        Storage::load::<Option<OrderState>>()
    }

    /// Gets the holder component IDs for both token types
    ///
    /// Returns a tuple containing both holder component IDs (token_a, token_b).
    ///
    /// # Errors
    ///
    /// Returns error if storage operations fail
    pub fn get_holders() -> Result<(GvmComponentId, GvmComponentId)> {
        let config = Storage::load::<OrderConfig>()?;
        Ok((config.holder_token_a, config.holder_token_b))
    }

    /// Cancels the current order
    ///
    /// Clears the order state, setting it back to None. This can only be done
    /// when no exchange is in progress.
    ///
    /// # Errors
    ///
    /// Returns error if:
    /// - Exchange is in progress
    /// - Storage operations fail
    pub fn cancel_order() -> Result<()> {
        let exchange_state = Storage::load::<ExchangeState>()?;
        ensure!(
            !exchange_state.in_exchange,
            SafeSwapError::ExchangeInProgress
        );

        Storage::save(Option::<OrderState>::None)?;
        Ok(())
    }

    /// Sets the expected partner order component
    ///
    /// # Arguments
    ///
    /// * `partner_component` - The component ID of the expected partner order
    ///
    /// # Errors
    ///
    /// Returns error if:
    /// - Exchange is in progress
    /// - Storage operations fail
    pub fn set_expected_partner(partner_component: GvmComponentId) -> Result<()> {
        let mut exchange_state = Storage::load_guarded::<ExchangeState>()?;
        ensure!(
            !exchange_state.in_exchange,
            SafeSwapError::ExchangeInProgress
        );
        exchange_state.expected_partner_component = Some(partner_component);
        Ok(())
    }

    /// Gets the expected partner order component
    ///
    /// Returns `Some(GvmComponentId)` if an expected partner is set, `None` if no partner is expected.
    ///
    /// # Errors
    ///
    /// Returns error if storage operations fail
    pub fn get_expected_partner() -> Result<Option<GvmComponentId>> {
        let exchange_state = Storage::load::<ExchangeState>()?;
        Ok(exchange_state.expected_partner_component)
    }

    /// Initiates an exchange by taking an order from a partner
    ///
    /// Sets the component to exchange mode and sends a swap request to the partner.
    ///
    /// # Errors
    ///
    /// Returns error if:
    /// - No order is set
    /// - No expected partner is set
    /// - Exchange is already in progress
    /// - Storage operations fail
    pub async fn take_order() -> Result<()> {
        let mut exchange_state = Storage::load_guarded::<ExchangeState>()?;
        ensure!(
            !exchange_state.in_exchange,
            SafeSwapError::ExchangeInProgress
        );

        let order_state = Storage::load::<Option<OrderState>>()?;
        let order = order_state.ok_or(SafeSwapError::NoOrderSet)?;

        let partner_order_component = exchange_state
            .expected_partner_component
            .ok_or(SafeSwapError::InvalidSwapParameters)?;

        exchange_state.in_exchange = true;
        // Explicitly save the exchange state to ensure it's persisted before the remote call
        Storage::save(exchange_state.clone())?;

        let config = Storage::load::<OrderConfig>()?;
        let client = crate::safe_swap::SafeSwapClient::new(partner_order_component);

        // Send partner the holder where they should send their tokens to us
        // If we offer token A, we want token B, so send them our token B holder
        let our_receive_holder = if order.a2b {
            config.holder_token_b
        } else {
            config.holder_token_a
        };

        // Send swap request to partner with our order state and our holder where they'll send tokens
        let order_details = OrderState {
            a2b: order.a2b,
            give_amount: order.give_amount,
            want_amount: order.want_amount,
        };
        let result = client
            .order
            .remote
            .swap_request(order_details, our_receive_holder)
            .await;

        if let Err(e) = result {
            // Reset exchange state if swap request fails (e.g., orders don't match)
            exchange_state.in_exchange = false;
            exchange_state.expected_partner_component = None;
            return Err(e.into());
        }

        Ok(())
    }

    /// Handles a swap request from a partner (private)
    ///
    /// Validates that the caller matches the expected partner, that orders match
    /// and executes the swap. Also sends approval back to the sender.
    ///
    /// # Arguments
    ///
    /// * `partner_order` - The partner's order state
    /// * `partner_receive_holder` - The partner's token holder component ID where they will receive our tokens
    ///
    /// # Errors
    ///
    /// Returns error if:
    /// - No order is set
    /// - Caller doesn't match expected partner
    /// - Orders don't match
    /// - Exchange is already in progress
    /// - Transfer operations fail
    pub async fn swap_request(
        partner_order: OrderState,
        partner_receive_holder: GvmComponentId,
    ) -> Result<()> {
        let mut exchange_state = Storage::load_guarded::<ExchangeState>()?;
        ensure!(
            !exchange_state.in_exchange,
            SafeSwapError::ExchangeInProgress
        );

        let order_state = Storage::load::<Option<OrderState>>()?;
        let our_order = order_state.ok_or(SafeSwapError::NoOrderSet)?;

        // Get caller identity and validate it matches expected partner
        let caller = Component::current_operation_context();
        let caller_component_id = match caller.from {
            CallerIdentity::Component(id) => id,
            _ => {
                return Err(SafeSwapError::InvalidSwapParameters.into());
            }
        };

        let expected_partner = exchange_state
            .expected_partner_component
            .ok_or(SafeSwapError::InvalidSwapParameters)?;

        ensure!(
            caller_component_id == expected_partner,
            SafeSwapError::PartnerMismatch
        );

        // Validate orders match
        ensure!(
            partner_order.a2b != our_order.a2b,
            SafeSwapError::OrdersDoNotMatch
        );
        ensure!(
            partner_order.give_amount == our_order.want_amount,
            SafeSwapError::OrdersDoNotMatch
        );
        ensure!(
            partner_order.want_amount == our_order.give_amount,
            SafeSwapError::OrdersDoNotMatch
        );

        exchange_state.in_exchange = true;

        let config = Storage::load::<OrderConfig>()?;

        // Determine which of our token holders we send in approve_swap
        let our_receive_holder = if our_order.a2b {
            config.holder_token_b
        } else {
            config.holder_token_a
        };

        // Send approval to partner with the holder ID where they should send their tokens to us
        let partner_client = crate::safe_swap::SafeSwapClient::new(expected_partner);
        partner_client
            .order
            .remote
            .approve_swap(our_receive_holder)
            .spawn();

        // Transfer tokens to our partner at the token holder provided to us
        let our_send_holder = if our_order.a2b {
            config.holder_token_a
        } else {
            config.holder_token_b
        };

        let our_ft_client = FungibleTokenClient::new(our_send_holder);
        our_ft_client
            .holder
            .remote
            .transfer(our_order.give_amount, partner_receive_holder, false)
            .spawn();

        // Reset order state and exchange state
        Storage::save(Option::<OrderState>::None)?;
        let mut exchange_state = Storage::load_guarded::<ExchangeState>()?;
        exchange_state.in_exchange = false;
        exchange_state.expected_partner_component = None;

        Ok(())
    }

    /// Handles approval from partner and executes our side of the swap
    ///
    /// This is called by the partner after they've executed their transfer.
    /// We execute our transfer and reset the order state.
    ///
    /// # Arguments
    ///
    /// * `partner_token_holder` - The partner's token holder component ID where we should send our tokens
    ///
    /// # Errors
    ///
    /// Returns error if:
    /// - Exchange is not in progress
    /// - Transfer operations fail
    pub async fn approve_swap(partner_token_holder: GvmComponentId) -> Result<()> {
        let mut exchange_state = Storage::load_guarded::<ExchangeState>()?;
        ensure!(
            exchange_state.in_exchange,
            SafeSwapError::InvalidSwapParameters
        );

        let order_state = Storage::load::<Option<OrderState>>()?;
        let order = order_state.ok_or(SafeSwapError::NoOrderSet)?;

        let config = Storage::load::<OrderConfig>()?;

        // Execute transfer
        let our_holder = if order.a2b {
            config.holder_token_a
        } else {
            config.holder_token_b
        };

        let our_ft_client = FungibleTokenClient::new(our_holder);
        our_ft_client
            .holder
            .remote
            .transfer(order.give_amount, partner_token_holder, false)
            .spawn();

        // Reset order state and exchange state
        Storage::save(Option::<OrderState>::None)?;
        exchange_state.in_exchange = false;
        exchange_state.expected_partner_component = None;

        Ok(())
    }
}
