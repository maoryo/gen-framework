#![no_std]

//! # Storage Operations Test Contract
//!
//! This crate contains a test contract demonstrating storage operations including
//! load/save functionality to persistent storage.

extern crate alloc;

use genie::contract;

/// Implementation of the storage operations protocol
///
/// Provides the simplest possible implementation demonstrating basic contract functionality.
/// This serves as a minimal example and regression test for the contract system.
#[contract]
pub mod storage_operations {
    /// Root role implementation for storage operations functionality
    pub mod root {
        use alloc::string::String;
        use genie::prelude::{Debug, Storage};
        use genie::{Result, deploy, view};

        // TODO: support implementing protocol defined in a different contract
        // https://linear.app/genlabs/issue/GF-230/support-implementing-protocol-defined-in-a-different-contract

        /// Root implementation struct for storage operations
        pub struct StorageOperations;

        impl StorageOperations {
            #[view]
            pub fn hello_world() -> Result<String> {
                let message = Storage::load::<String>()?;
                Debug::log(&message);
                Ok(message)
            }

            /// Deploys the storage operations system
            ///
            /// This is a minimal deployment that does nothing except return Ok
            #[deploy]
            pub async fn deploy(reply: String) -> Result<Self> {
                Storage::save(reply)?;
                Ok(Self)
            }
        }
    }
}
