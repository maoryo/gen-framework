#![no_std]

//! # Root Deployment Test Contract
//!
//! This crate contains a minimal test contract for testing root deployment.
//! It demonstrates basic contract functionality with only a root role that returns "Hello World".

extern crate alloc;

use genie::contract;

/// Implementation of the root deployment contract
///
/// Provides the simplest possible implementation demonstrating basic contract functionality.
/// This serves as a minimal example and regression test for the contract system.
#[contract]
pub mod root_deployment {
    pub mod root {
        use alloc::string::{String, ToString};
        use genie::{Result, deploy, view};

        pub struct RootDeployment;

        impl RootDeployment {
            #[view]
            pub fn hello_world() -> Result<String> {
                Ok("hello world".to_string())
            }

            #[deploy]
            pub async fn deploy() -> Result<Self> {
                Ok(Self)
            }
        }
    }
}
