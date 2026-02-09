//! Order types for the Balance Manager send_order API
//!
//! This module contains the order types used by the Balance Manager's send_order function.
//! These types are local to the balance-manager crate to satisfy ABI generator requirements,
//! with conversion functions to/from the corresponding CLOB system types.

use borsh::{BorshDeserialize, BorshSerialize};
use clob_system_component::order_types::{
    EnhancedOrderType as ClobEnhancedOrderType, OrderId as ClobOrderId,
    OrderOption as ClobOrderOption, Price as ClobPrice, Quantity as ClobQuantity, Side as ClobSide,
};
use genie::GvmComponentId;

/// Order side for send_order API
#[derive(Debug, Clone, Copy, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub enum Side {
    /// Bid (buy) order
    Bid,
    /// Ask (sell) order
    Ask,
}

/// Order type for send_order API
#[derive(Debug, Clone, Copy, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub enum OrderType {
    /// Limit order with a specified price
    Limit { price: u64 },
    /// Market order (no price specified)
    Market,
    /// Cancel an existing order
    Cancel,
}

/// Order option for send_order API
#[derive(Debug, Clone, Copy, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub enum OrderOption {
    /// Good-Til-Cancelled
    GTC,
    /// All or None
    ALO,
    /// Immediate-Or-Cancel
    IOC,
    /// Take Profit
    TP,
    /// Stop Loss
    SL,
}

/// Order ID returned by send_order
#[derive(Debug, Clone, Copy, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct OrderId {
    /// The unique order identifier
    pub id: u64,
    /// The balance manager component that owns this order
    pub balance_manager_id: GvmComponentId,
}

/// Quantity represents a quantity value for orders.
#[derive(Debug, Clone, Copy, PartialEq, Eq, BorshSerialize, BorshDeserialize, Default)]
pub struct Quantity(u64);

impl Quantity {
    /// The zero quantity value.
    pub const ZERO: Self = Self(0);

    /// Creates a new Quantity from a u64 value.
    pub fn new(value: u64) -> Self {
        Self(value)
    }

    /// Returns the underlying u64 value, consuming self.
    pub fn into_u64(self) -> u64 {
        self.0
    }
}

// ============================================================================
// Conversion Functions
// ============================================================================

/// Converts local Side to CLOB Side
pub fn side_to_clob(side: Side) -> ClobSide {
    match side {
        Side::Bid => ClobSide::Bid,
        Side::Ask => ClobSide::Ask,
    }
}

/// Converts local OrderType to CLOB EnhancedOrderType
pub fn order_type_to_clob(order_type: OrderType) -> ClobEnhancedOrderType {
    match order_type {
        OrderType::Limit { price } => ClobEnhancedOrderType::Limit {
            price: ClobPrice::new(price),
        },
        OrderType::Market => ClobEnhancedOrderType::Market,
        OrderType::Cancel => ClobEnhancedOrderType::Cancel,
    }
}

/// Converts local OrderOption to CLOB OrderOption
pub fn order_option_to_clob(option: OrderOption) -> ClobOrderOption {
    match option {
        OrderOption::GTC => ClobOrderOption::GTC,
        OrderOption::ALO => ClobOrderOption::ALO,
        OrderOption::IOC => ClobOrderOption::IOC,
        OrderOption::TP => ClobOrderOption::TP,
        OrderOption::SL => ClobOrderOption::SL,
    }
}

/// Converts CLOB OrderId to local OrderId
pub fn order_id_from_clob(order_id: ClobOrderId) -> OrderId {
    OrderId {
        id: order_id.id,
        balance_manager_id: order_id.balance_manager_id,
    }
}

/// Converts local OrderId to CLOB OrderId
pub fn order_id_to_clob(order_id: OrderId) -> ClobOrderId {
    ClobOrderId::new(order_id.id, order_id.balance_manager_id)
}

/// Converts local Quantity to CLOB Quantity
pub fn quantity_to_clob(quantity: Quantity) -> ClobQuantity {
    ClobQuantity::new(quantity.into_u64())
}
