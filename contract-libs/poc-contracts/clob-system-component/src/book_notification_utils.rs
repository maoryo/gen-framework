//! Book notification utilities for the CLOB system
//!
//! This module provides utility functions for sending notifications from the order book
//! to CLOB accounts when orders are matched, cancelled, or otherwise processed.

use crate::clob_system_errors::ClobSystemError;
use crate::order_book_impl::{MarketOrderMatch, MatchInfo, Order, OrderBook};
use crate::order_types::{BookNotification, OrderId, OrderMatchedData, Side};
use alloc::boxed::Box;
use genie::{GvmComponentId, GvmContract, Result};

/// Returns the token holder or an error if not set.
/// This prevents silent asset loss from missing token holders.
fn require_token_holder(holder: Option<GvmComponentId>) -> Result<GvmComponentId> {
    holder.ok_or_else(|| ClobSystemError::TokenHolderNotSet.into())
}

/// Sends a notification to a CLOB account component
///
/// # Arguments
///
/// * `account_component` - The account component to notify
/// * `notification_type` - The type of notification
/// * `order_id` - The order ID related to the notification
///
/// # Errors
///
/// Returns error if the notification cannot be sent
pub async fn send_notification_to_account(
    account_component: GvmComponentId,
    notification_type: BookNotification,
    order_id: OrderId,
) -> Result<()> {
    let client = crate::clob_system::ClobSystemClient::new(account_component);
    client
        .account
        .remote
        .receive_notification(notification_type, order_id)
        .await?;
    Ok(())
}

/// Handles a cancel order request by searching for the order and sending appropriate notification
///
/// # Arguments
///
/// * `order_book` - The order book to search for the order
/// * `order` - The cancel order containing the order ID to cancel
///
/// # Returns
///
/// Returns `Ok(())` after sending either a CancelSucceeded or CancelFailed notification
///
/// # Errors
///
/// Returns error if the notification cannot be sent
pub async fn handle_cancel_order(order_book: &mut OrderBook, order: &Order) -> Result<()> {
    let order_id_u64 = order.order_id.id();
    let account_component = order.clob_account_id;
    let owner_balance_manager = order.order_id.balance_manager_id;

    // Find the order in the book to get the full Order for potential restoration
    // Match both the order ID and verify ownership via balance_manager_id
    let order_to_cancel = order_book
        .get_bids()
        .iter()
        .find(|o| {
            o.order_id.id() == order_id_u64
                && o.order_id.balance_manager_id == owner_balance_manager
        })
        .cloned()
        .or_else(|| {
            order_book
                .get_asks()
                .iter()
                .find(|o| {
                    o.order_id.id() == order_id_u64
                        && o.order_id.balance_manager_id == owner_balance_manager
                })
                .cloned()
        });

    // Check if order exists
    if let Some(order_to_cancel) = order_to_cancel {
        let order_id_to_cancel_full = order_to_cancel.order_id;

        // Remove the order from the book first
        order_book.remove_by_id(order_id_to_cancel_full);

        // Send success notification with the order ID that was cancelled
        // If notification fails, restore the order to the book
        if let Err(e) = send_notification_to_account(
            account_component,
            BookNotification::CancelSucceeded,
            order_id_to_cancel_full,
        )
        .await
        {
            // Compensation: restore the order to the book
            order_book.restore_order(order_to_cancel);
            return Err(e);
        }
    } else {
        // Order not found - send failure notification
        // Create a temporary OrderId for the failed cancel
        let failed_order_id = OrderId::new(order_id_u64, order.clob_account_id);
        send_notification_to_account(
            account_component,
            BookNotification::CancelFailed,
            failed_order_id,
        )
        .await?;
    }

    Ok(())
}

/// Sends notifications for market order matches
///
/// # Arguments
///
/// * `market_matches` - List of market order matches to notify about
/// * `base_asset` - The base asset contract
/// * `quote_asset` - The quote asset contract
///
/// # Errors
///
/// Returns error if any notification fails to send
pub async fn send_market_match_notifications(
    market_matches: &[MarketOrderMatch],
    base_asset: GvmContract,
    quote_asset: GvmContract,
) -> Result<()> {
    for match_info in market_matches {
        if match_info.is_market_bid {
            // Market bid: market order transfers quote to matched order's quote holder
            send_notification_to_account(
                match_info.market_order_clob_account,
                BookNotification::OrderMatched(Box::new(OrderMatchedData {
                    side: Side::Bid,
                    other_balance_manager_id: match_info.matched_order_bm,
                    other_balance_manager_token_holder: require_token_holder(
                        match_info.matched_order_quote_token_holder,
                    )?,
                    asset_contract: quote_asset,
                    amount: match_info
                        .matched_quantity
                        .saturating_mul_price(match_info.matched_price),
                    price: match_info.matched_price,
                })),
                match_info.market_order_id,
            )
            .await?;

            // Notify the matched order (ask): transfers base to market order's base holder
            send_notification_to_account(
                match_info.matched_order_clob_account,
                BookNotification::OrderMatched(Box::new(OrderMatchedData {
                    side: Side::Ask,
                    other_balance_manager_id: match_info.market_order_bm,
                    other_balance_manager_token_holder: require_token_holder(
                        match_info.market_order_base_token_holder,
                    )?,
                    asset_contract: base_asset,
                    amount: match_info.matched_quantity.into_u64(),
                    price: match_info.matched_price,
                })),
                match_info.matched_order_id,
            )
            .await?;
        } else {
            // Market ask: market order transfers base to matched order's base holder
            send_notification_to_account(
                match_info.market_order_clob_account,
                BookNotification::OrderMatched(Box::new(OrderMatchedData {
                    side: Side::Ask,
                    other_balance_manager_id: match_info.matched_order_bm,
                    other_balance_manager_token_holder: require_token_holder(
                        match_info.matched_order_base_token_holder,
                    )?,
                    asset_contract: base_asset,
                    amount: match_info.matched_quantity.into_u64(),
                    price: match_info.matched_price,
                })),
                match_info.market_order_id,
            )
            .await?;

            // Notify the matched order (bid): transfers quote to market order's quote holder
            send_notification_to_account(
                match_info.matched_order_clob_account,
                BookNotification::OrderMatched(Box::new(OrderMatchedData {
                    side: Side::Bid,
                    other_balance_manager_id: match_info.market_order_bm,
                    other_balance_manager_token_holder: require_token_holder(
                        match_info.market_order_quote_token_holder,
                    )?,
                    asset_contract: quote_asset,
                    amount: match_info
                        .matched_quantity
                        .saturating_mul_price(match_info.matched_price),
                    price: match_info.matched_price,
                })),
                match_info.matched_order_id,
            )
            .await?;
        }
    }
    Ok(())
}

/// Sends notifications for limit order matches
///
/// # Arguments
///
/// * `limit_matches` - List of limit order matches to notify about
/// * `base_asset` - The base asset contract
/// * `quote_asset` - The quote asset contract
///
/// # Errors
///
/// Returns error if any notification fails to send
pub async fn send_limit_match_notifications(
    limit_matches: &[MatchInfo],
    base_asset: GvmContract,
    quote_asset: GvmContract,
) -> Result<()> {
    for match_info in limit_matches {
        // Notify bid order's CLOB account - bidder transfers quote assets to asker's quote holder
        send_notification_to_account(
            match_info.bid_clob_account,
            BookNotification::OrderMatched(Box::new(OrderMatchedData {
                side: Side::Bid,
                other_balance_manager_id: match_info.ask_account,
                other_balance_manager_token_holder: require_token_holder(
                    match_info.ask_quote_token_holder,
                )?,
                asset_contract: quote_asset,
                amount: match_info.quantity.saturating_mul_price(match_info.price),
                price: match_info.price,
            })),
            match_info.bid_order_id,
        )
        .await?;

        // Notify ask order's CLOB account - asker transfers base assets to bidder's base holder
        send_notification_to_account(
            match_info.ask_clob_account,
            BookNotification::OrderMatched(Box::new(OrderMatchedData {
                side: Side::Ask,
                other_balance_manager_id: match_info.bid_account,
                other_balance_manager_token_holder: require_token_holder(
                    match_info.bid_base_token_holder,
                )?,
                asset_contract: base_asset,
                amount: match_info.quantity.into_u64(),
                price: match_info.price,
            })),
            match_info.ask_order_id,
        )
        .await?;
    }
    Ok(())
}
