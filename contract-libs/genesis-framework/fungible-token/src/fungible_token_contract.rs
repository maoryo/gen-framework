//! # Fungible Token Contract
//!
//! A complete fungible token implementation for the Gen Virtual Machine (GVM).
//!
//! ## Architecture
//!
//! This contract uses Gen's component-based architecture with three distinct roles:
//!
//! | Component | Role | Installed On |
//! |-----------|------|--------------|
//! | **Root** | Global metadata, supply tracking, installation approval | Single entity (the "token contract") |
//! | **Issuer** | Minting new tokens | The only entity authorized to mint |
//! | **Holder** | Balance management, transfers, burning | Any entity holding tokens |
//!
//!
//! ## Key Design Decisions
//!
//! - **Async transfers**: Cross-entity transfers use `genie::spawn` with error callbacks
//! - **Optimistic debit**: Tokens are debited before transfer; refunded on failure
//! - **Single issuer**: Only one issuer component can be installed per token contract

use genie::contract;

/// Implementation of the fungible token contract.
#[contract]
pub mod fungible_token {
    // =========================================================================
    // ROOT COMPONENT
    // =========================================================================

    /// Root component: Global token state and installation management.
    ///
    /// The root component is the "brain" of the token - it:
    /// - Stores token metadata (name, symbol, decimals, etc.)
    /// - Tracks total supply and enforces maximum supply limits
    /// - Approves or rejects component installations (issuer, holder)
    /// - Coordinates minting operations initiated by the issuer
    ///
    /// There is exactly ONE root component per token, deployed on the "token contract" entity.
    pub mod root {
        use super::self_refs::Holder;
        use crate::fungible_token_errors::FungibleTokenError;
        use crate::fungible_token_events::{MintEvent, TokenDeployEvent};
        use crate::token_store::{Decimals, Uris};
        use alloc::{format, string::String};
        use genie::{
            AmountInSubunits, GvmComponentId, GvmError, Result, deploy, ensure,
            installation_request, private, view,
        };

        // Re-export Metadata so it's accessible as super::root::Metadata in install functions
        pub use crate::token_store::Metadata;

        // ---------------------------------------------------------------------
        // Constants
        // ---------------------------------------------------------------------

        /// Default maximum supply when none is specified (effectively unlimited).
        const DEFAULT_MAX_SUPPLY: AmountInSubunits = AmountInSubunits::new(u128::MAX);

        // ---------------------------------------------------------------------
        // Component Struct
        // ---------------------------------------------------------------------

        /// The root component implementation.
        ///
        /// Fields are automatically loaded from storage before method execution
        /// and saved after mutable method execution completes.
        pub struct FungibleTokenRoot {
            /// Token metadata (name, symbol, decimals, supply info).
            metadata: Metadata,
            /// Tracks whether an issuer has been installed.
            issuer_installed: bool,
        }

        // ---------------------------------------------------------------------
        // Lifecycle Methods
        // ---------------------------------------------------------------------

        impl FungibleTokenRoot {
            /// Deploys a new fungible token contract with the specified configuration.
            ///
            /// This is the entry point for creating a new token. Called once when the
            /// root component is first installed.
            ///
            /// # Arguments
            ///
            /// * `name` - Human-readable token name (e.g., "Gen Token")
            /// * `symbol` - Short ticker symbol (e.g., "GEN")
            /// * `decimals` - Number of decimal places (e.g., 9 for nano-units)
            /// * `uris` - Optional icon and website URIs
            /// * `max_supply` - Maximum mint-able supply (None = max u128)
            /// * `issuer` - Pre-authorized issuer component (None = deployer becomes the authorized issuer)
            /// Returns Self with initialized fields. The entry point wrapper automatically
            /// saves all fields to storage after successful deployment.
            #[deploy]
            pub async fn deploy(
                name: String,
                symbol: String,
                decimals: Decimals,
                uris: Uris,
                max_supply: Option<AmountInSubunits>,
                issuer: Option<GvmComponentId>,
            ) -> Result<Self> {
                let effective_max_supply = max_supply.unwrap_or(DEFAULT_MAX_SUPPLY);

                let context = Self::context();
                TokenDeployEvent {
                    contract_id: *context.to.header().contract(),
                    name: name.clone(),
                    symbol: symbol.clone(),
                    decimals: decimals.value(),
                    max_supply: effective_max_supply,
                }
                .emit();

                let metadata =
                    Metadata::new(name, symbol, decimals, uris, effective_max_supply, issuer);

                Ok(Self {
                    metadata,
                    issuer_installed: false,
                })
            }

            /// Called when a component requests installation. Validates and approves the request.
            ///
            /// The macro automatically extracts `FungibleTokenComponents` as the component type
            /// (from the first parameter after &mut self) and `Metadata` as the return type
            /// (from the return type Result<Metadata>), and wires the installation_request entry point.
            ///
            /// - **Issuer**: Only one issuer allowed; caller must match pre-configured issuer if set
            /// - **Holder**: Always approved; receives current metadata
            #[installation_request]
            pub async fn installation_request(
                &mut self,
                component_type: FungibleTokenComponents,
            ) -> Result<()> {
                match component_type {
                    FungibleTokenComponents::Issuer => self.handle_issuer_installation(),
                    FungibleTokenComponents::Holder => {
                        self.handle_holder_installation();
                        Ok(())
                    }
                }
            }

            // -----------------------------------------------------------------
            // Installation Handlers (Private Helpers)
            // -----------------------------------------------------------------

            /// Validates and processes issuer component installation.
            ///
            /// Enforces single-issuer constraint and caller authorization.
            fn handle_issuer_installation(&mut self) -> Result<()> {
                ensure!(
                    !self.issuer_installed,
                    FungibleTokenError::IssuerAlreadyInstalled
                );

                let context = Self::context();

                // Verify the caller is the authorized issuer.
                // If no issuer was specified at deploy time, the deployer is used.
                ensure!(
                    context.from == self.metadata.issuer,
                    FungibleTokenError::CallerIsNotTheIssuer {
                        caller: context.from,
                        issuer: self.metadata.issuer,
                    }
                );

                self.issuer_installed = true;

                Ok(())
            }

            /// Processes holder component installation (always approved).
            fn handle_holder_installation(&self) {}
        }

        // ---------------------------------------------------------------------
        // Query Methods (Read-Only)
        // ---------------------------------------------------------------------

        impl FungibleTokenRoot {
            /// Returns the complete token metadata.
            #[view]
            pub fn get_metadata(&self) -> Result<Metadata> {
                Ok(self.metadata.clone())
            }

            /// Returns the current circulating supply.
            #[view]
            pub fn get_current_supply(&self) -> Result<AmountInSubunits> {
                Ok(self.metadata.current_supply)
            }

            /// Returns whether minting is enabled.
            #[view]
            pub fn is_minting_enabled(&self) -> Result<bool> {
                Ok(self.metadata.mint_capability)
            }
        }

        // ---------------------------------------------------------------------
        // Internal Root Methods (Cross-Component Coordination)
        // ---------------------------------------------------------------------

        impl FungibleTokenRoot {
            /// Updates the supply after tokens are burned.
            ///
            /// Called by holder components when they burn tokens. Decrements the
            /// global supply counter.
            ///
            /// # Arguments
            ///
            /// * `amount` - The amount of tokens that were burned
            #[private]
            pub fn update_supply_after_burn(&mut self, amount: AmountInSubunits) -> Result<()> {
                let current = self.metadata.current_supply;

                self.metadata.current_supply = current
                    .checked_sub(amount)
                    .ok_or(FungibleTokenError::IntegerArithmeticUnderflow { current, amount })?;

                Ok(())
            }

            /// Mints new tokens to a destination holder.
            ///
            /// Called by the issuer component. Validates supply constraints,
            /// optimistically increments supply, and awaits confirmation from
            /// the destination holder. On failure, reverts the supply increment
            /// and propagates the error back to the caller.
            ///
            /// # Arguments
            ///
            /// * `amount` - The amount of tokens to mint
            /// * `destination` - The holder component to receive the tokens
            #[private]
            pub async fn root_mint(
                &mut self,
                amount: AmountInSubunits,
                destination: Holder,
            ) -> Result<()> {
                // Validate minting is enabled
                ensure!(
                    self.metadata.mint_capability,
                    FungibleTokenError::MintingDisabled
                );

                // Validate supply limits
                let current = self.metadata.current_supply;
                let new_supply = current
                    .checked_add(amount)
                    .ok_or(FungibleTokenError::IntegerArithmeticOverflow { current, amount })?;

                ensure!(
                    new_supply <= self.metadata.maximum_supply,
                    FungibleTokenError::MaximumSupplyExceeded {
                        attempted: new_supply,
                        maximum: self.metadata.maximum_supply
                    }
                );

                // Update supply
                self.metadata.current_supply = new_supply;

                let result = destination
                    .remote
                    .receive(amount)
                    .with_entity_auto_creation()
                    .await;
                if let Err(e) = result {
                    return self.handle_mint_receive_failure(e, amount);
                }

                MintEvent {
                    amount,
                    destination: *destination,
                    new_total_supply: new_supply,
                }
                .emit();

                Ok(())
            }

            /// Permanently disables minting for this token.
            ///
            /// Once disabled, minting cannot be re-enabled. This is a one-way operation
            /// that makes the token supply permanently capped at its current level.
            ///
            /// Called by the owner of the issuer component.
            ///
            /// # Errors
            ///
            /// Returns `MintingDisabled` if minting is already disabled.
            #[private]
            pub fn disable_minting(&mut self) -> Result<()> {
                ensure!(
                    self.metadata.mint_capability,
                    FungibleTokenError::MintingDisabled
                );
                self.metadata.mint_capability = false;
                Ok(())
            }

            /// Handles failed mint receive by reverting the supply increment.
            ///
            /// Always returns an error to ensure the failure propagates to the issuer.
            ///
            /// # Arguments
            ///
            /// * `delivery_error` - The error that caused the receive to fail
            /// * `amount` - The amount that was originally minted
            ///
            /// # Returns
            ///
            /// Always returns `Err` - either the original `delivery_error` (if revert succeeded)
            /// or a `MintFailedWithSupplyRevertError` (if revert also failed).
            fn handle_mint_receive_failure(
                &mut self,
                delivery_error: GvmError,
                amount: AmountInSubunits,
            ) -> Result<()> {
                let current = self.metadata.current_supply;
                if let Some(reverted_supply) = current.checked_sub(amount) {
                    self.metadata.current_supply = reverted_supply;
                    Err(delivery_error.into())
                } else {
                    // Should never happen.
                    Err(FungibleTokenError::MintFailedWithSupplyRevertError {
                        delivery_error: format!("{delivery_error:?}"),
                        revert_error: format!(
                            "Underflow: current supply {current:?} < amount {amount:?}"
                        ),
                    }
                    .into())
                }
            }
        }
    }

    // =========================================================================
    // ISSUER COMPONENT
    // =========================================================================

    /// Issuer component: Token minting authority.
    ///
    /// The issuer is the only component authorized to create new tokens. It:
    /// - Receives mint requests from its owner
    /// - Delegates actual minting to the root component
    ///
    /// Only ONE issuer can be installed per token contract.
    pub mod issuer {
        use super::self_refs::Holder;
        use crate::fungible_token_errors::FungibleTokenError;
        use crate::fungible_token_events::IssuerInstalledEvent;
        use genie::{AmountInSubunits, Result, ensure, install, owner};

        // ---------------------------------------------------------------------
        // Component Struct
        // ---------------------------------------------------------------------

        /// The issuer component implementation.
        pub struct FungibleTokenIssuer;

        // ---------------------------------------------------------------------
        // Lifecycle Methods
        // ---------------------------------------------------------------------

        impl FungibleTokenIssuer {
            /// Installs the issuer component.
            ///
            /// No additional initialization is needed - the issuer is stateless
            /// and delegates all operations to the root component.
            #[install]
            pub async fn install() -> Result<Self> {
                IssuerInstalledEvent {
                    issuer: Self::context().to,
                }
                .emit();

                Ok(Self)
            }
        }

        // ---------------------------------------------------------------------
        // Owner Methods (Restricted to Component Owner)
        // ---------------------------------------------------------------------

        impl FungibleTokenIssuer {
            /// Mints new tokens to a destination holder.
            ///
            /// Only the owner of this issuer component can call this method.
            /// The actual minting is performed by the root component.
            ///
            /// # Arguments
            ///
            /// * `destination` - The holder component to receive the minted tokens
            /// * `amount` - The amount of tokens to mint
            #[owner]
            pub async fn mint(&self, destination: Holder, amount: AmountInSubunits) -> Result<()> {
                ensure!(
                    amount > 0,
                    FungibleTokenError::AmountMustBeGreaterThanZero { amount }
                );
                Self::root_client()
                    .remote
                    .root_mint(amount, destination)
                    .await?;

                Ok(())
            }

            /// Permanently disables minting for this token.
            ///
            /// Only the owner of this issuer component can call this method.
            /// Once disabled, minting cannot be re-enabled and no new tokens
            /// can ever be created.
            ///
            /// # Errors
            ///
            /// Returns `MintingDisabled` if minting is already disabled.
            #[owner]
            pub async fn disable_minting(&mut self) -> Result<()> {
                // disable minting on the root component
                Self::root_client().remote.disable_minting().await?;
                Ok(())
            }
        }
    }

    // =========================================================================
    // HOLDER COMPONENT
    // =========================================================================

    /// Holder component: Individual token balance management.
    ///
    /// Each entity that holds tokens has a holder component installed. It:
    /// - Maintains the entity's token balance
    /// - Handles incoming and outgoing transfers
    /// - Supports burning tokens
    ///
    /// Any number of holders can be installed (one per entity).
    pub mod holder {
        use super::self_refs::Holder;
        use crate::fungible_token_errors::FungibleTokenError;
        use crate::fungible_token_events::{
            BurnedEvent, HolderInstalledEvent, ReceivedEvent, TransferCompletedEvent,
            TransferInitiatedEvent,
        };
        use crate::token_store::Metadata;
        use crate::token_store::TokenStore;
        use alloc::format;
        use genie::prelude::Component;
        use genie::{
            AmountInSubunits, CallerIdentity, GvmError, GvmResult, Result, ensure, install, owner,
            private, view,
        };

        // ---------------------------------------------------------------------
        // Component Struct
        // ---------------------------------------------------------------------

        /// The holder component implementation.
        ///
        /// Fields are automatically loaded from storage before method execution
        /// and saved after mutable method execution completes.
        pub struct FungibleTokenHolder {
            /// Tracks the holder's token balance.
            token_store: TokenStore,
        }

        // ---------------------------------------------------------------------
        // Lifecycle Methods
        // ---------------------------------------------------------------------

        impl FungibleTokenHolder {
            /// Installs the holder component with zero initial balance.
            ///
            /// Returns Self with initialized fields. The entry point wrapper automatically
            /// saves all fields to storage after successful installation.
            #[install]
            pub async fn install() -> Result<Self> {
                HolderInstalledEvent {
                    holder: Self::context().to,
                }
                .emit();

                Ok(Self {
                    token_store: TokenStore::new(),
                })
            }
        }

        // ---------------------------------------------------------------------
        // Query Methods (Read-Only, Public)
        // ---------------------------------------------------------------------

        impl FungibleTokenHolder {
            /// Returns the current token balance of this holder.
            #[view]
            pub fn balance(&self) -> Result<AmountInSubunits> {
                Ok(self.token_store.balance())
            }

            /// Returns the token metadata by querying the root component.
            #[view]
            pub async fn get_metadata(&self) -> Result<Metadata> {
                Ok(Self::root_client().remote.get_metadata().await?)
            }
        }

        // ---------------------------------------------------------------------
        // Owner Methods (Restricted to Component Owner)
        // ---------------------------------------------------------------------

        impl FungibleTokenHolder {
            /// Burns tokens, permanently removing them from circulation.
            ///
            /// Notifies the root component to update the total supply.
            ///
            /// # Arguments
            ///
            /// * `amount` - The amount of tokens to burn (must be > 0)
            #[owner]
            pub fn burn(&mut self, amount: AmountInSubunits) -> Result<()> {
                // Debit from local balance
                self.token_store.debit(amount)?;

                let new_balance = self.token_store.balance();

                BurnedEvent {
                    amount_burned: amount,
                    holder: Self::context().to,
                    new_balance,
                }
                .emit();

                let burn_future = Self::root_client().remote.update_supply_after_burn(amount);
                genie::spawn(burn_future)
                    .on_error(Self::callbacks().handle_burn_supply_update_failure);

                Ok(())
            }

            /// Transfers tokens to another holder on the SAME entity (synchronous).
            ///
            /// Use this for transfers within the same entity for better performance.
            ///
            /// # Arguments
            ///
            /// * `amount` - The amount of tokens to transfer (must be > 0)
            /// * `send_to` - The recipient holder component
            #[owner]
            pub fn transfer_same_entity(
                &mut self,
                amount: AmountInSubunits,
                destination: Holder,
            ) -> Result<()> {
                let from = Self::context().to;

                self.token_store.debit(amount)?;

                TransferInitiatedEvent {
                    amount,
                    from,
                    to: *destination,
                }
                .emit();

                let result = destination.local.receive(amount);
                if let Err(e) = result {
                    return self.handle_receive_failure(e, amount);
                }

                TransferCompletedEvent {
                    amount,
                    from,
                    to: *destination,
                }
                .emit();

                Ok(())
            }

            /// Transfers tokens to another holder without waiting for confirmation.
            ///
            /// This is a fire-and-forget transfer that allows same-entity callers
            /// to enqueue multiple transfers in the current activation.
            ///
            /// Unlike `transfer_with_confirmation()`, this method does not use
            /// `.with_entity_auto_creation()` on the spawned call. If the destination
            /// entity is undefined, the error callback creates it inline and retries
            /// the transfer once.
            ///
            /// # Arguments
            ///
            /// * `amount` - The amount of tokens to transfer (must be > 0)
            /// * `destination` - The recipient holder component
            #[owner]
            pub fn transfer(
                &mut self,
                amount: AmountInSubunits,
                destination: Holder,
            ) -> Result<()> {
                self.token_store.debit(amount)?;

                TransferInitiatedEvent {
                    amount,
                    from: Self::context().to,
                    to: *destination,
                }
                .emit();

                genie::spawn(destination.remote.receive(amount))
                    .on_error(Self::callbacks().handle_receive_failure_retry_callback);

                Ok(())
            }

            /// Transfers tokens to another holder and waits for confirmation.
            ///
            /// This method uses optimistic debit: tokens are deducted immediately,
            /// and refunded if the transfer fails.
            ///
            /// # Arguments
            ///
            /// * `amount` - The amount of tokens to transfer (must be > 0)
            /// * `destination` - The recipient holder component
            #[owner]
            pub async fn transfer_with_confirmation(
                &mut self,
                amount: AmountInSubunits,
                destination: Holder,
            ) -> Result<()> {
                self.token_store.debit(amount)?;

                TransferInitiatedEvent {
                    amount,
                    from: Self::context().to,
                    to: *destination,
                }
                .emit();

                if let Err(delivery_error) = destination
                    .remote
                    .receive(amount)
                    .with_entity_auto_creation()
                    .await
                {
                    return self.handle_receive_failure(delivery_error, amount);
                }

                TransferCompletedEvent {
                    amount,
                    from: Self::context().to,
                    to: *destination,
                }
                .emit();

                Ok(())
            }
        }

        // ---------------------------------------------------------------------
        // Internal Contract Methods (Cross-Component Coordination, Callbacks)
        // ---------------------------------------------------------------------

        impl FungibleTokenHolder {
            /// Credits tokens to this holder's balance.
            ///
            /// Called by the root (during minting) or other holders (during transfers).
            ///
            /// # Arguments
            ///
            /// * `amount` - The amount of tokens to credit
            #[private]
            pub fn receive(&mut self, amount: AmountInSubunits) -> Result<()> {
                self.token_store.credit(amount)?;

                let context = Self::context();
                ReceivedEvent {
                    amount_received: amount,
                    new_balance: self.token_store.balance(),
                    from: context.from,
                    to: context.to,
                }
                .emit();

                Ok(())
            }

            /// Handles failed remote transfers by refunding the debited amount.
            ///
            /// This is registered as an error callback for fire-and-forget transfers.
            /// When a `receive` call fails on the destination, this method is invoked
            /// to credit the tokens back to the sender.
            ///
            /// # Arguments
            ///
            /// * `delivery_error` - The error that caused the transfer to fail
            /// * `amount` - The amount that was originally debited
            ///
            /// # Returns
            ///
            /// Always returns `Err` - either the original `delivery_error` (if refund succeeded)
            /// or a `TransferFailedWithRefundError` (if refund also failed).
            #[private]
            pub fn handle_receive_failure(
                &mut self,
                delivery_error: GvmError,
                amount: AmountInSubunits,
            ) -> Result<()> {
                if let Err(refund_error) = self.token_store.credit(amount) {
                    return Err(FungibleTokenError::TransferFailedWithRefundError {
                        delivery_error: format!("{delivery_error:?}"),
                        refund_error: format!("{refund_error:?}"),
                    }
                    .into());
                }

                Err(delivery_error.into())
            }

            /// Handles fire-and-forget transfer retry callbacks.
            ///
            /// This is the first error callback for fire-and-forget transfers.
            /// For `UndefinedEntity`, it creates the missing entity inline and then
            /// re-spawns the original destination holder call. All other errors,
            /// recovery validation failures, and entity-creation failures fall back
            /// to `handle_receive_failure`, which refunds the debited amount.
            #[private]
            pub async fn handle_receive_failure_retry_callback(
                &mut self,
                delivery_error: GvmError,
                amount: AmountInSubunits,
            ) -> Result<()> {
                let destination =
                    match Self::recover_retry_callback_destination(delivery_error).await {
                        Ok(destination) => destination,
                        Err(recovery_error) => {
                            return self.handle_receive_failure(recovery_error, amount);
                        }
                    };

                genie::spawn(destination.remote.receive(amount))
                    .on_error(Self::callbacks().handle_receive_failure);
                Ok(())
            }

            async fn recover_retry_callback_destination(
                delivery_error: GvmError,
            ) -> GvmResult<Holder> {
                let maybe_destination = Self::undefined_entity_destination_holder(&delivery_error)
                    .map_err(GvmError::from)?;
                let Some(destination) = maybe_destination else {
                    return Err(delivery_error);
                };

                Component::create_undefined_entity_if_needed(
                    delivery_error,
                    *destination.component_entity_id(),
                )
                .await?;
                Ok(destination)
            }

            /// Resolves the failed spawned transfer target from the callback origin.
            ///
            /// Spawn error callbacks preserve the failed destination component as the
            /// callback caller, so we recover the exact `Holder` from `from`.
            fn callback_destination_holder() -> Result<Holder> {
                let callback_from = Component::current_operation_context().from;
                let CallerIdentity::Component(destination_component_id) = callback_from else {
                    return Err(FungibleTokenError::CallerMustBeComponent {
                        caller: callback_from,
                    }
                    .into());
                };
                Ok(Holder::new(destination_component_id)?)
            }

            /// Returns the failed destination holder for `UndefinedEntity` spawn errors.
            ///
            /// The callback origin and the `UndefinedEntity` payload must point at the
            /// same entity. This guards against retrying a transfer against a component
            /// unrelated to the failure we are recovering from.
            fn undefined_entity_destination_holder(
                delivery_error: &GvmError,
            ) -> Result<Option<Holder>> {
                let Some(error_entity_id) = Component::undefined_entity_id(delivery_error) else {
                    return Ok(None);
                };
                let destination = Self::callback_destination_holder()?;
                let callback_entity_id = *destination.component_entity_id();
                ensure!(
                    callback_entity_id == error_entity_id,
                    FungibleTokenError::UndefinedEntityDidNotMatchCallbackTarget {
                        error_entity_id,
                        callback_entity_id,
                    }
                );
                Ok(Some(destination))
            }

            /// Handles failed burn supply updates by refunding the debited amount.
            ///
            /// This is registered as an error callback for fire-and-forget burn operations.
            /// When `update_supply_after_burn` fails on the root, this method is invoked
            /// to credit the tokens back to the holder.
            ///
            /// # Arguments
            ///
            /// * `delivery_error` - The error that caused the supply update to fail
            /// * `amount` - The amount that was originally debited for burning
            #[private]
            pub fn handle_burn_supply_update_failure(
                &mut self,
                delivery_error: GvmError,
                amount: AmountInSubunits,
            ) -> Result<()> {
                if let Err(refund_error) = self.token_store.credit(amount) {
                    return Err(FungibleTokenError::BurnFailedWithRefundError {
                        delivery_error: format!("{delivery_error:?}"),
                        refund_error: format!("{refund_error:?}"),
                    }
                    .into());
                }

                Ok(())
            }
        }
    }
}
