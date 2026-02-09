#![no_std]

//! # Typed Events Test Contract
//!
//! This crate contains a test contract demonstrating typed event emission
//! using the `#[event_type]` attribute macro and `Event::emit()`.

extern crate alloc;

mod events;

use genie::contract;

/// Implementation of the typed events test contract
#[contract]
pub mod typed_events {
    /// Root role implementation for typed events functionality
    pub mod root {
        use alloc::string::String;
        use genie::prelude::Event;
        use genie::{Result, deploy, event_type, public, view};

        // Import event from external file to test cross-file scanning
        use crate::events::CounterIncremented;

        /// A nested struct used within events to demonstrate complex event types
        #[derive(borsh::BorshSerialize, Clone)]
        pub struct Metadata {
            pub timestamp: u64,
            pub actor: String,
        }

        /// A typed event representing a value change
        /// Note: #[event_type] automatically derives BorshSerialize
        #[event_type]
        pub struct ValueChanged {
            pub old_value: u64,
            pub new_value: u64,
            pub message: String,
        }

        /// A typed event with a nested struct to demonstrate complex event schemas
        #[event_type]
        pub struct ValueChangedWithMetadata {
            pub old_value: u64,
            pub new_value: u64,
            pub metadata: Metadata,
        }

        /// A unit struct event - useful for signaling without data
        #[event_type]
        pub struct ContractInitialized;

        /// A tuple struct event - useful for simple single-value events
        #[event_type]
        pub struct OperationCompleted(pub u64);

        /// Root implementation struct for typed events
        pub struct TypedEvents {
            counter: u64,
        }

        impl TypedEvents {
            /// Returns the current counter value
            #[view]
            pub fn get_counter(&self) -> Result<u64> {
                Ok(self.counter)
            }

            /// Increments the counter and emits various typed events
            #[public]
            pub fn increment(&mut self) -> Result<u64> {
                let old_value = self.counter;
                self.counter = self.counter.saturating_add(1);

                // Emit typed event using instance method (preferred, no import needed)
                CounterIncremented {
                    counter: self.counter,
                }
                .emit();

                // Emit a value changed event using Event::emit() (also valid)
                Event::emit(&ValueChanged {
                    old_value,
                    new_value: self.counter,
                    message: String::from("Counter incremented"),
                });

                // Emit a typed event with nested struct using instance method
                ValueChangedWithMetadata {
                    old_value,
                    new_value: self.counter,
                    metadata: Metadata {
                        timestamp: 1234567890,
                        actor: String::from("test_user"),
                    },
                }
                .emit();

                Ok(self.counter)
            }

            /// Demonstrates different event emission methods including unit and tuple structs
            #[public]
            pub fn emit_various_events(&self) -> Result<()> {
                // 1. Typed event using instance method (preferred, no import needed)
                CounterIncremented {
                    counter: self.counter,
                }
                .emit();

                // 2. Typed event using Event::emit() (also valid)
                Event::emit(&CounterIncremented {
                    counter: self.counter,
                });

                // 3. Unit struct event - no data, just signals an occurrence
                ContractInitialized.emit();

                // 4. Tuple struct event - simple single-value wrapper
                OperationCompleted(self.counter).emit();

                Ok(())
            }

            /// Deploys the typed events contract
            #[deploy]
            pub async fn deploy() -> Result<Self> {
                Ok(Self { counter: 0 })
            }
        }
    }
}
