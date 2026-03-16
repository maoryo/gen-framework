use genie::contract;

/// Implementation of the CLOB system contract
///
/// Provides order book functionality with order matching, balance management,
/// and secure trading operations.
#[contract]
pub mod clob_system {
    pub mod root {
        use borsh::{BorshDeserialize, BorshSerialize};
        use genie::{GvmContract, Result, deploy, installation_request, view};

        /// Configuration data returned to components during installation
        #[derive(Clone, Debug, BorshSerialize, BorshDeserialize)]
        pub struct ClobSystemConfig {
            /// The fungible token contract ID for installing locked assets holder in accounts
            pub fungible_token_contract: GvmContract,
        }

        /// CLOB system root implementation
        #[derive(Debug, Clone, BorshSerialize, BorshDeserialize)]
        pub struct ClobSystemRoot {
            /// The fungible token contract ID for installing locked assets holder in accounts
            fungible_token_contract: GvmContract,
        }

        impl ClobSystemRoot {
            /// Deploys a new CLOB system
            ///
            /// # Arguments
            ///
            /// * `fungible_token_contract` - The fungible token contract to use for locked assets holders
            ///
            /// # Errors
            ///
            /// Returns error if storage operations fail
            #[deploy]
            pub async fn deploy(fungible_token_contract: GvmContract) -> Result<Self> {
                Ok(Self {
                    fungible_token_contract,
                })
            }

            /// Called when a component requests installation. Validates and approves the request.
            ///
            /// The macro automatically extracts `ClobSystemComponents` as the component type
            /// (from the first parameter after &mut self) and `ClobSystemConfig` as the return type
            /// (from the return type Result<ClobSystemConfig>), and wires the installation_request entry point.
            #[installation_request]
            pub async fn installation_request(
                &mut self,
                _component_type: ClobSystemComponents,
            ) -> Result<ClobSystemConfig> {
                Ok(ClobSystemConfig {
                    fungible_token_contract: self.fungible_token_contract,
                })
            }

            // installation of the book must happen before any user do it, must be installed during the deployment, users need to know where the book is
            // put the address of the book in the config?
            /// Gets the CLOB system configuration
            ///
            /// # Errors
            ///
            /// Returns error if storage operations fail
            #[view]
            pub fn get_config(&self) -> Result<ClobSystemConfig> {
                Ok(ClobSystemConfig {
                    fungible_token_contract: self.fungible_token_contract,
                })
            }
        }
    }

    /// Order book component implementation
    pub mod book {
        use crate::order_book_impl::{Order, OrderBook};
        use crate::order_types::OrderRequest;
        use crate::order_types::OrderType;
        use borsh::{BorshDeserialize, BorshSerialize};
        use genie::{GvmContract, Result, install, owner, private, view};

        /// Order book component struct with self-storage fields
        #[derive(Debug, Clone, BorshSerialize, BorshDeserialize)]
        pub struct ClobBook {
            /// The CLOB system configuration from the root
            config: ClobSystemConfig,
            /// Base asset contract - None until assets are set
            base_asset: Option<GvmContract>,
            /// Quote asset contract - None until assets are set
            quote_asset: Option<GvmContract>,
            /// The order book - None until assets are set
            order_book: Option<OrderBook>,
        }

        impl ClobBook {
            /// # Arguments
            ///
            /// * `config` - The CLOB system configuration returned from the root
            ///
            /// # Errors
            ///
            /// Returns error if installation fails
            #[install]
            pub async fn install(config: ClobSystemConfig) -> Result<Self> {
                Ok(Self {
                    config,
                    base_asset: None,
                    quote_asset: None,
                    order_book: None,
                })
            }

            /// # Arguments
            ///
            /// * `base_asset` - The base asset contract
            /// * `quote_asset` - The quote asset contract
            ///
            /// # Errors
            ///
            /// Returns error if assets are already set or storage operations fail
            #[owner]
            pub fn set_base_quote_assets(
                &mut self,
                base_asset: GvmContract,
                quote_asset: GvmContract,
            ) -> Result<()> {
                use crate::error_utils;

                // Check if assets are already set
                if self.base_asset.is_some() {
                    return Err(error_utils::assets_already_set_error().into());
                }

                // Initialize order book
                let order_book = OrderBook::new(base_asset, quote_asset);

                // Store book-specific configuration
                self.base_asset = Some(base_asset);
                self.quote_asset = Some(quote_asset);
                self.order_book = Some(order_book);

                Ok(())
            }

            /// Get book state for debugging/testing - returns (num_bids, num_asks)
            #[view]
            pub fn get_book_state(&self) -> Result<(u64, u64)> {
                use crate::error_utils;

                let order_book = self
                    .order_book
                    .as_ref()
                    .ok_or_else(error_utils::book_not_initialized_error)?;
                let num_bids = order_book.get_bids().len() as u64;
                let num_asks = order_book.get_asks().len() as u64;
                Ok((num_bids, num_asks))
            }
            /// # Arguments
            ///
            /// * `order_request_bytes` - Borsh-serialized OrderRequest
            ///
            /// # Errors
            ///
            /// Returns error if deserialization or storage operations fail
            #[private]
            pub async fn receive_order(&mut self, order_request: OrderRequest) -> Result<()> {
                use crate::{book_notification_utils, error_utils};

                let order_book = self
                    .order_book
                    .as_mut()
                    .ok_or_else(error_utils::book_not_initialized_error)?;
                let order = Order::from_request(order_request.clone());

                // Handle cancel orders using utility function
                if order.order_type == OrderType::CANCEL {
                    return book_notification_utils::handle_cancel_order(order_book, &order).await;
                }

                // Get base and quote assets for notifications
                let base_asset = self
                    .base_asset
                    .ok_or_else(|| error_utils::asset_not_set_error("Base"))?;
                let quote_asset = self
                    .quote_asset
                    .ok_or_else(|| error_utils::asset_not_set_error("Quote"))?;

                // For non-cancel orders: try matching first, then add unmatched portion to book
                let (market_matches, limit_match_result) = order_book.insert(order);

                // Send notifications for market matches
                // If notifications fail, we can't easily restore market order state
                book_notification_utils::send_market_match_notifications(
                    &market_matches,
                    base_asset,
                    quote_asset,
                )
                .await?;

                // Send notifications for limit matches
                // If notifications fail, restore removed orders to the book
                if let Err(e) = book_notification_utils::send_limit_match_notifications(
                    &limit_match_result.matches,
                    base_asset,
                    quote_asset,
                )
                .await
                {
                    // Compensation: restore removed orders to the book
                    for removed_order in limit_match_result.removed_orders {
                        order_book.restore_order(removed_order);
                    }
                    return Err(e);
                }

                Ok(())
            }
        }
    }

    /// CLOB account component implementation
    pub mod account {
        use crate::account_orders::AccountOrders;
        use crate::order_types::BookNotification;
        use crate::order_types::EnhancedOrderType;
        use crate::order_types::OrderId;
        use crate::order_types::OrderRequest;
        use crate::order_types::Side;
        use borsh::{BorshDeserialize, BorshSerialize};
        use fungible_token::FungibleTokenClient;
        use fungible_token::fungible_token_contract::instance::gen_token as ft_gen_token;
        use genie::prelude::Component;
        use genie::{
            AmountInSubunits, CallerIdentity, GvmComponentId, GvmContract, Result, install, owner,
            private, view,
        };

        /// CLOB account component struct with self-storage fields
        #[derive(Debug, Clone, BorshSerialize, BorshDeserialize)]
        pub struct ClobAccount {
            /// The CLOB system configuration from the root
            config: ClobSystemConfig,
            /// Base locked assets holder component ID
            base_locked_assets_holder: Option<GvmComponentId>,
            /// Quote locked assets holder component ID
            quote_locked_assets_holder: Option<GvmComponentId>,
            /// Balance Manager ID (owner of this CLOB account)
            balance_manager_id: Option<GvmComponentId>,
            /// Balance Manager's base token holder component ID
            balance_manager_base_token_holder: Option<GvmComponentId>,
            /// Balance Manager's quote token holder component ID
            balance_manager_quote_token_holder: Option<GvmComponentId>,
            /// Account orders tracking
            account_orders: AccountOrders,
            /// Base asset contract for asset type comparison
            base_asset: Option<GvmContract>,
            /// Quote asset contract for asset type comparison
            quote_asset: Option<GvmContract>,
        }

        impl ClobAccount {
            /// # Arguments
            ///
            /// * `config` - The CLOB system configuration returned from the root
            ///
            /// # Errors
            ///
            /// Returns error if installation fails
            #[install]
            pub async fn install(config: ClobSystemConfig) -> Result<Self> {
                // Install fungible token holders for locked assets (base and quote)
                let caller = Component::current_operation_context();
                let account_entity = *caller.to.component_entity_id();

                let base_locked_assets_holder_id = FungibleTokenClient::installer()
                    .holder
                    .install_with_options(config.fungible_token_contract, account_entity, caller.to)
                    .await?;

                let quote_locked_assets_holder_id = FungibleTokenClient::installer()
                    .holder
                    .install_with_options(config.fungible_token_contract, account_entity, caller.to)
                    .await?;

                // Use the component owner as the durable balance manager identity.
                // Install caller visibility now reflects the original initiator, so this
                // must not depend on `from` being an intermediate component.
                let balance_manager_id = Component::get_owner()
                    .and_then(|owner| match owner {
                        CallerIdentity::Component(component_id) => Some(component_id),
                        CallerIdentity::Signer(_) => None,
                    })
                    .ok_or(crate::ClobSystemError::AccountOwnerMustBeComponent)?;

                Ok(Self {
                    config,
                    base_locked_assets_holder: Some(
                        base_locked_assets_holder_id.installed_component,
                    ),
                    quote_locked_assets_holder: Some(
                        quote_locked_assets_holder_id.installed_component,
                    ),
                    balance_manager_id: Some(balance_manager_id),
                    balance_manager_base_token_holder: None,
                    balance_manager_quote_token_holder: None,
                    account_orders: AccountOrders::new(),
                    base_asset: None,
                    quote_asset: None,
                })
            }

            /// Gets the fungible token contract from CLOB config
            ///
            /// # Errors
            ///
            /// Returns error if storage operations fail
            #[view]
            pub fn get_fungible_token_contract(&self) -> Result<GvmContract> {
                Ok(self.config.fungible_token_contract)
            }

            /// Get count of orders tracked by this account
            #[view]
            pub fn get_account_orders_count(&self) -> Result<u64> {
                Ok(self.account_orders.get_orders().len() as u64)
            }

            /// # Arguments
            ///
            /// * `book_component` - The book component to send the order to
            /// * `order_request_bytes` - Borsh-serialized OrderRequest
            ///
            /// # Errors
            ///
            /// Returns error if the order cannot be sent
            #[owner]
            pub async fn send_order(
                &mut self,
                book_component: GvmComponentId,
                order_request: OrderRequest,
            ) -> Result<()> {
                // Use the generated client to call the book's receive_order method
                let client = crate::clob_system::ClobSystemClient::new(book_component);
                client
                    .book
                    .remote
                    .receive_order(order_request.clone())
                    .await?;

                // Add order to account's order tracking data structure
                // Cancel orders are not tracked as they are just instructions, not active orders
                if order_request.order_type != EnhancedOrderType::Cancel {
                    self.account_orders.add_order(order_request);
                }

                Ok(())
            }

            /// # Arguments
            ///
            /// * `notification_bytes` - Borsh-serialized BookNotification
            /// * `order_id_bytes` - Borsh-serialized OrderId
            ///
            /// # Errors
            ///
            /// Returns error if processing the notification fails
            #[private]
            pub async fn receive_notification(
                &mut self,
                notification: BookNotification,
                order_id: OrderId,
            ) -> Result<()> {
                use crate::account_notification_utils;

                // Handle cancel succeeded notification using utility function
                if notification == BookNotification::CancelSucceeded {
                    // Get base_asset and quote_asset for processing
                    let base_asset = self
                        .base_asset
                        .ok_or_else(|| crate::error_utils::asset_not_set_error("Base"))?;
                    let quote_asset = self
                        .quote_asset
                        .ok_or_else(|| crate::error_utils::asset_not_set_error("Quote"))?;

                    let cancel_result = account_notification_utils::process_cancel_succeeded(
                        &self.account_orders,
                        order_id,
                        self.balance_manager_base_token_holder,
                        self.balance_manager_quote_token_holder,
                        base_asset,
                        quote_asset,
                    )?;

                    // Transfer locked assets back before removing the order
                    // Only remove order after successful transfer to avoid orphaned locked assets
                    if let Some(token_holder) = cancel_result.target_token_holder {
                        let transfer_amount =
                            AmountInSubunits::from(cancel_result.unlock_amount as u128);
                        // Use side-based holder selection for cancel unlocks as well
                        self.transfer_locked_assets_by_side(
                            cancel_result.side,
                            transfer_amount,
                            token_holder,
                        )
                        .await?;
                    }

                    // Only remove order after successful asset transfer
                    self.account_orders.remove_order(order_id);
                }

                // Handle OrderMatched notification using utility function
                // Returns error if token holder is not properly set (would cause silent asset loss)
                if let Some(match_result) =
                    account_notification_utils::process_order_matched(&notification)?
                {
                    // Use side-based holder selection to correctly handle cases where base and quote assets are the same
                    // Return error to avoid leaving assets in inconsistent state
                    self.transfer_locked_assets_by_side(
                        match_result.side,
                        match_result.transfer_amount,
                        match_result.target_token_holder,
                    )
                    .await?;
                }

                Ok(())
            }

            /// # Errors
            ///
            /// Returns error if the base locked assets holder is not installed
            #[view]
            pub fn get_base_locked_assets_holder(&self) -> Result<GvmComponentId> {
                use crate::error_utils;
                Ok(self
                    .base_locked_assets_holder
                    .ok_or_else(|| error_utils::holder_not_installed_error("Base locked assets"))?)
            }

            /// # Errors
            ///
            /// Returns error if the quote locked assets holder is not installed
            #[view]
            pub fn get_quote_locked_assets_holder(&self) -> Result<GvmComponentId> {
                use crate::error_utils;
                Ok(self.quote_locked_assets_holder.ok_or_else(|| {
                    error_utils::holder_not_installed_error("Quote locked assets")
                })?)
            }

            /// Sets the Balance Manager's token holder IDs in the CLOB account config
            ///
            /// # Arguments
            ///
            /// * `base_token_holder` - The Balance Manager's base token holder component ID
            /// * `quote_token_holder` - The Balance Manager's quote token holder component ID
            ///
            /// # Errors
            ///
            /// Returns error if storage operations fail
            #[owner]
            pub fn set_balance_manager_token_holders(
                &mut self,
                base_token_holder: GvmComponentId,
                quote_token_holder: GvmComponentId,
            ) -> Result<()> {
                self.balance_manager_base_token_holder = Some(base_token_holder);
                self.balance_manager_quote_token_holder = Some(quote_token_holder);
                Ok(())
            }

            /// Sets the base and quote asset contracts for this account
            ///
            /// # Arguments
            ///
            /// * `base_asset` - The base asset contract
            /// * `quote_asset` - The quote asset contract
            ///
            /// # Errors
            ///
            /// Returns error if storage operations fail
            #[owner]
            pub fn set_base_quote_assets(
                &mut self,
                base_asset: GvmContract,
                quote_asset: GvmContract,
            ) -> Result<()> {
                self.base_asset = Some(base_asset);
                self.quote_asset = Some(quote_asset);
                Ok(())
            }

            /// # Arguments
            ///
            /// * `asset_contract` - The asset contract to determine which locked holder to use
            /// * `amount` - The amount of assets to transfer
            /// * `target_balance_manager_token_holder` - The token holder component ID of the target Balance Manager
            ///
            /// # Errors
            ///
            /// Returns error if the locked assets holder is not installed, insufficient balance, or transfer fails
            #[owner]
            pub fn transfer_locked_assets(
                &self,
                asset_contract: GvmContract,
                amount: AmountInSubunits,
                target_balance_manager_token_holder: GvmComponentId,
            ) -> Result<()> {
                use crate::error_utils;

                // Get base asset for comparison
                let base = self
                    .base_asset
                    .ok_or_else(|| error_utils::asset_not_set_error("Base"))?;

                // Get the appropriate locked assets holder based on asset contract
                let locked_assets_holder = if asset_contract == base {
                    self.base_locked_assets_holder.ok_or_else(|| {
                        error_utils::holder_not_installed_error("Base locked assets")
                    })?
                } else {
                    self.quote_locked_assets_holder.ok_or_else(|| {
                        error_utils::holder_not_installed_error("Quote locked assets")
                    })?
                };

                // Transfer assets from locked holder to target Balance Manager's token holder (same entity)
                let target_ref: ft_gen_token::Holder =
                    target_balance_manager_token_holder.try_into()?;
                let locked_ref: ft_gen_token::Holder = locked_assets_holder.try_into()?;
                locked_ref.local.transfer_same_entity(amount, target_ref)?;

                Ok(())
            }

            /// Transfers locked assets to another Balance Manager's token holder based on order side
            ///
            /// This function uses the order side to determine which locked holder to use:
            /// - Bid orders lock quote assets in quote_locked_assets_holder
            /// - Ask orders lock base assets in base_locked_assets_holder
            ///
            /// # Arguments
            ///
            /// * `side` - The side of the order (Bid or Ask)
            /// * `amount` - The amount of assets to transfer
            /// * `target_balance_manager_token_holder` - The token holder component ID of the target Balance Manager
            ///
            /// # Errors
            ///
            /// Returns error if the locked assets holder is not installed, insufficient balance, or transfer fails
            async fn transfer_locked_assets_by_side(
                &self,
                side: Side,
                amount: AmountInSubunits,
                target_balance_manager_token_holder: GvmComponentId,
            ) -> Result<()> {
                use crate::error_utils;

                // Get the appropriate locked assets holder based on side
                // Bid orders lock quote assets, Ask orders lock base assets
                let locked_assets_holder = if side == Side::Bid {
                    self.quote_locked_assets_holder.ok_or_else(|| {
                        error_utils::holder_not_installed_error("Quote locked assets")
                    })?
                } else {
                    self.base_locked_assets_holder.ok_or_else(|| {
                        error_utils::holder_not_installed_error("Base locked assets")
                    })?
                };

                // Transfer assets from locked holder to target Balance Manager's token holder (different entity)
                // Use async remote transfer with confirmation since target is on a different entity
                let target_ref: ft_gen_token::Holder =
                    target_balance_manager_token_holder.try_into()?;
                let locked_ref: ft_gen_token::Holder = locked_assets_holder.try_into()?;
                locked_ref.remote.transfer(amount, target_ref, true).await?;

                Ok(())
            }
        }
    }
}
