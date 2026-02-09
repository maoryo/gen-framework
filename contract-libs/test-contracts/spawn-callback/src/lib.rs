#![no_std]

extern crate alloc;

use genie::contract;

#[contract]
pub mod spawn_callback {
    pub mod root {
        use alloc::format;
        use alloc::string::{String, ToString};
        use genie::prelude::{Component, Debug, Storage};
        use genie::{
            CallbackResult, GenieError, GvmError, GvmErrorDetails, Result, StorageKey, deploy,
            error_type, installation_request, owner, private, view,
        };

        const KEY_ON_RESULT_SUCCESS: &[u8] = b"on_result_success";
        const KEY_ON_RESULT_ERROR: &[u8] = b"on_result_error";
        const KEY_ON_SUCCESS: &[u8] = b"on_success";
        const KEY_ON_ERROR: &[u8] = b"on_error";

        /// Errors specific to the spawn callback contract
        #[error_type]
        pub enum SpawnCallbackError {
            #[error("Intentional failure for testing callbacks")]
            IntentionalFailure,
            #[error("Unexpected error: {0}")]
            UnexpectedError(String),
        }

        pub struct SpawnCallbackRoot;

        impl SpawnCallbackRoot {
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

            #[private]
            pub fn target_function(should_error: bool) -> Result<bool> {
                Debug::log(format!(
                    "target_function called with should_error: {should_error}"
                ));
                if should_error {
                    return Err(SpawnCallbackError::IntentionalFailure.into());
                }
                Ok(should_error)
            }

            #[owner]
            pub async fn trigger_on_result_from_client() -> Result<()> {
                Debug::log("Entering trigger_on_result_from_client");
                let me = Component::current_operation_context().to;
                Debug::log(format!("Self component ID: {me:?}"));

                let client = super::SpawnCallbackClient::new(me);
                client
                    .root
                    .remote
                    .on_result_callback(Ok(true), false)
                    .await?;
                Debug::log("Spawn called");
                Ok(())
            }

            #[owner]
            pub async fn test_on_result(should_error: bool) -> Result<()> {
                Debug::log("Entering test_on_result");
                let me = Component::current_operation_context().to;
                Debug::log(format!("Self component ID: {me:?}"));

                let client = super::SpawnCallbackClient::new(me);
                let future = client.root.remote.target_function(should_error);

                Debug::log("Spawning future with callback");
                future
                    .spawn()
                    .on_result(client.root.callbacks.on_result_callback);
                Debug::log("Spawn called");
                Ok(())
            }

            #[owner]
            pub async fn test_on_success_error(should_error: bool) -> Result<()> {
                let me = Component::current_operation_context().to;

                let client = super::SpawnCallbackClient::new(me);
                let future = client.root.remote.target_function(should_error);

                future
                    .spawn()
                    .on_success(client.root.callbacks.on_success_callback)
                    .on_error(client.root.callbacks.on_error_callback);
                Ok(())
            }

            #[owner]
            pub async fn test_on_success_only(should_error: bool) -> Result<()> {
                let me = Component::current_operation_context().to;

                let client = super::SpawnCallbackClient::new(me);
                let future = client.root.remote.target_function(should_error);

                future
                    .spawn()
                    .on_success(client.root.callbacks.on_success_callback);
                Ok(())
            }

            #[owner]
            pub async fn test_on_error_only(should_error: bool) -> Result<()> {
                let me = Component::current_operation_context().to;

                let client = super::SpawnCallbackClient::new(me);
                let future = client.root.remote.target_function(should_error);

                future
                    .spawn()
                    .on_error(client.root.callbacks.on_error_callback);
                Ok(())
            }

            #[private]
            pub fn on_result_callback(
                result: CallbackResult<bool>,
                _should_error: bool,
            ) -> Result<()> {
                match result {
                    Ok(_) => {
                        Storage::save_by_key(
                            StorageKey::from(KEY_ON_RESULT_SUCCESS),
                            "test_callback".to_string(),
                        )?;
                    }
                    Err(err) => {
                        Debug::log(format!("on_result_callback error: {err:?}"));
                        // Convert GvmError -> GenieError -> SpawnCallbackError
                        let genie_error: GenieError = err.into();
                        Debug::log(format!("genie_error: {genie_error:?}"));
                        let spawn_callback_error: SpawnCallbackError =
                            genie_error.try_into().map_err(|_| {
                                GenieError::DeserializationError(GvmErrorDetails::new(
                                    "DeserializationError",
                                    "Failed to convert GenieError to SpawnCallbackError",
                                ))
                            })?;
                        Debug::log(format!("spawn_callback_error: {spawn_callback_error:?}"));
                        match spawn_callback_error {
                            SpawnCallbackError::IntentionalFailure => {
                                Debug::log("IntentionalFailure");
                                Storage::save_by_key(
                                    StorageKey::from(KEY_ON_RESULT_ERROR),
                                    "test_callback".to_string(),
                                )?;
                            }
                            SpawnCallbackError::UnexpectedError(error) => {
                                Debug::log(format!("UnexpectedError: {error}"));
                            }
                        }
                    }
                }
                Ok(())
            }

            #[private]
            pub fn on_success_callback(_val: bool, _should_error: bool) -> Result<()> {
                Storage::save_by_key(
                    StorageKey::from(KEY_ON_SUCCESS),
                    "test_callback".to_string(),
                )?;
                Ok(())
            }

            #[private]
            pub fn on_error_callback(err: GvmError, _should_error: bool) -> Result<()> {
                Debug::log(format!("on_error_callback received: {err:?}"));

                // Error conversion using try_as()
                if let Some(SpawnCallbackError::IntentionalFailure) = err.try_as() {
                    Storage::save_by_key(
                        StorageKey::from(KEY_ON_ERROR),
                        "test_callback".to_string(),
                    )?;
                }
                Ok(())
            }

            #[view]
            pub fn check_storage(key: String) -> Result<Option<String>> {
                match Storage::load_by_key::<String>(StorageKey::from(key.as_bytes())) {
                    Ok(val) => Ok(Some(val)),
                    Err(_) => Ok(None),
                }
            }
        }
    }
}
