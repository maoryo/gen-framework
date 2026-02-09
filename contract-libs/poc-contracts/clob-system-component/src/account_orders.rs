//! Account orders storage for the CLOB system
//!
//! This module provides the data structure for tracking orders sent by an account.

use crate::order_types::{OrderId, OrderRequest, Side};
use alloc::vec::Vec;
use borsh::{BorshDeserialize, BorshSerialize};

/// Account orders storage - holds all orders sent by this account
#[derive(Debug, Clone, BorshSerialize, BorshDeserialize, Default)]
pub struct AccountOrders {
    orders: Vec<OrderRequest>,
}

impl AccountOrders {
    /// Create a new empty AccountOrders instance
    pub fn new() -> Self {
        Self::default()
    }

    /// Add an order to the account's order tracking
    pub fn add_order(&mut self, order: OrderRequest) {
        self.orders.push(order);
    }

    /// Remove an order from the account's order tracking by order ID
    /// Returns true if an order was removed, false otherwise
    pub fn remove_order(&mut self, order_id: OrderId) -> bool {
        let initial_len = self.orders.len();
        self.orders.retain(|o| o.id != order_id);
        self.orders.len() < initial_len
    }

    /// Get the side (Bid/Ask) for an order by order ID
    /// Returns None if the order is not found
    pub fn get_order_side(&self, order_id: OrderId) -> Option<Side> {
        self.orders
            .iter()
            .find(|o| o.id == order_id)
            .map(|o| o.side)
    }

    /// Get all orders (for testing/debugging)
    pub fn get_orders(&self) -> &[OrderRequest] {
        &self.orders
    }
}
