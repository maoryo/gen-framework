// ============================================================================
// Step 6: Async Error Handling — `try_as()`, Spawn Callbacks
// ============================================================================
//
// WHAT'S NEW IN THIS STEP:
//   - `gvm_error.try_as::<ErrorType>()` — extract typed errors from async calls
//   - `genie::spawn(future).on_error(callback)` — fire-and-forget with error handler
//   - `Self::callbacks()` — access auto-generated callback references
//   - Two patterns for async error handling: await + match, or spawn + callback
//
// DEMO: A cyclic counter that wraps Step 5's counter-with-max. When the counter
//   hits its maximum, this contract catches the typed error and auto-resets,
//   demonstrating two patterns for handling async errors.
//
// THE PROBLEM:
//   Step 5's counter returns `MaxReached` when full. This contract wraps it:
//   when `MaxReached` is returned, it automatically resets and starts over.
//   This creates a cyclic counter that never stops incrementing.
//
// TWO ERROR-HANDLING PATTERNS:
//
//   Pattern A — Await + Match (inline in one method):
//     let result = client.root.remote.increment().await;
//     match result {
//         Ok(value) => Ok(value),
//         Err(gvm_error) => {
//             if let Some(MaxReached { .. }) = gvm_error.try_as() { ... }
//         }
//     }
//     Pro: Handle Ok/Err in the same method once the remote call finishes.
//     Con: `.await` yields this activation; you return to the caller only after
//          that chain completes.
//
//   Pattern B — Spawn + Callback (fire-and-forget):
//     genie::spawn(client.root.remote.increment())
//         .on_error(Self::callbacks().on_increment_error);
//     Pro: Return right after scheduling; failure handling runs in a later activation.
//     Con: Caller doesn't see the result directly.
//
// IMPORTANT — STORAGE ACROSS AWAIT:
//   After any `.await`, your struct fields are RELOADED from storage because
//   other operations may have modified them. The `self.num_resets += 1` after
//   the await is safe because it reads the freshest value.
// ============================================================================

#![no_std]

extern crate alloc;
use genie::contract;

#[contract]
pub mod async_error_handling {
    pub mod root {
        use custom_errors_example::custom_errors::CustomErrorsClient;
        use custom_errors_example::custom_errors::root::CounterMaxError;
        use genie::{
            Debug, GvmComponentId, GvmContract, GvmError, Result, deploy, private, public,
        };

        pub struct CyclicCounter {
            sub_component_id: GvmComponentId,
            counter_contract_id: GvmContract,
            num_resets: u64,
        }

        impl CyclicCounter {
            #[deploy]
            pub async fn deploy(contract_id: GvmContract) -> Result<Self> {
                // Install a resetter on the target counter-with-max contract.
                let sub_component_id = CustomErrorsClient::installer()
                    .resetter
                    .install(contract_id)
                    .await?;
                Ok(Self {
                    sub_component_id,
                    counter_contract_id: contract_id,
                    num_resets: 0,
                })
            }

            // PATTERN A: Await + Match
            // Call increment, wait for the result, handle MaxReached inline.
            #[public]
            pub async fn increment(&mut self) -> Result<u64> {
                let root_component_id = self.sub_component_id.root_component_id();
                let client = CustomErrorsClient::new(root_component_id);
                match client.root.remote.increment().await {
                    Ok(value) => Ok(value),
                    Err(gvm_error) => {
                        // `try_as()` attempts to deserialize the error as our typed error.
                        // Returns `Some(CounterMaxError::MaxReached { .. })` if it matches.
                        if let Some(CounterMaxError::MaxReached { .. }) = gvm_error.try_as() {
                            // `num_resets` counts *successful* resets, so we
                            // bump it only after the remote reset returns Ok.
                            // If the reset itself fails, `?` propagates and
                            // the counter stays unchanged.
                            let resetter_client = CustomErrorsClient::new(self.sub_component_id);
                            resetter_client.resetter.remote.reset().await?;
                            self.num_resets = self.num_resets.saturating_add(1);
                            Ok(0)
                        } else {
                            Err(gvm_error.into())
                        }
                    }
                }
            }

            // PATTERN B: Spawn + Callback (fire-and-forget)
            // Spawn the increment call. If it fails, `on_increment_error` is called.
            #[public]
            pub async fn increment_without_waiting(&mut self) -> Result<()> {
                let root_component_id = self.sub_component_id.root_component_id();
                let client = CustomErrorsClient::new(root_component_id);

                // `genie::spawn(future)` schedules the call; this method does not `.await` the result.
                // `.on_error(callback)` registers a handler invoked if the call fails.
                // `Self::callbacks()` returns auto-generated callback refs for THIS component.
                genie::spawn(client.root.remote.increment())
                    .on_error(Self::callbacks().on_increment_error);
                Ok(())
            }

            // The error callback. Must be `#[private]` (only the runtime calls it).
            // First parameter is `GvmError`, same as the error from the spawned call.
            #[private]
            pub async fn on_increment_error(&mut self, err: GvmError) -> Result<()> {
                // `num_resets` is bumped only when increment fails *with the
                // typed `MaxReached` error*, because that is the only error we
                // recover from by issuing a reset. Any other failure (network,
                // permission, etc.) is propagated below — we don't reset, we
                // don't count it as a reset, and we don't silently swallow it.
                // Like in `increment` above, the counter is bumped *after* the
                // remote reset succeeds so a failed reset doesn't inflate it.
                if let Some(CounterMaxError::MaxReached { .. }) = err.try_as() {
                    Debug::log("MaxReached, resetting counter");
                    let resetter_client = CustomErrorsClient::new(self.sub_component_id);
                    resetter_client.resetter.remote.reset().await?;
                    self.num_resets = self.num_resets.saturating_add(1);
                    return Ok(());
                }
                // Anything other than `MaxReached` is a genuine failure of the
                // spawned increment — surface it instead of returning Ok(()).
                Err(err.into())
            }
        }
    }
}
