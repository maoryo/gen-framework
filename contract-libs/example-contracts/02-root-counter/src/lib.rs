// ============================================================================
// Step 2: Root Counter — State, Views, and Access Control
// ============================================================================
//
// WHAT'S NEW IN THIS STEP:
//   - Struct fields as persistent state (auto-loaded & auto-saved)
//   - `#[view]`   — read-only method, anyone can call, takes `&self`
//   - `#[public]`  — read-write method, anyone can call, takes `&mut self`
//   - `#[owner]`   — read-write method, only the component owner can call
//
// HOW STATE WORKS:
//   Every field on your component struct is automatically serialized (via Borsh)
//   to on-chain storage after each method returns, and deserialized before the
//   next method call. You never call save/load — just use your fields normally.
//
// ACCESS CONTROL:
//   - `#[view]`   → Anyone can read. No state mutation. Think "getter".
//   - `#[public]`  → Anyone can call. State mutation allowed. Think "public API".
//   - `#[owner]`   → Only the entity owner can call. Think "admin method".
// ============================================================================

#![no_std]

extern crate alloc;
use genie::contract;

#[contract]
pub mod root_counter {
    pub mod root {
        use genie::{Result, deploy, owner, public, view};

        pub struct RootCounter {
            // This field is auto-persisted. After deploy() sets it to 0,
            // every subsequent method call will load the latest value.
            counter: u64,
        }

        impl RootCounter {
            #[deploy]
            pub async fn deploy() -> Result<Self> {
                Ok(Self { counter: 0 })
            }

            // `#[view]` — read-only, takes `&self`. Cannot modify state.
            #[view]
            pub fn get_counter(&self) -> Result<u64> {
                Ok(self.counter)
            }

            // `#[public]` — anyone can call this. Takes `&mut self` to modify state.
            #[public]
            pub fn increment(&mut self) -> Result<u64> {
                self.counter = self.counter.saturating_add(1);
                Ok(self.counter)
            }

            // `#[owner]` — restricted to the entity owner. Good for admin functions
            // like resetting state or changing configuration.
            #[owner]
            pub fn reset(&mut self) -> Result<u64> {
                self.counter = 0;
                Ok(self.counter)
            }
        }
    }
}
