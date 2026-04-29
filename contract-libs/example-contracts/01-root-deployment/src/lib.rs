// ============================================================================
// Step 1: Root Deployment — The Bare Minimum Contract
// ============================================================================
//
// WHAT'S NEW IN THIS STEP:
//   - `#[contract]` macro — wraps your entire contract module
//   - `#[deploy]`    — marks the constructor called once when the contract is deployed
//   - `pub mod root`  — every contract must have exactly one root component
//
// A Gen smart contract is a collection of *components* grouped under a single
// `#[contract]` module. The root component is special: it is created at deploy
// time and there is always exactly one instance (index 0).
//
// This contract does nothing — it exists only to show the absolute minimum
// structure. Every contract you write will start from this skeleton.
// ============================================================================

#![no_std]

extern crate alloc;
use genie::contract;

#[contract]
pub mod root_deployment {
    // Every contract needs a `root` module with a struct that has a `#[deploy]` method.
    pub mod root {
        use genie::{Result, deploy};

        // The root component struct. Fields here are automatically persisted
        // to on-chain storage and reloaded before every method call.
        pub struct RootDeployment;

        impl RootDeployment {
            // `#[deploy]` is called exactly once, when the contract is first deployed.
            // It must be `async`, return `Result<Self>`, and live on the root component.
            #[deploy]
            pub async fn deploy() -> Result<Self> {
                Ok(Self)
            }
        }
    }
}
