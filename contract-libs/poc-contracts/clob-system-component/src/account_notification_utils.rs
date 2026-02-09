//! Account notification utilities for the CLOB system
//!
//! This module provides utility functions for handling notifications received by CLOB accounts
//! from the order book, including cancel succeeded and order matched notifications.

use crate::account_orders::AccountOrders;
use crate::clob_system_errors::ClobSystemError;
use crate::error_utils;
use crate::order_types::{BookNotification, OrderId, OrderMatchedData, Price, Side};
use genie::{AmountInSubunits, GvmComponentId, GvmContract, Result};

/// Result of processing a cancel succeeded notification
pub struct CancelSucceededResult {
    /// The side of the order (Bid locks quote, Ask locks base)
    pub side: Side,
    /// The asset contract that was locked
    pub asset_contract: GvmContract,
    /// The amount to unlock
    pub unlock_amount: u64,
    /// The target token holder to transfer to (if any)
    pub target_token_holder: Option<GvmComponentId>,
}

/// Processes a cancel succeeded notification and returns the unlock information
///
/// # Arguments
///
/// * `account_orders` - The account's order tracking
/// * `order_id` - The ID of the cancelled order
/// * `balance_manager_base_token_holder` - The Balance Manager's base token holder
/// * `balance_manager_quote_token_holder` - The Balance Manager's quote token holder
/// * `base_asset` - The base asset contract
/// * `quote_asset` - The quote asset contract
///
/// # Returns
///
/// Returns `CancelSucceededResult` with information needed to transfer locked assets back
///
/// # Errors
///
/// Returns error if the order is not found in account orders
pub fn process_cancel_succeeded(
    account_orders: &AccountOrders,
    order_id: OrderId,
    balance_manager_base_token_holder: Option<GvmComponentId>,
    balance_manager_quote_token_holder: Option<GvmComponentId>,
    base_asset: GvmContract,
    quote_asset: GvmContract,
) -> Result<CancelSucceededResult> {
    // Find the order once and derive everything from it.
    let order = account_orders
        .get_orders()
        .iter()
        .find(|o| o.id == order_id)
        .ok_or_else(|| error_utils::order_not_found_error(order_id.id()))?;

    let order_side = order.side;

    // Determine asset contract: Bid orders lock quote assets, Ask orders lock base assets
    let (asset_contract, target_token_holder) = if order_side == Side::Bid {
        (quote_asset, balance_manager_quote_token_holder)
    } else {
        (base_asset, balance_manager_base_token_holder)
    };

    // Calculate amount to unlock
    let unlock_amount = if order_side == Side::Bid {
        order
            .quantity
            .saturating_mul_price(order.order_type.get_price().unwrap_or(Price::ZERO))
    } else {
        order.quantity.into_u64()
    };

    Ok(CancelSucceededResult {
        side: order_side,
        asset_contract,
        unlock_amount,
        target_token_holder,
    })
}

/// Result of processing an order matched notification
pub struct OrderMatchedResult {
    /// The side of the order (Bid locks quote, Ask locks base)
    pub side: Side,
    /// The asset contract to transfer
    pub asset_contract: GvmContract,
    /// The amount to transfer
    pub transfer_amount: AmountInSubunits,
    /// The target token holder to transfer to
    pub target_token_holder: GvmComponentId,
}

/// Processes an order matched notification and returns the transfer information
///
/// # Arguments
///
/// * `notification` - The OrderMatched notification
///
/// # Returns
///
/// Returns `Ok(Some(OrderMatchedResult))` with transfer info if this is an OrderMatched notification
/// Returns `Ok(None)` if this is not an OrderMatched notification or amount is 0
/// Returns `Err` if token holder is not properly set (would cause silent asset loss)
///
/// # Errors
///
/// * `ClobSystemError::TokenHolderNotSet` - If token holder equals balance manager ID (placeholder value)
pub fn process_order_matched(
    notification: &BookNotification,
) -> Result<Option<OrderMatchedResult>> {
    if let BookNotification::OrderMatched(match_data) = notification {
        let OrderMatchedData {
            side,
            other_balance_manager_id,
            other_balance_manager_token_holder,
            asset_contract,
            amount,
            price: _,
        } = match_data.as_ref();
        // Skip transfer if amount is 0 (no assets to transfer)
        if *amount == 0 {
            return Ok(None);
        }

        // Token holder must be different from Balance Manager ID
        // If they're the same, it means the token holder was not properly set,
        // and we must return an error to prevent silent asset loss
        if *other_balance_manager_token_holder == *other_balance_manager_id {
            return Err(ClobSystemError::TokenHolderNotSet.into());
        }

        Ok(Some(OrderMatchedResult {
            side: *side,
            asset_contract: *asset_contract,
            transfer_amount: AmountInSubunits::from(*amount as u128),
            target_token_holder: *other_balance_manager_token_holder,
        }))
    } else {
        Ok(None)
    }
}
