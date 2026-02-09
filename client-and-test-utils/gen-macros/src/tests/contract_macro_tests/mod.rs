//! Protocol macro tests - organized by topic
//!
//! This module contains comprehensive tests for the protocol macro, split into
//! focused sub-modules for better organization and maintainability.

mod callback_conversion;
mod client_generation;
mod component_extraction;
mod contract_refs;
mod error_cases;
mod gas_configuration;
mod integration;
mod router_generation;

use syn::{ItemMod, parse_quote};

/// Helper: Create a standard root test module with various function types
pub(crate) fn create_root_test_module() -> ItemMod {
    parse_quote! {
        pub mod root {
            use genie::{deploy, view, entry, private, public};
            use genie::Result;

            pub struct RootContract;

            impl RootContract {
                #[deploy]
                pub async fn deploy(name: String, initial_supply: u64) -> Result<Self> {
                    Ok(Self)
                }

                #[view]
                pub fn get_balance() -> Result<u64> {
                    Ok(0)
                }

                #[public]
                pub fn generic_entry() -> Result<String> {
                    Ok("entry".to_string())
                }

                #[private]
                pub async fn internal_call(value: u32) -> Result<()> {
                    Ok(())
                }
            }
        }
    }
}

/// Helper: Create a standard user test module
pub(crate) fn create_user_test_module() -> ItemMod {
    parse_quote! {
        pub mod user {
            use genie::{install, view, owner, public};
            use genie::Result;

            pub struct User;

            impl User {
                #[install]
                pub async fn install(
                    _installation_return_value: (),
                ) -> Result<Self> {
                    Ok(Self)
                }

                #[view]
                pub fn get_info() -> Result<String> {
                    Ok("info".to_string())
                }

                #[owner]
                pub fn transfer(amount: u64, recipient: String) -> Result<()> {
                    Ok(())
                }

                #[public]
                pub async fn public_action(data: Vec<u8>) -> Result<bool> {
                    Ok(true)
                }
            }
        }
    }
}
