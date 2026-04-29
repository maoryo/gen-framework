#![no_std]

//! # Token Mock Test Contract
//!
//! A simple mock token contract used as a reference target for testing the
//! contract reference system (provider-declares-everything architecture).
//!
//! All contract reference declarations live in this provider's `Cargo.toml`:
//! - `[package.metadata.genie]` declares the implementation `code_id`
//! - `[package.metadata.genie.instances]` declares named instances (alpha, beta)
//! - mocked-runtime tests pin those references to explicit fixture signer keys
//!
//! The `#[contract]` macro generates `instance` and `implementation` modules:
//! - `instance::Alpha`, `instance::Beta` - Validated instance references (contract addresses)
//! - `instance::alpha::Root`, `instance::alpha::Holder` - Alpha instance component types
//! - `instance::beta::Root`, `instance::beta::Holder` - Beta instance component types
//! - `implementation::Implementation` - Validated implementation reference (code_id)
//! - `implementation::Root`, `implementation::Holder` - Implementation component types
//!
//! Consumer contracts (like `contract-refs`) import from `token_mock::instance`
//! and `token_mock::implementation`.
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
                    balance: AmountInSubunits::new(0),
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
