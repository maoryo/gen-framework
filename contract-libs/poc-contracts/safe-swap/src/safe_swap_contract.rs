use genie::contract;

/// Implementation of the safe swap protocol
///
/// A Safe Swap Protocol that allows users to create "atomic" token swaps with guaranteed execution.
/// The protocol ensures that either both tokens are exchanged or neither, preventing partial swaps.
/// It allows bidirectional swaps between any two parties.
#[contract]
pub mod safe_swap {
    pub mod root {
        use genie::{Result, deploy, installation_request};

        /// Safe swap system implementation
        pub struct SafeSwapRoot;

        impl SafeSwapRoot {
            /// Deploys the safe swap system
            ///
            /// # Errors
            ///
            /// Returns error if deployment fails
            #[deploy]
            pub async fn deploy() -> Result<Self> {
                Ok(Self {})
            }

            /// Called when a component requests installation.
            ///
            /// Order components receive token systems as direct arguments during installation.
            /// The system doesn't need to provide this information.
            #[installation_request]
            pub async fn installation_request(
                &mut self,
                _component_type: SafeSwapComponents,
            ) -> Result<()> {
                Ok(())
            }
        }
    }

    /// Order component implementation for individual swap orders
    pub mod order {
        use crate::safe_swap_utils::{OrderCommon, OrderState};
        use genie::{
            AmountInSubunits, GvmComponentId, GvmContract, Result, install, owner, private, view,
        };

        /// Order implementation struct
        pub struct Order;

        impl Order {
            /// Installs the order component with two token holders
            ///
            /// # Errors
            ///
            /// Returns error if storage or component installation operations fail
            #[install]
            pub async fn install(
                _metadata: (),
                token_a_root: GvmContract,
                token_b_root: GvmContract,
            ) -> Result<Self> {
                OrderCommon::install(token_a_root, token_b_root).await?;
                Ok(Self {})
            }

            /// Creates or updates an order
            ///
            /// The `a2b` boolean parameter enables bidirectional swaps by specifying the swap
            /// direction: `true` for A→B (offering token A, wanting token B), `false` for B→A.
            ///
            /// # Errors
            ///
            /// Returns error if insufficient balance or storage operations fail
            #[owner]
            pub fn make_order(
                a2b: bool,
                give_amount: AmountInSubunits,
                want_amount: AmountInSubunits,
            ) -> Result<()> {
                OrderCommon::make_order(a2b, give_amount, want_amount)
            }

            /// Gets the current order state
            ///
            /// Returns `Some(OrderState)` if an order is set, `None` if no order is active.
            ///
            /// # Returns
            ///
            /// Returns `Ok(Some(OrderState))` if an order exists, `Ok(None)` if no order is set.
            ///
            /// # Errors
            ///
            /// Returns error if storage operations fail
            #[view]
            pub fn get_order() -> Result<Option<OrderState>> {
                OrderCommon::get_order()
            }

            /// Gets the holder component IDs for both token types
            ///
            /// Returns a tuple containing both holder component IDs (token_a, token_b).
            ///
            /// # Returns
            ///
            /// Returns `Ok((GvmComponentId, GvmComponentId))` where the first element is the token A holder
            /// and the second element is the token B holder.
            ///
            /// # Errors
            ///
            /// Returns error if storage operations fail
            #[view]
            pub fn get_holders() -> Result<(GvmComponentId, GvmComponentId)> {
                OrderCommon::get_holders()
            }

            /// Cancels the current order
            ///
            /// Clears the order state, setting it back to None. This can only be done when no exchange is in progress.
            /// Requires the contract owner to call this function.
            ///
            /// # Errors
            ///
            /// Returns error if:
            /// - Exchange is in progress
            /// - Storage operations fail
            #[owner]
            pub fn cancel_order() -> Result<()> {
                OrderCommon::cancel_order()
            }

            /// Sets the expected partner order component
            ///
            /// Sets the component ID of the expected partner order for swap validation.
            /// Requires the contract owner to call this function.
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
            #[owner]
            pub fn set_expected_partner(partner_component: GvmComponentId) -> Result<()> {
                OrderCommon::set_expected_partner(partner_component)
            }

            /// Gets the expected partner order component
            ///
            /// Returns `Some(GvmComponentId)` if an expected partner is set, `None` if no partner is expected.
            ///
            /// # Returns
            ///
            /// Returns `Ok(Some(GvmComponentId))` if an expected partner is set, `Ok(None)` if no partner is expected.
            ///
            /// # Errors
            ///
            /// Returns error if storage operations fail
            #[view]
            pub fn get_expected_partner() -> Result<Option<GvmComponentId>> {
                OrderCommon::get_expected_partner()
            }

            /// Initiates an exchange
            ///
            /// This entry point is called by the owner of one of the two parties to initiate
            /// the swap. Uses the expected partner component ID that was previously set via
            /// `set_expected_partner`. It triggers a set of continuations: `take_order` results
            /// in sending a swap request to the partner. If the checks pass, the partner will
            /// respond with `approve_swap`.
            ///
            /// # Errors
            ///
            /// Returns error if no order is set, no expected partner is set, exchange is
            /// already in progress, or the swap request fails
            #[owner]
            pub async fn take_order() -> Result<()> {
                OrderCommon::take_order().await
            }

            /// Handles a swap request from a partner
            ///
            /// Validates that the caller matches the expected partner, that orders match
            /// (opposite directions), and executes the swap. Also sends approval back to the sender.
            ///
            /// # Errors
            ///
            /// Returns error if validation fails or transfer operations fail
            #[private]
            pub async fn swap_request(
                partner_order: OrderState,
                partner_receive_holder: GvmComponentId,
            ) -> Result<()> {
                OrderCommon::swap_request(partner_order, partner_receive_holder).await
            }

            /// Handles approval from partner and executes our side of the swap
            ///
            /// This is called by the partner after they've executed their transfer.
            ///
            /// # Errors
            ///
            /// Returns error if exchange is not in progress or transfer operations fail
            #[private]
            pub async fn approve_swap(partner_token_holder: GvmComponentId) -> Result<()> {
                OrderCommon::approve_swap(partner_token_holder).await
            }
        }
    }
}
