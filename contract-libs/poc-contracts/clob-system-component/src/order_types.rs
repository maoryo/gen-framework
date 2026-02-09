//! Order types for the CLOB system
//!
//! This module contains the shared data structures used by the CLOB system
//! for order management and inter-contract communication.

use alloc::boxed::Box;
use borsh::{BorshDeserialize, BorshSerialize};
use core::cmp::Ordering;
use core::ops::{Add, AddAssign, Div, Mul, Sub, SubAssign};
use genie::{GvmComponentId, GvmContract};

/// Price represents a price value in the order book.
///
/// Prices can be added, subtracted, multiplied, and divided using checked arithmetic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, BorshSerialize, BorshDeserialize, Default)]
pub struct Price(u64);

impl Price {
    /// The zero price value.
    pub const ZERO: Self = Self(0);

    /// Creates a new Price from a u64 value.
    pub fn new(value: u64) -> Self {
        Self(value)
    }

    /// Returns the underlying u64 value, consuming self.
    pub fn into_u64(self) -> u64 {
        self.0
    }

    /// Checked addition. Returns `None` if overflow occurred.
    pub fn checked_add(self, rhs: Self) -> Option<Self> {
        self.0.checked_add(rhs.0).map(Self)
    }

    /// Checked subtraction. Returns `None` if underflow occurred.
    pub fn checked_sub(self, rhs: Self) -> Option<Self> {
        self.0.checked_sub(rhs.0).map(Self)
    }

    /// Checked multiplication. Returns `None` if overflow occurred.
    pub fn checked_mul(self, rhs: u64) -> Option<Self> {
        self.0.checked_mul(rhs).map(Self)
    }

    /// Checked division. Returns `None` if divisor is zero.
    pub fn checked_div(self, rhs: u64) -> Option<Self> {
        self.0.checked_div(rhs).map(Self)
    }

    /// Saturating addition. Returns `Price::MAX` on overflow.
    pub fn saturating_add(self, rhs: Self) -> Self {
        Self(self.0.saturating_add(rhs.0))
    }

    /// Saturating subtraction. Returns `Price::ZERO` on underflow.
    pub fn saturating_sub(self, rhs: Self) -> Self {
        Self(self.0.saturating_sub(rhs.0))
    }
}

impl PartialOrd for Price {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Price {
    fn cmp(&self, other: &Self) -> Ordering {
        self.0.cmp(&other.0)
    }
}

impl From<u64> for Price {
    fn from(value: u64) -> Self {
        Self(value)
    }
}

impl Add for Price {
    type Output = Self;

    fn add(self, rhs: Self) -> Self::Output {
        self.saturating_add(rhs)
    }
}

impl Sub for Price {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self::Output {
        self.saturating_sub(rhs)
    }
}

impl AddAssign for Price {
    fn add_assign(&mut self, rhs: Self) {
        *self = self.saturating_add(rhs);
    }
}

impl SubAssign for Price {
    fn sub_assign(&mut self, rhs: Self) {
        *self = self.saturating_sub(rhs);
    }
}

impl Div<u64> for Price {
    type Output = Self;

    fn div(self, rhs: u64) -> Self::Output {
        self.checked_div(rhs).unwrap_or(Self::ZERO)
    }
}

/// Quantity represents a quantity value in the order book.
///
/// Quantities can be added, subtracted, and compared using checked arithmetic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, BorshSerialize, BorshDeserialize, Default)]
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

    /// Checked addition. Returns `None` if overflow occurred.
    pub fn checked_add(self, rhs: Self) -> Option<Self> {
        self.0.checked_add(rhs.0).map(Self)
    }

    /// Checked subtraction. Returns `None` if underflow occurred.
    pub fn checked_sub(self, rhs: Self) -> Option<Self> {
        self.0.checked_sub(rhs.0).map(Self)
    }

    /// Checked multiplication with Price. Returns `None` if overflow occurred.
    pub fn checked_mul_price(self, price: Price) -> Option<u64> {
        self.0.checked_mul(price.into_u64())
    }

    /// Saturating multiplication with Price. Returns `u64::MAX` on overflow.
    pub fn saturating_mul_price(self, price: Price) -> u64 {
        self.0.saturating_mul(price.into_u64())
    }

    /// Saturating addition. Returns `Quantity::MAX` on overflow.
    pub fn saturating_add(self, rhs: Self) -> Self {
        Self(self.0.saturating_add(rhs.0))
    }

    /// Saturating subtraction. Returns `Quantity::ZERO` on underflow.
    pub fn saturating_sub(self, rhs: Self) -> Self {
        Self(self.0.saturating_sub(rhs.0))
    }

    /// Returns the minimum of self and other.
    pub fn min(self, other: Self) -> Self {
        Self(self.0.min(other.0))
    }

    /// Returns true if the quantity is zero.
    pub fn is_zero(self) -> bool {
        self.0 == 0
    }
}

impl PartialOrd for Quantity {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Quantity {
    fn cmp(&self, other: &Self) -> Ordering {
        self.0.cmp(&other.0)
    }
}

impl From<u64> for Quantity {
    fn from(value: u64) -> Self {
        Self(value)
    }
}

impl Add for Quantity {
    type Output = Self;

    fn add(self, rhs: Self) -> Self::Output {
        self.saturating_add(rhs)
    }
}

impl Sub for Quantity {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self::Output {
        self.saturating_sub(rhs)
    }
}

impl AddAssign for Quantity {
    fn add_assign(&mut self, rhs: Self) {
        *self = self.saturating_add(rhs);
    }
}

impl SubAssign for Quantity {
    fn sub_assign(&mut self, rhs: Self) {
        *self = self.saturating_sub(rhs);
    }
}

impl Mul<Price> for Quantity {
    type Output = u64;

    fn mul(self, rhs: Price) -> Self::Output {
        self.0.saturating_mul(rhs.into_u64())
    }
}

/// Side of an order (Bid or Ask)
#[derive(Debug, Clone, Copy, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub enum Side {
    Bid,
    Ask,
}

impl Side {
    pub fn is_bid(&self) -> bool {
        matches!(self, Side::Bid)
    }
}

/// Order type enum - represents the type of order (legacy)
#[derive(Debug, Clone, Copy, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
#[expect(
    non_camel_case_types,
    reason = "Legacy enum uses SCREAMING_SNAKE_CASE for compatibility"
)]
pub enum OrderType {
    LIMIT,
    MARKET,
    CANCEL,
    STOP_LIMIT,
    STOP_MARKET,
}

/// Enhanced order type with price information
#[derive(Debug, Clone, Copy, PartialEq, BorshSerialize, BorshDeserialize)]
pub enum EnhancedOrderType {
    Limit {
        price: Price,
    },
    Market,
    StopLimit {
        stop_price: Price,
        limit_price: Price,
    },
    StopMarket {
        stop_price: Price,
    },
    Cancel,
}

impl EnhancedOrderType {
    /// Convert to legacy format
    pub fn to_legacy(&self) -> OrderType {
        match self {
            EnhancedOrderType::Limit { .. } => OrderType::LIMIT,
            EnhancedOrderType::Market => OrderType::MARKET,
            EnhancedOrderType::Cancel => OrderType::CANCEL,
            EnhancedOrderType::StopLimit { .. } => OrderType::STOP_LIMIT,
            EnhancedOrderType::StopMarket { .. } => OrderType::STOP_MARKET,
        }
    }

    /// Get the price from the order type, if available
    pub fn get_price(&self) -> Option<Price> {
        match self {
            EnhancedOrderType::Limit { price } => Some(*price),
            EnhancedOrderType::StopLimit { limit_price, .. } => Some(*limit_price),
            EnhancedOrderType::Market
            | EnhancedOrderType::StopMarket { .. }
            | EnhancedOrderType::Cancel => None,
        }
    }
}

/// Order option enum - represents time-in-force and order options
#[derive(Debug, Clone, Copy, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub enum OrderOption {
    GTC, // Good Till Cancel
    ALO, // All or None
    IOC, // Immediate or Cancel
    TP,  // Take Profit
    SL,  // Stop Loss
}

/// Unique identifier for an order
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, BorshSerialize, BorshDeserialize)]
pub struct OrderId {
    pub id: u64,
    pub balance_manager_id: GvmComponentId,
}

impl OrderId {
    /// Returns the order ID as a u64.
    pub fn id(&self) -> u64 {
        self.id
    }

    pub fn new(id: u64, balance_manager_id: GvmComponentId) -> Self {
        OrderId {
            id,
            balance_manager_id,
        }
    }
}

/// Order request - represents an order request sent to the book
#[derive(Debug, Clone, BorshSerialize, BorshDeserialize)]
pub struct OrderRequest {
    pub id: OrderId,
    pub owner: GvmComponentId,
    pub balance_manager_id: GvmComponentId,
    pub side: Side,
    pub quantity: Quantity,
    pub order_type: EnhancedOrderType,
    pub option: OrderOption,
    pub timestamp: i64,
    pub base_token_holder: Option<GvmComponentId>,
    pub quote_token_holder: Option<GvmComponentId>,
}

/// Data carried by `BookNotification::OrderMatched`.
#[derive(Debug, Clone, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct OrderMatchedData {
    /// The side of the order that locked assets (Bid locks quote, Ask locks base)
    pub side: Side,
    pub other_balance_manager_id: GvmComponentId,
    pub other_balance_manager_token_holder: GvmComponentId,
    /// The asset contract to transfer (base or quote asset)
    pub asset_contract: GvmContract,
    /// The amount to transfer. For quote assets, this is quantity * price.
    /// For base assets, this is just the quantity.
    pub amount: u64,
    pub price: Price,
}

/// Notification message types sent from book to account
#[derive(Debug, Clone, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub enum BookNotification {
    CancelSucceeded,
    CancelFailed,
    OrderMatched(Box<OrderMatchedData>),
}
