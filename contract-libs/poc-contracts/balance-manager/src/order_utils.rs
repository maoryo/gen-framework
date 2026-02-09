//! Order utilities for the Balance Manager contract
//!
//! This module provides utilities for order parameter handling
//! and collateral calculation.

use crate::balance_manager_errors::BalanceManagerError;
use clob_system_component::order_types::{EnhancedOrderType, OrderId, Price, Quantity, Side};
use genie::Result;

/// Result of collateral calculation for a limit order
pub struct CollateralInfo {
    /// Whether the collateral is in base asset (true) or quote asset (false)
    pub is_base_asset: bool,
    /// The required collateral amount
    pub amount: u64,
}

/// Calculates required collateral for a limit order
///
/// # Arguments
///
/// * `side` - The order side (Bid or Ask)
/// * `quantity` - The order quantity
/// * `price` - The limit price
///
/// # Returns
///
/// CollateralInfo containing the asset type and amount
///
/// # Errors
///
/// Returns error if collateral calculation overflows
pub fn calculate_limit_order_collateral(
    side: Side,
    quantity: Quantity,
    price: Price,
) -> Result<CollateralInfo> {
    match side {
        Side::Bid => {
            // For bid orders, lock quote asset = quantity * price
            let collateral = quantity
                .checked_mul_price(price)
                .ok_or(BalanceManagerError::CollateralOverflow)?;
            Ok(CollateralInfo {
                is_base_asset: false,
                amount: collateral,
            })
        }
        Side::Ask => {
            // For ask orders, lock base asset = quantity
            Ok(CollateralInfo {
                is_base_asset: true,
                amount: quantity.into_u64(),
            })
        }
    }
}

/// Determines the final quantity for an order request
///
/// For cancel orders, the quantity is the order ID to cancel.
/// For other orders, the quantity is the provided quantity.
///
/// # Arguments
///
/// * `order_type` - The order type
/// * `quantity` - The order quantity
/// * `order_id_to_cancel` - The order ID to cancel (for Cancel orders)
///
/// # Returns
///
/// The quantity to use in the order request
pub fn determine_order_quantity(
    order_type: &EnhancedOrderType,
    quantity: Quantity,
    order_id_to_cancel: Option<OrderId>,
) -> Result<Quantity> {
    if let EnhancedOrderType::Cancel = order_type {
        let order_id_to_cancel =
            order_id_to_cancel.ok_or(BalanceManagerError::MissingOrderIdToCancel)?;
        Ok(Quantity::new(order_id_to_cancel.id()))
    } else {
        Ok(quantity)
    }
}
