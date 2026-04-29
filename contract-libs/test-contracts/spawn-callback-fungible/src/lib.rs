#![no_std]

extern crate alloc;

use genie::contract;

#[contract]
pub mod spawn_callback_fungible {
    pub mod root {
        use alloc::format;
        use alloc::string::{String, ToString};
        use fungible_token::FungibleTokenError;
        use fungible_token::fungible_token_contract::instance::gen_token as ft_gen_token;
        use genie::prelude::{Component, Debug, Storage};
        use genie::{
            AmountInSubunits, GvmComponentId, GvmError, Result, StorageKey, deploy, error_type,
            installation_request, owner, private, view,
        };

        /// Errors specific to the spawn-callback-fungible test contract.
        #[error_type]
        pub enum SpawnCallbackFungibleError {
            #[error(
                "Transfer failed due to insufficient funds (available: {available}, required: {required})"
            )]
            TransferFailedInsufficientFunds {
                available: AmountInSubunits,
                required: AmountInSubunits,
            },
            #[error("Transfer failed with unexpected error: {message}")]
            TransferFailedUnexpected { message: String },
        }

        const HOLDER_KEY: &[u8] = b"holder";
        const FT_ERROR_TYPE_KEY: &[u8] = b"ft_error_type";
        const FT_ERROR_AVAILABLE_KEY: &[u8] = b"ft_error_available";
        const FT_ERROR_REQUIRED_KEY: &[u8] = b"ft_error_required";
        const FT_SUCCESS_KEY: &[u8] = b"ft_success";

        pub struct SpawnCallbackFungibleRoot;

        impl SpawnCallbackFungibleRoot {
            #[deploy]
            pub async fn deploy() -> Result<Self> {
                Ok(Self)
            }

            /// Called when a component requests installation.
            #[installation_request]
            pub async fn installation_request(
                &mut self,
                _component_type: RootComponent,
            ) -> Result<()> {
                Ok(())
            }

            /// Install a fungible token holder owned by this contract for callback testing.
            ///
            /// This test intentionally targets the fixed `gen_token` deployment so the callback
            /// coverage stays focused on spawn/error propagation instead of token selection.
            #[owner]
            pub async fn install_holder() -> Result<()> {
                let holder = ft_gen_token::Holder::install().await?;

                Storage::save_by_key(StorageKey::from(HOLDER_KEY), holder)?;
                Debug::log(format!(
                    "Holder installed and saved: {:?}",
                    holder.component_id()
                ));

                Ok(())
            }

            #[view]
            pub fn get_holder_id() -> Result<GvmComponentId> {
                let holder: ft_gen_token::Holder =
                    Storage::load_by_key(StorageKey::from(HOLDER_KEY))?;
                Ok(*holder)
            }

            /// Spawn a fungible token transfer that is expected to fail with InsufficientFunds.
            #[owner]
            pub async fn test_transfer_insufficient_funds(amount: AmountInSubunits) -> Result<()> {
                let holder: ft_gen_token::Holder =
                    Storage::load_by_key(StorageKey::from(HOLDER_KEY))?;

                let future = holder.remote.transfer_with_confirmation(amount, holder);

                let my_client = super::SpawnCallbackFungibleClient::new(
                    Component::current_operation_context().to,
                );

                Debug::log(format!(
                    "Spawning transfer of {amount} from holder {:?}",
                    holder.component_id()
                ));
                future
                    .spawn()
                    .on_error(my_client.root.callbacks.on_ft_error_callback)
                    .on_success(my_client.root.callbacks.on_ft_success_callback);

                Ok(())
            }
            /// Spawn a remote (async) fungible token transfer from a sync entrypoint
            /// This is used to test that this ability is not blocked.
            #[owner]
            pub fn test_spawn_from_sync(amount: AmountInSubunits) -> Result<()> {
                let holder: ft_gen_token::Holder =
                    Storage::load_by_key(StorageKey::from(HOLDER_KEY))?;

                let future = holder.remote.transfer_with_confirmation(amount, holder);
                future.spawn();
                Ok(())
            }

            /// Callback for successful FT transfer (should not occur in insufficient funds test).
            #[private]
            pub fn on_ft_success_callback(
                _result: (),
                _amount: AmountInSubunits,
                _recipient: ft_gen_token::Holder,
            ) -> Result<()> {
                Debug::log("FT transfer succeeded (unexpected in insufficient funds test)");
                Storage::save_by_key(
                    StorageKey::from(FT_SUCCESS_KEY),
                    "unexpected_success".to_string(),
                )?;
                Ok(())
            }

            /// Callback for failed FT transfer that reconstructs the underlying error
            /// and returns this contract's own error type.
            #[private]
            pub fn on_ft_error_callback(
                err: GvmError,
                _amount: AmountInSubunits,
                _recipient: ft_gen_token::Holder,
            ) -> Result<()> {
                Debug::log(format!("FT transfer failed with error: {err:?}"));

                // Try to reconstruct as FungibleTokenError::InsufficientFunds
                match err.try_as() {
                    Some(FungibleTokenError::InsufficientFunds {
                        available,
                        required,
                    }) => {
                        Debug::log(format!(
                            "Got InsufficientFunds error: available={available}, required={required}",
                        ));
                        Storage::save_by_key(
                            StorageKey::from(FT_ERROR_TYPE_KEY),
                            "InsufficientFunds".to_string(),
                        )?;
                        Storage::save_by_key(
                            StorageKey::from(FT_ERROR_AVAILABLE_KEY),
                            u128::from(available).to_string(),
                        )?;
                        Storage::save_by_key(
                            StorageKey::from(FT_ERROR_REQUIRED_KEY),
                            u128::from(required).to_string(),
                        )?;
                        Err(
                            SpawnCallbackFungibleError::TransferFailedInsufficientFunds {
                                available,
                                required,
                            }
                            .into(),
                        )
                    }
                    Some(other_ft_error) => {
                        Debug::log(format!("Got other FungibleTokenError: {other_ft_error:?}"));
                        Storage::save_by_key(
                            StorageKey::from(FT_ERROR_TYPE_KEY),
                            format!("OtherFTError:{other_ft_error:?}"),
                        )?;
                        Err(SpawnCallbackFungibleError::TransferFailedUnexpected {
                            message: format!("{other_ft_error:?}"),
                        }
                        .into())
                    }
                    None => {
                        Debug::log("Error is not a FungibleTokenError");
                        Storage::save_by_key(
                            StorageKey::from(FT_ERROR_TYPE_KEY),
                            format!("NotFTError:{err:?}"),
                        )?;
                        Err(SpawnCallbackFungibleError::TransferFailedUnexpected {
                            message: format!("{err:?}"),
                        }
                        .into())
                    }
                }
            }

            #[view]
            pub fn get_ft_error_info() -> Result<(Option<String>, Option<String>, Option<String>)> {
                let error_type: Option<String> =
                    Storage::load_by_key(StorageKey::from(FT_ERROR_TYPE_KEY)).ok();
                let available: Option<String> =
                    Storage::load_by_key(StorageKey::from(FT_ERROR_AVAILABLE_KEY)).ok();
                let required: Option<String> =
                    Storage::load_by_key(StorageKey::from(FT_ERROR_REQUIRED_KEY)).ok();
                Ok((error_type, available, required))
            }
        }
    }
}
