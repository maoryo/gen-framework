//! Order book implementation for the CLOB system
//!
//! This module provides the core order book logic including order insertion,
//! matching, cancellation, and removal operations.

use crate::order_types::{
    EnhancedOrderType, OrderId, OrderOption, OrderRequest, OrderType, Price, Quantity,
};
use alloc::vec::Vec;
use borsh::{BorshDeserialize, BorshSerialize};
use core::cmp::Ordering;
use genie::{GvmComponentId, GvmContract};

/// Order struct - represents a single order in the order book
#[derive(Debug, Clone, BorshSerialize, BorshDeserialize)]
pub struct Order {
    pub order_id: OrderId,
    pub order_type: OrderType,
    pub option: OrderOption,
    pub is_bid: bool,
    pub price: Price,
    pub quantity: Quantity,
    pub timestamp: i64,
    pub balance_manager_key: GvmComponentId, // Balance Manager ID for P2P transfers
    pub clob_account_id: GvmComponentId,     // CLOB account ID for sending notifications
    // Token holder IDs for P2P transfers
    pub base_token_holder: Option<GvmComponentId>, // Balance Manager's base token holder
    pub quote_token_holder: Option<GvmComponentId>, // Balance Manager's quote token holder
    // Additional fields for stop orders
    pub stop_price: Option<Price>,
    pub limit_price: Option<Price>,
}

impl Order {
    /// Create an Order from an OrderRequest
    pub fn from_request(request: OrderRequest) -> Self {
        let price = match request.order_type {
            EnhancedOrderType::Limit { price } => price,
            EnhancedOrderType::Market => Price::ZERO,
            EnhancedOrderType::StopLimit { limit_price, .. } => limit_price,
            EnhancedOrderType::StopMarket { .. } => Price::ZERO,
            EnhancedOrderType::Cancel => Price::ZERO,
        };

        let order_type = request.order_type.to_legacy();

        let (stop_price, limit_price) = match request.order_type {
            EnhancedOrderType::StopLimit {
                stop_price,
                limit_price,
            } => (Some(stop_price), Some(limit_price)),
            EnhancedOrderType::StopMarket { stop_price } => (Some(stop_price), None),
            _ => (None, None),
        };

        Order {
            order_id: request.id,
            order_type,
            option: request.option,
            is_bid: request.side.is_bid(),
            price,
            quantity: request.quantity,
            timestamp: request.timestamp,
            balance_manager_key: request.balance_manager_id, // Store Balance Manager ID for P2P transfers
            clob_account_id: request.owner, // Store CLOB account ID for sending notifications
            base_token_holder: request.base_token_holder, // Store for P2P transfers
            quote_token_holder: request.quote_token_holder, // Store for P2P transfers
            stop_price,
            limit_price,
        }
    }
}

/// Match information for market orders
#[derive(Debug, Clone, BorshSerialize, BorshDeserialize)]
pub struct MarketOrderMatch {
    pub market_order_id: OrderId,
    pub matched_order_id: OrderId,
    pub matched_quantity: Quantity,
    pub matched_price: Price,
    pub is_market_bid: bool,
    pub market_order_bm: GvmComponentId,  // Balance Manager ID
    pub matched_order_bm: GvmComponentId, // Balance Manager ID
    pub market_order_clob_account: GvmComponentId, // CLOB account ID for notifications
    pub matched_order_clob_account: GvmComponentId, // CLOB account ID for notifications
    // Token holders for P2P transfers
    pub market_order_base_token_holder: Option<GvmComponentId>,
    pub market_order_quote_token_holder: Option<GvmComponentId>,
    pub matched_order_base_token_holder: Option<GvmComponentId>,
    pub matched_order_quote_token_holder: Option<GvmComponentId>,
}

/// Match information for any order match
#[derive(Debug, Clone, BorshSerialize, BorshDeserialize)]
pub struct MatchInfo {
    pub bid_order_id: OrderId,
    pub ask_order_id: OrderId,
    pub bid_account: GvmComponentId,      // Balance Manager ID
    pub ask_account: GvmComponentId,      // Balance Manager ID
    pub bid_clob_account: GvmComponentId, // CLOB account ID for notifications
    pub ask_clob_account: GvmComponentId, // CLOB account ID for notifications
    pub quantity: Quantity,
    pub price: Price,
    // Token holders for P2P transfers
    pub bid_base_token_holder: Option<GvmComponentId>,
    pub bid_quote_token_holder: Option<GvmComponentId>,
    pub ask_base_token_holder: Option<GvmComponentId>,
    pub ask_quote_token_holder: Option<GvmComponentId>,
}

/// Stop order with metadata
#[derive(Debug, Clone, BorshSerialize, BorshDeserialize)]
struct StopOrder {
    order: Order,
    stop_price: Price,
    limit_price: Option<Price>,
}

/// Result of limit order matching, containing both match info and removed orders for compensation
#[derive(Debug, Clone)]
pub struct LimitMatchResult {
    /// Match information for sending notifications
    pub matches: Vec<MatchInfo>,
    /// Orders that were fully removed from the book (for compensation if notifications fail)
    pub removed_orders: Vec<Order>,
}

/// OrderBook - manages bids and asks, and handles order matching
#[derive(Debug, Clone, BorshSerialize, BorshDeserialize)]
pub struct OrderBook {
    // Trading pair
    base_asset: GvmContract,
    quote_asset: GvmContract,
    bids: Vec<Order>,
    asks: Vec<Order>,
    stop_orders: Vec<StopOrder>,
    last_trade_price: Option<Price>,
}

impl OrderBook {
    /// Create a new empty order book with trading pair
    pub fn new(base_asset: GvmContract, quote_asset: GvmContract) -> Self {
        OrderBook {
            base_asset,
            quote_asset,
            bids: Vec::new(),
            asks: Vec::new(),
            stop_orders: Vec::new(),
            last_trade_price: None,
        }
    }

    /// Get the base asset contract
    pub fn get_base_asset(&self) -> GvmContract {
        self.base_asset
    }

    /// Get the quote asset contract
    pub fn get_quote_asset(&self) -> GvmContract {
        self.quote_asset
    }

    /// Insert a new order into the book and trigger matching
    /// Returns (market_matches, limit_match_result) where:
    /// - market_matches: matches for market orders
    /// - limit_match_result: matches and removed orders for limit orders (for compensation if notifications fail)
    pub fn insert(&mut self, mut order: Order) -> (Vec<MarketOrderMatch>, LimitMatchResult) {
        // Handle market orders separately - they match immediately
        if order.order_type == OrderType::MARKET {
            let matches = self.match_market_order(order);
            // Update last trade price if there were matches
            if let Some(last_match) = matches.last() {
                self.last_trade_price = Some(last_match.matched_price);
            }
            // Check if any stop orders should be activated
            self.check_and_activate_stop_orders();
            return (
                matches,
                LimitMatchResult {
                    matches: Vec::new(),
                    removed_orders: Vec::new(),
                },
            );
        }

        // Handle stop orders - they need special handling
        // Note: Cancel orders are handled in receive_order method, not here
        if order.order_type == OrderType::STOP_LIMIT || order.order_type == OrderType::STOP_MARKET {
            let stop_price = order.stop_price.unwrap_or(order.price);
            let limit_price = if order.order_type == OrderType::STOP_LIMIT {
                order.limit_price.or(Some(order.price))
            } else {
                None
            };

            self.stop_orders.push(StopOrder {
                order,
                stop_price,
                limit_price,
            });

            // Check if stop orders should be activated based on current market state
            self.check_and_activate_stop_orders();
            return (
                Vec::new(),
                LimitMatchResult {
                    matches: Vec::new(),
                    removed_orders: Vec::new(),
                },
            );
        }

        // For limit orders: try matching first, then add unmatched portion to book
        let limit_match_result = self.try_match_limit_order(&mut order);

        // If order still has quantity remaining after matching, add it to the book
        if !order.quantity.is_zero() {
            if order.is_bid {
                self.insert_bid(order);
            } else {
                self.insert_ask(order);
            }
        }

        // Update last trade price if there were matches
        if let Some(last_match) = limit_match_result.matches.last() {
            self.last_trade_price = Some(last_match.price);
        }
        // Check if any stop orders should be activated after matching
        self.check_and_activate_stop_orders();
        (Vec::new(), limit_match_result)
    }

    /// Check stop orders and activate them if their stop conditions are met
    fn check_and_activate_stop_orders(&mut self) {
        let current_price = self.last_trade_price;
        if current_price.is_none() {
            // If we don't have a last trade price, try to infer from best bid/ask
            if let (Some(best_bid), Some(best_ask)) = (self.best_bid(), self.best_ask()) {
                // Use mid-price as approximation
                let mid_price = (best_bid.price + best_ask.price) / 2u64;
                self.last_trade_price = Some(mid_price);
            } else {
                return; // No price reference available
            }
        }

        let Some(price) = self.last_trade_price else {
            return;
        };
        let mut activated_orders = Vec::new();
        let mut remaining_stops = Vec::new();

        for stop_order in self.stop_orders.drain(..) {
            let should_activate = if stop_order.order.is_bid {
                // Stop buy: activates when price rises to or above stop_price
                price >= stop_order.stop_price
            } else {
                // Stop sell: activates when price falls to or below stop_price
                price <= stop_order.stop_price
            };

            if should_activate {
                // Convert stop order to active order
                let mut active_order = stop_order.order.clone();
                if let Some(limit_price) = stop_order.limit_price {
                    // Stop-limit: becomes a limit order at limit_price
                    active_order.order_type = OrderType::LIMIT;
                    active_order.price = limit_price;
                } else {
                    // Stop-market: becomes a market order
                    active_order.order_type = OrderType::MARKET;
                    active_order.price = Price::ZERO;
                }
                activated_orders.push(active_order);
            } else {
                // Keep as stop order
                remaining_stops.push(stop_order);
            }
        }

        self.stop_orders = remaining_stops;

        // Process activated orders (call internal methods to avoid recursion)
        for activated_order in activated_orders {
            if activated_order.order_type == OrderType::MARKET {
                let matches = self.match_market_order(activated_order);
                if let Some(last_match) = matches.last() {
                    self.last_trade_price = Some(last_match.matched_price);
                }
            } else {
                // Limit order
                if activated_order.is_bid {
                    self.insert_bid(activated_order);
                } else {
                    self.insert_ask(activated_order);
                }
                let matches = self.match_orders();
                if let Some(last_match) = matches.last() {
                    self.last_trade_price = Some(last_match.price);
                }
            }
        }
    }

    /// Try to match a limit order against existing orders in the book
    /// This is called before adding a new limit order to the book
    /// Modifies the order's quantity to reflect what remains after matching
    /// Returns LimitMatchResult containing match info and removed orders for compensation
    fn try_match_limit_order(&mut self, order: &mut Order) -> LimitMatchResult {
        let mut matches = Vec::new();
        let mut removed_orders = Vec::new();

        if order.is_bid {
            // Bid limit order: try to match with existing asks
            while !self.asks.is_empty() && !order.quantity.is_zero() {
                let lowest_ask = &self.asks[0];

                // Check if bid price >= ask price (can match)
                if order.price >= lowest_ask.price {
                    let ask_qty = lowest_ask.quantity;
                    let match_qty = order.quantity.min(ask_qty);
                    let match_price = lowest_ask.price; // Match at ask price

                    // Record match info
                    matches.push(MatchInfo {
                        bid_order_id: order.order_id,
                        ask_order_id: lowest_ask.order_id,
                        bid_account: order.balance_manager_key,
                        ask_account: lowest_ask.balance_manager_key,
                        bid_clob_account: order.clob_account_id,
                        ask_clob_account: lowest_ask.clob_account_id,
                        quantity: match_qty,
                        price: match_price,
                        bid_base_token_holder: order.base_token_holder,
                        bid_quote_token_holder: order.quote_token_holder,
                        ask_base_token_holder: lowest_ask.base_token_holder,
                        ask_quote_token_holder: lowest_ask.quote_token_holder,
                    });

                    // Remove or modify the ask
                    if match_qty >= ask_qty {
                        // Save the removed order for potential compensation
                        removed_orders.push(self.asks.remove(0));
                    } else {
                        self.asks[0].quantity = self.asks[0].quantity.saturating_sub(match_qty);
                    }

                    // Update remaining order quantity
                    order.quantity = order.quantity.saturating_sub(match_qty);

                    // Update last trade price
                    self.last_trade_price = Some(match_price);
                } else {
                    // No more matches possible (bid price < ask price)
                    break;
                }
            }
        } else {
            // Ask limit order: try to match with existing bids
            while !self.bids.is_empty() && !order.quantity.is_zero() {
                let highest_bid = &self.bids[0];

                // Check if ask price <= bid price (can match)
                if order.price <= highest_bid.price {
                    let bid_qty = highest_bid.quantity;
                    let match_qty = order.quantity.min(bid_qty);
                    let match_price = highest_bid.price; // Match at bid price

                    // Record match info
                    matches.push(MatchInfo {
                        bid_order_id: highest_bid.order_id,
                        ask_order_id: order.order_id,
                        bid_account: highest_bid.balance_manager_key,
                        ask_account: order.balance_manager_key,
                        bid_clob_account: highest_bid.clob_account_id,
                        ask_clob_account: order.clob_account_id,
                        quantity: match_qty,
                        price: match_price,
                        bid_base_token_holder: highest_bid.base_token_holder,
                        bid_quote_token_holder: highest_bid.quote_token_holder,
                        ask_base_token_holder: order.base_token_holder,
                        ask_quote_token_holder: order.quote_token_holder,
                    });

                    // Remove or modify the bid
                    if match_qty >= bid_qty {
                        // Save the removed order for potential compensation
                        removed_orders.push(self.bids.remove(0));
                    } else {
                        self.bids[0].quantity = self.bids[0].quantity.saturating_sub(match_qty);
                    }

                    // Update remaining order quantity
                    order.quantity = order.quantity.saturating_sub(match_qty);

                    // Update last trade price
                    self.last_trade_price = Some(match_price);
                } else {
                    // No more matches possible (ask price > bid price)
                    break;
                }
            }
        }

        LimitMatchResult {
            matches,
            removed_orders,
        }
    }

    /// Match orders - checks if highest bid >= lowest ask
    /// Returns vector of match information
    fn match_orders(&mut self) -> Vec<MatchInfo> {
        let mut matches = Vec::new();
        while !self.bids.is_empty() && !self.asks.is_empty() {
            // Get highest bid (first in bids list)
            let highest_bid = &self.bids[0];
            // Get lowest ask (first in asks list)
            let lowest_ask = &self.asks[0];

            // Check if there's a match: highest bid >= lowest ask
            if highest_bid.price >= lowest_ask.price {
                // Calculate quantities to match
                let bid_qty = highest_bid.quantity;
                let ask_qty = lowest_ask.quantity;
                let match_qty = bid_qty.min(ask_qty);
                let match_price = lowest_ask.price; // Match at ask price (standard CLOB)

                // Record match info
                matches.push(MatchInfo {
                    bid_order_id: highest_bid.order_id,
                    ask_order_id: lowest_ask.order_id,
                    bid_account: highest_bid.balance_manager_key,
                    ask_account: lowest_ask.balance_manager_key,
                    bid_clob_account: highest_bid.clob_account_id,
                    ask_clob_account: lowest_ask.clob_account_id,
                    quantity: match_qty,
                    price: match_price,
                    bid_base_token_holder: highest_bid.base_token_holder,
                    bid_quote_token_holder: highest_bid.quote_token_holder,
                    ask_base_token_holder: lowest_ask.base_token_holder,
                    ask_quote_token_holder: lowest_ask.quote_token_holder,
                });

                // Remove or modify orders based on quantities
                self.remove_or_modify(match_qty);

                // Update last trade price
                self.last_trade_price = Some(match_price);
            } else {
                // No more matches possible
                break;
            }
        }
        matches
    }

    /// Insert a bid order maintaining sorted order (price descending, then timestamp ascending)
    fn insert_bid(&mut self, order: Order) {
        let pos = self
            .bids
            .binary_search_by(|o| {
                match o.price.cmp(&order.price) {
                    Ordering::Greater => Ordering::Less, // o comes before order
                    Ordering::Less => Ordering::Greater, // o comes after order
                    Ordering::Equal => o.timestamp.cmp(&order.timestamp), // earlier timestamp first
                }
            })
            .unwrap_or_else(|e| e);
        self.bids.insert(pos, order);
    }

    /// Insert an ask order maintaining sorted order (price ascending, then timestamp ascending)
    fn insert_ask(&mut self, order: Order) {
        let pos = self
            .asks
            .binary_search_by(|o| {
                match o.price.cmp(&order.price) {
                    Ordering::Less => Ordering::Less, // o should come before order
                    Ordering::Greater => Ordering::Greater, // order should come before o
                    Ordering::Equal => order.timestamp.cmp(&o.timestamp), // earlier timestamp first
                }
            })
            .unwrap_or_else(|e| e);
        self.asks.insert(pos, order);
    }

    /// Handle market order matching
    /// Returns a vector of matches that occurred
    fn match_market_order(&mut self, mut order: Order) -> Vec<MarketOrderMatch> {
        let mut matches = Vec::new();

        if order.is_bid {
            // Buy market order: match with lowest ask (first ask)
            while !self.asks.is_empty() && !order.quantity.is_zero() {
                let ask = self.asks[0].clone();
                let lowest_ask_qty = ask.quantity;
                let match_qty = order.quantity.min(lowest_ask_qty);
                let match_price = ask.price; // Market buy pays the ask price

                // Record the match
                matches.push(MarketOrderMatch {
                    market_order_id: order.order_id,
                    matched_order_id: ask.order_id,
                    matched_quantity: match_qty,
                    matched_price: match_price,
                    is_market_bid: true,
                    market_order_bm: order.balance_manager_key,
                    matched_order_bm: ask.balance_manager_key,
                    market_order_clob_account: order.clob_account_id,
                    matched_order_clob_account: ask.clob_account_id,
                    market_order_base_token_holder: order.base_token_holder,
                    market_order_quote_token_holder: order.quote_token_holder,
                    matched_order_base_token_holder: ask.base_token_holder,
                    matched_order_quote_token_holder: ask.quote_token_holder,
                });

                // Remove or modify the ask
                if match_qty >= lowest_ask_qty {
                    self.asks.remove(0);
                } else {
                    self.asks[0].quantity = self.asks[0].quantity.saturating_sub(match_qty);
                }

                // Update remaining market order quantity
                order.quantity = order.quantity.saturating_sub(match_qty);
            }
        } else {
            // Sell market order: match with highest bid (first bid)
            while !self.bids.is_empty() && !order.quantity.is_zero() {
                let bid = self.bids[0].clone();
                let highest_bid_qty = bid.quantity;
                let match_qty = order.quantity.min(highest_bid_qty);
                let match_price = bid.price; // Market sell gets the bid price

                // Record the match
                matches.push(MarketOrderMatch {
                    market_order_id: order.order_id,
                    matched_order_id: bid.order_id,
                    matched_quantity: match_qty,
                    matched_price: match_price,
                    is_market_bid: false,
                    market_order_bm: order.balance_manager_key,
                    matched_order_bm: bid.balance_manager_key,
                    market_order_clob_account: order.clob_account_id,
                    matched_order_clob_account: bid.clob_account_id,
                    market_order_base_token_holder: order.base_token_holder,
                    market_order_quote_token_holder: order.quote_token_holder,
                    matched_order_base_token_holder: bid.base_token_holder,
                    matched_order_quote_token_holder: bid.quote_token_holder,
                });

                // Remove or modify the bid
                if match_qty >= highest_bid_qty {
                    self.bids.remove(0);
                } else {
                    self.bids[0].quantity = self.bids[0].quantity.saturating_sub(match_qty);
                }

                // Update remaining market order quantity
                order.quantity = order.quantity.saturating_sub(match_qty);
            }
        }

        matches
    }

    /// Remove or modify orders based on matched quantity
    fn remove_or_modify(&mut self, match_quantity: Quantity) {
        if self.bids.is_empty() || self.asks.is_empty() {
            return;
        }

        let bid_qty = self.bids[0].quantity;
        let ask_qty = self.asks[0].quantity;

        // Remove bid if fully matched, otherwise modify quantity
        if match_quantity >= bid_qty {
            self.bids.remove(0);
        } else {
            self.bids[0].quantity = self.bids[0].quantity.saturating_sub(match_quantity);
        }

        // Remove ask if fully matched, otherwise modify quantity
        if match_quantity >= ask_qty {
            self.asks.remove(0);
        } else {
            self.asks[0].quantity = self.asks[0].quantity.saturating_sub(match_quantity);
        }
    }

    /// Remove order by order_id (used for cancel orders and explicit removal)
    /// Removes from bids, asks, and stop orders
    pub fn remove_by_id(&mut self, order_id: OrderId) {
        self.bids.retain(|o| o.order_id != order_id);
        self.asks.retain(|o| o.order_id != order_id);
        // Also remove from stop orders if present
        self.stop_orders.retain(|so| so.order.order_id != order_id);
    }

    /// Get the current best bid (highest bid price)
    pub fn best_bid(&self) -> Option<&Order> {
        self.bids.first()
    }

    /// Get the current best ask (lowest ask price)
    pub fn best_ask(&self) -> Option<&Order> {
        self.asks.first()
    }

    /// Get all bids (for debugging/testing)
    pub fn get_bids(&self) -> &Vec<Order> {
        &self.bids
    }

    /// Get all asks (for debugging/testing)
    pub fn get_asks(&self) -> &Vec<Order> {
        &self.asks
    }

    /// Restore a limit order to the book (used for compensation after failed notifications)
    ///
    /// This method adds an order back to the appropriate side of the book,
    /// maintaining proper price-time priority ordering.
    ///
    /// # Arguments
    ///
    /// * `order` - The order to restore
    pub fn restore_order(&mut self, order: Order) {
        if order.is_bid {
            self.insert_bid(order);
        } else {
            self.insert_ask(order);
        }
    }
}
