#![no_std]

extern crate alloc;

use genie::contract;

#[contract]
pub mod permission_tests {
    pub mod root {
        use super::PermissionTestsClient;
        use alloc::format;
        use alloc::string::{String, ToString};
        use fungible_token::FungibleTokenClient;
        use genie::prelude::{Component, Debug, Storage};
        use genie::{
            GvmComponentId, Result, StorageKey, deploy, error_type, installation_request, owner,
            private, public, view,
        };

        const LAST_CALLER_KEY: &[u8] = b"last_caller";
        const CALL_COUNT_KEY: &[u8] = b"call_count";

        #[error_type]
        pub enum PermissionTestError {
            #[error("Install call succeeded unexpectedly")]
            InstallCallSucceeded,
            #[error("Expected error: {message}")]
            ExpectedError { message: String },
        }

        pub struct PermissionTestRoot;

        impl PermissionTestRoot {
            #[deploy]
            pub async fn deploy() -> Result<Self> {
                Ok(Self)
            }

            /// Called when a component requests installation.
            #[installation_request]
            pub async fn installation_request(
                &mut self,
                _component_type: PermissionTestsComponents,
            ) -> Result<()> {
                Ok(())
            }

            /// Public entry point - callable by anyone.
            #[public]
            pub fn public_entry() -> Result<String> {
                let caller = Component::current_operation_context();
                Debug::log(format!("public_entry called by: {:?}", caller.from));
                Storage::save_by_key(
                    StorageKey::from(LAST_CALLER_KEY),
                    format!("public:{:?}", caller.from),
                )?;
                increment_call_count()?;
                Ok("public_entry succeeded".to_string())
            }

            /// Owner-only entry point - only callable by the component's owner.
            #[owner]
            pub fn owner_entry() -> Result<String> {
                let caller = Component::current_operation_context();
                Debug::log(format!("owner_entry called by: {:?}", caller.from));
                Storage::save_by_key(
                    StorageKey::from(LAST_CALLER_KEY),
                    format!("owner:{:?}", caller.from),
                )?;
                increment_call_count()?;
                Ok("owner_entry succeeded".to_string())
            }

            /// Private entry point - only callable by components in the same contract.
            #[private]
            pub fn private_entry() -> Result<String> {
                let caller = Component::current_operation_context();
                Debug::log(format!("private_entry called by: {:?}", caller.from));
                Storage::save_by_key(
                    StorageKey::from(LAST_CALLER_KEY),
                    format!("private:{:?}", caller.from),
                )?;
                increment_call_count()?;
                Ok("private_entry succeeded".to_string())
            }

            /// Owner-only entry point that calls helper_private_entry on a helper component.
            /// This tests that private works when called from within the same contract.
            #[owner]
            pub fn call_private_on_helper(helper_component_id: GvmComponentId) -> Result<()> {
                Debug::log(format!(
                    "Calling helper_private_entry on helper component: {helper_component_id:?}"
                ));

                let client = PermissionTestsClient::new(helper_component_id);
                let result = client.helper.local.helper_private_entry();

                match result {
                    Ok(msg) => {
                        Debug::log(format!("helper_private_entry succeeded: {msg}"));
                        Storage::save_by_key(
                            StorageKey::from(LAST_CALLER_KEY),
                            "private_internal_succeeded".to_string(),
                        )?;
                        Ok(())
                    }
                    Err(err) => {
                        Debug::log(format!("helper_private_entry failed: {err:?}"));
                        Storage::save_by_key(
                            StorageKey::from(LAST_CALLER_KEY),
                            format!("private_internal_failed:{err:?}"),
                        )?;
                        Err(err.into())
                    }
                }
            }

            /// Attempts to call an owner function (transfer_same_entity) on a fungible token holder
            /// that this contract does NOT own. This should fail with a permission error.
            #[owner]
            pub fn try_call_owner_on_non_owned_holder(
                holder_id: GvmComponentId,
                amount: u128,
                recipient_id: GvmComponentId,
            ) -> Result<()> {
                Debug::log(format!(
                    "Attempting to call owner transfer_same_entity on non-owned holder: {holder_id:?}"
                ));

                let holder_client = FungibleTokenClient::new(holder_id);

                // Try to call the holder's transfer_same_entity - this is #[owner]
                // If we're not the owner, this should fail with a permission error
                let result = holder_client
                    .holder
                    .local
                    .transfer_same_entity(genie::AmountInSubunits::new(amount), recipient_id);

                match result {
                    Ok(_) => {
                        Debug::log(
                            "transfer_same_entity call succeeded - this may or may not be expected",
                        );
                        Storage::save_by_key(
                            StorageKey::from(LAST_CALLER_KEY),
                            "owner_succeeded".to_string(),
                        )?;
                        Ok(())
                    }
                    Err(err) => {
                        Debug::log(format!(
                            "transfer_same_entity call failed as expected: {err:?}"
                        ));
                        Storage::save_by_key(
                            StorageKey::from(LAST_CALLER_KEY),
                            format!("owner_blocked:{err:?}"),
                        )?;
                        Err(err.into())
                    }
                }
            }

            /// Attempts to call an owner function (transfer_same_entity) on a fungible token holder
            /// that this contract DOES own. This should succeed.
            #[owner]
            pub fn try_call_owner_on_owned_holder(
                holder_id: GvmComponentId,
                amount: u128,
                recipient_id: GvmComponentId,
            ) -> Result<()> {
                Debug::log(format!(
                    "Attempting to call owner transfer_same_entity on owned holder: {holder_id:?}"
                ));

                let holder_client = FungibleTokenClient::new(holder_id);

                // Since we own this holder, transfer_same_entity should succeed
                let result = holder_client
                    .holder
                    .local
                    .transfer_same_entity(genie::AmountInSubunits::new(amount), recipient_id);

                match result {
                    Ok(_) => {
                        Debug::log("transfer_same_entity succeeded as expected");
                        Storage::save_by_key(
                            StorageKey::from(LAST_CALLER_KEY),
                            "owner_succeeded".to_string(),
                        )?;
                        Ok(())
                    }
                    Err(err) => {
                        Debug::log(format!("transfer_same_entity failed unexpectedly: {err:?}"));
                        Err(err.into())
                    }
                }
            }

            /// View function to check the last caller info.
            #[view]
            pub fn get_last_caller() -> Result<Option<String>> {
                match Storage::load_by_key::<String>(StorageKey::from(LAST_CALLER_KEY)) {
                    Ok(val) => Ok(Some(val)),
                    Err(_) => Ok(None),
                }
            }

            /// View function to check the call count.
            #[view]
            pub fn get_call_count() -> Result<u32> {
                match Storage::load_by_key::<u32>(StorageKey::from(CALL_COUNT_KEY)) {
                    Ok(val) => Ok(val),
                    Err(_) => Ok(0),
                }
            }
        }

        fn increment_call_count() -> Result<()> {
            let current: u32 = Storage::load_by_key(StorageKey::from(CALL_COUNT_KEY)).unwrap_or(0);
            let new_count = current.saturating_add(1);
            Storage::save_by_key(StorageKey::from(CALL_COUNT_KEY), new_count)?;
            Ok(())
        }
    }

    /// Helper module - installable component with private entry points.
    /// Used to test that private works between different components in the same contract.
    pub mod helper {
        use alloc::format;
        use alloc::string::{String, ToString};
        use genie::prelude::{Component, Debug, Storage};
        use genie::{Result, StorageKey, install, owner, private, view};

        const LAST_CALLER_KEY: &[u8] = b"helper_last_caller";
        const CALL_COUNT_KEY: &[u8] = b"helper_call_count";

        pub struct PermissionTestHelper;

        impl PermissionTestHelper {
            /// Install entry point for the helper component.
            #[install]
            pub async fn install(_metadata: ()) -> Result<Self> {
                Debug::log("PermissionTestHelper installed");
                Ok(Self)
            }

            /// Private entry point - only callable by components in the same contract.
            #[private]
            pub fn helper_private_entry() -> Result<String> {
                let caller = Component::current_operation_context();
                Debug::log(format!("helper_private_entry called by: {:?}", caller.from));
                Storage::save_by_key(
                    StorageKey::from(LAST_CALLER_KEY),
                    format!("helper_private:{:?}", caller.from),
                )?;
                increment_call_count()?;
                Ok("helper_private_entry succeeded".to_string())
            }

            /// Owner-only entry point - only callable by the component's owner.
            #[owner]
            pub fn helper_owner_entry() -> Result<String> {
                let caller = Component::current_operation_context();
                Debug::log(format!("helper_owner_entry called by: {:?}", caller.from));
                Storage::save_by_key(
                    StorageKey::from(LAST_CALLER_KEY),
                    format!("helper_owner:{:?}", caller.from),
                )?;
                increment_call_count()?;
                Ok("helper_owner_entry succeeded".to_string())
            }

            /// View function to check the last caller info.
            #[view]
            pub fn get_last_caller() -> Result<Option<String>> {
                match Storage::load_by_key::<String>(StorageKey::from(LAST_CALLER_KEY)) {
                    Ok(val) => Ok(Some(val)),
                    Err(_) => Ok(None),
                }
            }

            /// View function to check the call count.
            #[view]
            pub fn get_call_count() -> Result<u32> {
                match Storage::load_by_key::<u32>(StorageKey::from(CALL_COUNT_KEY)) {
                    Ok(val) => Ok(val),
                    Err(_) => Ok(0),
                }
            }
        }

        fn increment_call_count() -> Result<()> {
            let current: u32 = Storage::load_by_key(StorageKey::from(CALL_COUNT_KEY)).unwrap_or(0);
            let new_count = current.saturating_add(1);
            Storage::save_by_key(StorageKey::from(CALL_COUNT_KEY), new_count)?;
            Ok(())
        }
    }
}
