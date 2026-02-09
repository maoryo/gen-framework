//! Event type definitions for the typed-events test contract.
//!
//! This file tests that event type scanning works for events defined in external files.

use genie::event_type;

/// A typed event for simple counter increments.
///
/// This event is defined in a separate file to test that `cargo-genie`
/// correctly scans for `#[event_type]` attributes across all source files.
#[event_type]
pub(crate) struct CounterIncremented {
    pub counter: u64,
}
