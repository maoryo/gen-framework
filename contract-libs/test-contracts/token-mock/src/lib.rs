#![no_std]

//! # Token Mock Test Contract
//!
//! A simple mock token contract used as a reference target for testing the
//! contract reference system.
//!
//! **Note:** Contract reference types (`Alpha`, `Beta`, `Implementation`) are NOT
//! declared in this contract's Cargo.toml. Instead, **consumer contracts** (like
//! `pool-consumer`) declare references to token-mock in their own manifests under
//! `[package.metadata.genie.contract-refs.token-mock]`. The consumer's `#[contract]`
//! macro then generates the validated wrapper types locally.
//!
//! See `pool-consumer` for an example of how to declare and use contract references.
extern crate alloc;
use genie::contract;

/// A simple token mock contract for testing contract references.
#[contract]
pub mod token_mock {
    pub mod root {
        use genie::{GvmComponentId, Result, deploy, installation_request, view};

        /// Root component for the token mock.
        pub struct TokenMockRoot;

        impl TokenMockRoot {
            /// Called when a component requests installation.
            #[installation_request]
            pub async fn installation_request(
                &mut self,
                _component_type: TokenMockComponents,
            ) -> Result<()> {
                Ok(())
            }

            /// Deploy the token mock contract.
            #[deploy]
            pub async fn deploy() -> Result<Self> {
                Ok(Self)
            }

            /// Get the current component ID.
            #[view]
            pub fn get_self_id() -> Result<GvmComponentId> {
                let ctx = Self::context();
                Ok(ctx.to)
            }
        }
    }

    pub mod holder {
        use genie::{AmountInSubunits, GvmComponentId, Result, install, view};

        /// A simple holder component for testing.
        pub struct TokenMockHolder {
            balance: AmountInSubunits,
        }

        impl TokenMockHolder {
            /// Install the holder component.
            #[install]
            pub async fn install(_installation_return_value: ()) -> Result<Self> {
                Ok(Self {
                    balance: AmountInSubunits(0),
                })
            }

            /// Get the balance.
            #[view]
            pub fn get_balance(&self) -> Result<AmountInSubunits> {
                Ok(self.balance)
            }

            /// Get the current component ID.
            #[view]
            pub fn get_self_id() -> Result<GvmComponentId> {
                let ctx = Self::context();
                Ok(ctx.to)
            }
        }
    }
}
