use genie::contract;

/// Implementation of the Balance Manager contract
///
/// The Balance Manager is a component that manages user assets by:
/// - Holding fungible tokens in a holder sub-component
/// - Managing a CLOB account sub-component for trading
/// - Providing deposit and withdrawal functionality
#[contract]
pub mod balance_manager {
    /// Root component for the Balance Manager contract
    pub mod root {
        use borsh::{BorshDeserialize, BorshSerialize};
        use genie::{GvmContract, Result, deploy, installation_request};

        /// Configuration passed to balance manager during installation
        #[derive(Debug, Clone, BorshSerialize, BorshDeserialize)]
        pub struct BalanceManagerInstallConfig {
            pub fungible_token_contract: GvmContract,
            pub clob_contract: GvmContract,
        }

        /// Balance Manager root implementation
        ///
        /// Fields are automatically loaded from storage before method execution
        /// and saved after mutable method execution completes.
        #[derive(Debug, Clone, BorshSerialize, BorshDeserialize)]
        pub struct BalanceManagerRoot {
            fungible_token_contract: GvmContract,
            clob_contract: GvmContract,
        }

        impl BalanceManagerRoot {
            /// # Arguments
            ///
            /// * `fungible_token_contract` - The fungible token contract to use for token holders
            /// * `clob_contract` - The CLOB contract to use for CLOB accounts
            ///
            /// # Errors
            ///
            /// Returns error if deployment fails
            #[deploy]
            pub async fn deploy(
                fungible_token_contract: GvmContract,
                clob_contract: GvmContract,
            ) -> Result<Self> {
                Ok(Self {
                    fungible_token_contract,
                    clob_contract,
                })
            }

            /// Called when a component requests installation. Validates and approves the request.
            ///
            /// The macro automatically extracts `BalanceManagerComponents` as the component type
            /// (from the first parameter after &mut self) and `BalanceManagerInstallConfig` as the return type
            /// (from the return type Result<BalanceManagerInstallConfig>), and wires the installation_request entry point.
            #[installation_request]
            pub async fn installation_request(
                &mut self,
                _component_type: BalanceManagerComponents,
            ) -> Result<BalanceManagerInstallConfig> {
                Ok(BalanceManagerInstallConfig {
                    fungible_token_contract: self.fungible_token_contract,
                    clob_contract: self.clob_contract,
                })
            }
        }
    }

    /// Balance Manager component implementation
    pub mod balance_manager {
        use crate::bm_order_types::{
            OrderId, OrderOption, OrderType, Quantity, Side, order_id_from_clob, order_id_to_clob,
            order_option_to_clob, order_type_to_clob, quantity_to_clob, side_to_clob,
        };
        use borsh::{BorshDeserialize, BorshSerialize};
        use clob_system_component::clob_system::ClobSystemClient;
        use clob_system_component::order_types::{
            EnhancedOrderType as ClobEnhancedOrderType, OrderId as ClobOrderId, OrderRequest,
        };
        use fungible_token::FungibleTokenClient;
        use fungible_token::fungible_token_contract::implementation::implementation as ft_impl;
        use genie::prelude::Component;
        use genie::{AmountInSubunits, GvmComponentId, GvmContract, Result, install, owner, view};

        /// Balance Manager component struct
        ///
        /// Stores the sub-component IDs for the CLOB account and fungible token holder.
        /// Fields are automatically loaded from storage before method execution
        /// and saved after mutable method execution completes.
        #[derive(Debug, Clone, BorshSerialize, BorshDeserialize)]
        pub struct BalanceManager {
            clob_account: Option<GvmComponentId>,
            base_token_holder: Option<ft_impl::Holder>,
            quote_token_holder: Option<ft_impl::Holder>,
            book_component_id: Option<GvmComponentId>,
            order_id_counter: u64,
            base_asset: Option<GvmContract>,
            quote_asset: Option<GvmContract>,
        }

        impl BalanceManager {
            /// # Arguments
            ///
            /// * `config` - The installation return value from the root containing contract IDs
            ///
            /// # Errors
            ///
            /// Returns error if installation fails
            #[install]
            pub async fn install(config: BalanceManagerInstallConfig) -> Result<Self> {
                let caller = Component::current_operation_context();
                let balance_manager_entity = *caller.to.component_entity_id();

                // Install base asset token holder as a sub-component
                // Install on the Balance Manager's entity, with Balance Manager as owner
                let base_token_holder_id = FungibleTokenClient::installer()
                    .holder
                    .install_with_options(
                        config.fungible_token_contract,
                        balance_manager_entity,
                        caller.to,
                    )
                    .await?;

                // Install quote asset token holder as a sub-component
                let quote_token_holder_id = FungibleTokenClient::installer()
                    .holder
                    .install_with_options(
                        config.fungible_token_contract,
                        balance_manager_entity,
                        caller.to,
                    )
                    .await?;
                let base_token_holder: ft_impl::Holder =
                    base_token_holder_id.installed_component.try_into()?;
                let quote_token_holder: ft_impl::Holder =
                    quote_token_holder_id.installed_component.try_into()?;

                // Install CLOB account as a sub-component
                let clob_account_id = ClobSystemClient::installer()
                    .account
                    .install_with_options(config.clob_contract, balance_manager_entity, caller.to)
                    .await?;

                // Set the Balance Manager's token holder IDs in the CLOB account config
                // This enables the CLOB account to transfer locked assets back when orders are cancelled
                let clob_client = ClobSystemClient::new(clob_account_id.installed_component);
                clob_client
                    .account
                    .local
                    .set_balance_manager_token_holders(
                        *base_token_holder.component_id(),
                        *quote_token_holder.component_id(),
                    )?;

                // Return Self with initialized fields - framework saves automatically
                Ok(Self {
                    clob_account: Some(clob_account_id.installed_component),
                    base_token_holder: Some(base_token_holder),
                    quote_token_holder: Some(quote_token_holder),
                    book_component_id: None,
                    order_id_counter: 0,
                    base_asset: None,
                    quote_asset: None,
                })
            }

            /// Deposits tokens to the balance manager from a source holder
            ///
            /// # Arguments
            ///
            /// * `amount` - The amount of tokens to deposit
            /// * `source` - The fungible token holder component to transfer from
            /// * `asset_contract` - The fungible token contract ID identifying the asset
            ///
            /// # Errors
            ///
            /// Returns error if the token holder is not installed or deposit fails
            #[owner]
            pub async fn deposit(
                &self,
                amount: AmountInSubunits,
                source: ft_impl::Holder,
                asset_contract: GvmContract,
            ) -> Result<()> {
                use crate::asset_utils;

                let config = asset_utils::build_asset_config(
                    self.base_asset,
                    self.quote_asset,
                    self.base_token_holder,
                    self.quote_token_holder,
                )?;
                let (token_holder, _) = asset_utils::resolve_token_holder(&config, asset_contract)?;

                // Balance manager initiates transfer from source to its own token holder
                // Use transfer to handle cross-entity transfers
                source
                    .remote
                    .transfer(
                        amount,
                        token_holder,
                        true, // with_confirmation - wait for completion
                    )
                    .await?;

                Ok(())
            }

            /// Withdraws tokens from the balance manager
            ///
            /// # Arguments
            ///
            /// * `amount` - The amount of tokens to withdraw
            /// * `recipient` - The fungible token holder component to send the tokens to
            /// * `asset_contract` - The fungible token contract ID identifying the asset
            /// * `with_confirmation` - Whether to wait for confirmation
            ///
            /// # Errors
            ///
            /// Returns error if the token holder is not installed, insufficient balance, or withdrawal fails
            #[owner]
            pub async fn withdraw(
                &self,
                amount: AmountInSubunits,
                recipient: ft_impl::Holder,
                asset_contract: GvmContract,
                with_confirmation: bool,
            ) -> Result<()> {
                use crate::asset_utils;

                let config = asset_utils::build_asset_config(
                    self.base_asset,
                    self.quote_asset,
                    self.base_token_holder,
                    self.quote_token_holder,
                )?;
                let (token_holder, _) = asset_utils::resolve_token_holder(&config, asset_contract)?;

                // Use the fungible token client to transfer tokens
                let balance = token_holder.local.balance()?;

                if balance < amount {
                    use crate::balance_manager_errors::BalanceManagerError;
                    return Err(BalanceManagerError::InsufficientBalance {
                        available: balance,
                        required: amount,
                    }
                    .into());
                }

                token_holder
                    .remote
                    .transfer(amount, recipient, with_confirmation)
                    .await?;

                Ok(())
            }

            /// Gets the balance for a specific asset
            ///
            /// # Arguments
            ///
            /// * `asset_contract` - The fungible token contract ID identifying the asset
            ///
            /// # Errors
            ///
            /// Returns error if the token holder is not installed
            #[view]
            pub fn get_balance(&self, asset_contract: GvmContract) -> Result<AmountInSubunits> {
                use crate::asset_utils;

                let config = asset_utils::build_asset_config(
                    self.base_asset,
                    self.quote_asset,
                    self.base_token_holder,
                    self.quote_token_holder,
                )?;
                let (token_holder, _) = asset_utils::resolve_token_holder(&config, asset_contract)?;

                let balance = token_holder.local.balance()?;
                Ok(balance)
            }

            /// Gets the CLOB account component ID
            ///
            /// # Errors
            ///
            /// Returns error if the CLOB account is not installed
            #[view]
            pub fn get_clob_account(&self) -> Result<GvmComponentId> {
                use crate::balance_manager_errors::BalanceManagerError;
                self.clob_account.ok_or_else(|| {
                    BalanceManagerError::ComponentNotInstalled {
                        component_name: "CLOB account".into(),
                    }
                    .into()
                })
            }

            /// Gets the base token holder component ID
            ///
            /// # Errors
            ///
            /// Returns error if the base token holder is not installed
            #[view]
            pub fn get_base_token_holder(&self) -> Result<GvmComponentId> {
                use crate::balance_manager_errors::BalanceManagerError;
                self.base_token_holder
                    .as_ref()
                    .map(|h| *h.component_id())
                    .ok_or_else(|| {
                        BalanceManagerError::HolderNotInstalled {
                            holder_name: "Base token".into(),
                        }
                        .into()
                    })
            }

            /// Gets the quote token holder component ID
            ///
            /// # Errors
            ///
            /// Returns error if the quote token holder is not installed
            #[view]
            pub fn get_quote_token_holder(&self) -> Result<GvmComponentId> {
                use crate::balance_manager_errors::BalanceManagerError;
                self.quote_token_holder
                    .as_ref()
                    .map(|h| *h.component_id())
                    .ok_or_else(|| {
                        BalanceManagerError::HolderNotInstalled {
                            holder_name: "Quote token".into(),
                        }
                        .into()
                    })
            }

            /// Gets the book component ID
            ///
            /// # Errors
            ///
            /// Returns error if the book component is not set
            #[view]
            pub fn get_book_component(&self) -> Result<GvmComponentId> {
                use crate::balance_manager_errors::BalanceManagerError;
                self.book_component_id.ok_or_else(|| {
                    BalanceManagerError::ComponentNotSet {
                        component_name: "Book component".into(),
                    }
                    .into()
                })
            }

            /// Gets the base asset identifier
            ///
            /// # Errors
            ///
            /// Returns error if the base asset is not set
            #[view]
            pub fn get_base_asset(&self) -> Result<GvmContract> {
                use crate::balance_manager_errors::BalanceManagerError;
                self.base_asset.ok_or_else(|| {
                    BalanceManagerError::AssetNotSet {
                        asset_name: "Base".into(),
                    }
                    .into()
                })
            }

            /// Gets the quote asset contract ID
            ///
            /// # Errors
            ///
            /// Returns error if the quote asset is not set
            #[view]
            pub fn get_quote_asset(&self) -> Result<GvmContract> {
                use crate::balance_manager_errors::BalanceManagerError;
                self.quote_asset.ok_or_else(|| {
                    BalanceManagerError::AssetNotSet {
                        asset_name: "Quote".into(),
                    }
                    .into()
                })
            }

            /// Sets the book component to send orders to
            ///
            /// # Arguments
            ///
            /// * `book_component` - The book component ID
            ///
            /// # Errors
            ///
            /// Returns error if storage operations fail
            #[owner]
            pub fn set_book_component(&mut self, book_component: GvmComponentId) -> Result<()> {
                self.book_component_id = Some(book_component);
                Ok(())
            }

            /// Sets the base and quote assets for trading
            ///
            /// # Arguments
            ///
            /// * `base_asset` - The base asset contract ID
            /// * `quote_asset` - The quote asset contract ID
            ///
            /// # Errors
            ///
            /// Returns error if storage operations fail or CLOB account is not installed
            #[owner]
            pub fn set_base_quote_assets(
                &mut self,
                base_asset: GvmContract,
                quote_asset: GvmContract,
            ) -> Result<()> {
                use crate::balance_manager_errors::BalanceManagerError;

                self.base_asset = Some(base_asset);
                self.quote_asset = Some(quote_asset);

                // Also set assets on the CLOB account for asset type comparison in notifications
                let clob_account = self.clob_account.ok_or_else(|| {
                    BalanceManagerError::ComponentNotInstalled {
                        component_name: "CLOB account".into(),
                    }
                })?;
                let clob_client = ClobSystemClient::new(clob_account);
                clob_client
                    .account
                    .local
                    .set_base_quote_assets(base_asset, quote_asset)?;

                Ok(())
            }

            /// Sends an order to the book through the CLOB account
            ///
            /// For limit orders, this function:
            /// 1. Checks for sufficient collateral in the balance manager's token holder
            /// 2. Locks assets by transferring them to the CLOB account's locked assets holder
            /// 3. Generates an OrderId
            /// 4. Forwards the order to the CLOB account which sends it to the book
            ///
            /// For cancel orders, this function:
            /// 1. Generates an OrderId
            /// 2. Forwards the cancel order to the CLOB account
            ///
            /// # Arguments
            ///
            /// * `side` - The order side (Bid or Ask)
            /// * `quantity` - The order quantity (raw u64 value)
            /// * `order_type` - The order type (Limit, Market, Cancel)
            /// * `option` - The order option (GTC, IOC, FOK)
            /// * `order_id_to_cancel` - For cancel orders, the order ID to cancel
            ///
            /// # Returns
            ///
            /// The OrderId for the created order
            ///
            /// # Errors
            ///
            /// Returns error if collateral is insufficient, assets cannot be locked, or order cannot be sent
            #[owner]
            pub async fn send_order(
                &mut self,
                side: Side,
                quantity: Quantity,
                order_type: OrderType,
                option: OrderOption,
                order_id_to_cancel: Option<OrderId>,
            ) -> Result<OrderId> {
                use crate::balance_manager_errors::BalanceManagerError;
                use crate::{asset_utils, order_utils};

                // Convert local types to CLOB types
                let clob_side = side_to_clob(side);
                let clob_quantity = quantity_to_clob(quantity);
                let clob_order_type = order_type_to_clob(order_type);
                let clob_option = order_option_to_clob(option);
                let clob_order_id_to_cancel: Option<ClobOrderId> =
                    order_id_to_cancel.map(order_id_to_clob);

                // Get required component IDs
                let clob_account = self.clob_account.ok_or_else(|| {
                    BalanceManagerError::ComponentNotInstalled {
                        component_name: "CLOB account".into(),
                    }
                })?;

                let book_component =
                    self.book_component_id
                        .ok_or_else(|| BalanceManagerError::ComponentNotSet {
                            component_name: "Book component".into(),
                        })?;

                // Verify base and quote assets are configured
                let _ = asset_utils::validate_assets_configured(self.base_asset, self.quote_asset)?;

                // Get Balance Manager ID for the OrderId
                let caller = Component::current_operation_context();
                let balance_manager_id = caller.to;

                // For cancel orders, use the order ID to cancel; for other orders, generate a new ID
                let internal_order_id = if clob_order_type == ClobEnhancedOrderType::Cancel {
                    // Cancel orders must specify which order to cancel
                    clob_order_id_to_cancel.ok_or(BalanceManagerError::MissingOrderIdToCancel)?
                } else {
                    // Generate a new OrderId for non-cancel orders
                    let new_id = ClobOrderId::new(self.order_id_counter, balance_manager_id);
                    self.order_id_counter = self
                        .order_id_counter
                        .checked_add(1)
                        .ok_or(BalanceManagerError::OrderIdOverflow)?;
                    new_id
                };

                // Track locked assets transfer for compensation if send_order fails
                // Option<(bm_token_holder, locked_assets_holder, amount)>
                let mut locked_assets_transfer: Option<(
                    ft_impl::Holder,
                    ft_impl::Holder,
                    AmountInSubunits,
                )> = None;

                // Handle limit orders - check collateral and lock assets
                if let ClobEnhancedOrderType::Limit { price } = clob_order_type {
                    // Calculate collateral using utility function
                    let collateral_info = order_utils::calculate_limit_order_collateral(
                        clob_side,
                        clob_quantity,
                        price,
                    )?;

                    // Get the appropriate token holder
                    let token_holder = if collateral_info.is_base_asset {
                        self.base_token_holder.ok_or_else(|| {
                            BalanceManagerError::HolderNotInstalled {
                                holder_name: "Base token".into(),
                            }
                        })?
                    } else {
                        self.quote_token_holder.ok_or_else(|| {
                            BalanceManagerError::HolderNotInstalled {
                                holder_name: "Quote token".into(),
                            }
                        })?
                    };

                    // Check balance in Balance Manager's token holder
                    let balance = token_holder.local.balance()?;

                    let required_amount = AmountInSubunits::from(collateral_info.amount as u128);

                    if balance < required_amount {
                        return Err(BalanceManagerError::InsufficientCollateral {
                            available: balance.0 as u64,
                            required: collateral_info.amount,
                        }
                        .into());
                    }

                    // Get CLOB account's locked assets holder for the appropriate asset type
                    let clob_client = ClobSystemClient::new(clob_account);
                    let locked_assets_holder_id = if collateral_info.is_base_asset {
                        clob_client
                            .account
                            .remote
                            .get_base_locked_assets_holder()
                            .await?
                    } else {
                        clob_client
                            .account
                            .remote
                            .get_quote_locked_assets_holder()
                            .await?
                    };
                    let locked_assets_holder_ref: ft_impl::Holder =
                        locked_assets_holder_id.try_into()?;

                    // Transfer assets from Balance Manager holder to locked assets holder
                    token_holder
                        .local
                        .transfer_same_entity(required_amount, locked_assets_holder_ref)?;

                    // Track transfer for potential compensation
                    locked_assets_transfer =
                        Some((token_holder, locked_assets_holder_ref, required_amount));
                }

                // Create OrderRequest using utility function for quantity calculation
                let final_quantity = order_utils::determine_order_quantity(
                    &clob_order_type,
                    clob_quantity,
                    clob_order_id_to_cancel,
                )?;
                let order_request = OrderRequest {
                    id: internal_order_id,
                    owner: clob_account, // CLOB account receives notifications
                    balance_manager_id: caller.to, // Balance Manager ID for P2P transfers
                    side: clob_side,
                    quantity: final_quantity,
                    order_type: clob_order_type,
                    option: clob_option,
                    timestamp: 0,
                    // Include token holders for P2P transfers when orders match
                    base_token_holder: self.base_token_holder.as_ref().map(|h| *h.component_id()),
                    quote_token_holder: self.quote_token_holder.as_ref().map(|h| *h.component_id()),
                };

                // Send order to CLOB account, which forwards it to the book
                let clob_client = ClobSystemClient::new(clob_account);
                let send_result = clob_client
                    .account
                    .remote
                    .send_order(book_component, order_request)
                    .await;

                // If send_order failed and we transferred assets, refund them
                if let Err(e) = send_result {
                    if let Some((bm_holder, locked_holder, amount)) = locked_assets_transfer {
                        // Transfer assets back from locked_assets_holder to Balance Manager's holder
                        // Best effort refund - if this fails, assets are stuck but we still return the original error
                        drop(locked_holder.local.transfer_same_entity(amount, bm_holder));
                    }
                    return Err(e.into());
                }

                // Return the order ID converted to our local type
                Ok(order_id_from_clob(internal_order_id))
            }
        }
    }
}
