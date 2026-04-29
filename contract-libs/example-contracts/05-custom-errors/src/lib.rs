// ============================================================================
// Step 5: Custom Errors — Typed Error Enums with `#[error_type]`
// ============================================================================
//
// WHAT'S NEW IN THIS STEP:
//   - `#[error_type]` macro — define domain-specific error enums
//   - `thiserror::Error` — human-readable error messages
//   - `GvmErrorType` derive — makes errors work across contract boundaries
//   - Returning typed errors with `.into()` conversion
//
// DEMO: A counter with a configurable maximum. When the counter reaches the
//   limit, it returns a typed `CounterMaxError::MaxReached` error that callers
//   can programmatically match on (see Step 6).
//
// ERROR HANDLING IN GEN:
//   Contracts return `genie::Result<T>`, which wraps `GenieError`. Custom
//   error types let callers programmatically match on specific failures
//   (see Step 6 for the caller side with `gvm_error.try_as()`).
//
//   IMPORTANT: Returning `Err(...)` does NOT roll back state changes.
//   Only panics trigger rollback. If you need atomic failure, use `panic!`
//   or `assert_ok!`. For recoverable errors, return `Err` and let the
//   caller decide.
//
// DEPLOY WITH PARAMETERS:
//   The `deploy()` method now takes a `max` parameter, showing that contract
//   deployment can accept configuration values.
// ============================================================================

#![no_std]

extern crate alloc;
use genie::contract;

#[contract]
pub mod custom_errors {
    pub mod root {
        use alloc::string::ToString;
        use genie::{Result, deploy, error_type, installation_request, private, public, view};

        // `#[error_type]` auto-derives everything needed for cross-contract errors:
        //   BorshSerialize, BorshDeserialize, Error, Debug, Clone, Display, etc.
        // The `#[error("...")]` attribute provides the human-readable message.
        // You do NOT need manual #[derive(...)] — the macro handles it all.
        #[error_type]
        pub enum CounterMaxError {
            #[error("Counter has reached maximum value (current: {current}, max: {max})")]
            MaxReached { current: u64, max: u64 },
        }

        pub struct CustomErrorsCounter {
            counter: u64,
            max: u64,
        }

        impl CustomErrorsCounter {
            // Called when someone wants to install a non-root component (resetter).
            #[installation_request]
            pub async fn installation_request(
                &mut self,
                _component_type: CustomErrorsComponents,
            ) -> Result<()> {
                Ok(())
            }
            // Deploy with a parameter — the caller chooses the max value.
            #[deploy]
            pub async fn deploy(max: u64) -> Result<Self> {
                Ok(Self { counter: 0, max })
            }

            #[view]
            pub fn get_counter(&self) -> Result<u64> {
                Ok(self.counter)
            }

            #[view]
            pub fn get_max(&self) -> Result<u64> {
                Ok(self.max)
            }

            #[public]
            pub fn increment(&mut self) -> Result<u64> {
                // Return a typed error when the counter hits the max.
                // The caller can match on `CounterMaxError::MaxReached`
                // to take specific recovery action (see Step 6).
                if self.counter >= self.max {
                    return Err(CounterMaxError::MaxReached {
                        current: self.counter,
                        max: self.max,
                    }
                    .into());
                }
                self.counter = self.counter.saturating_add(1);
                Ok(self.counter)
            }

            // `#[private]` — only callable by the resetter component (same contract).
            #[private]
            pub fn reset(&mut self) -> Result<u64> {
                let pre_reset_value = self.counter;
                self.counter = 0;
                Ok(pre_reset_value)
            }
        }
    }

    pub mod resetter {
        use genie::{Result, install, owner};

        pub struct Resetter;

        impl Resetter {
            #[install]
            pub async fn install(_metadata: ()) -> Result<Self> {
                Ok(Self)
            }

            #[owner]
            pub async fn reset(&mut self) -> Result<u64> {
                Ok(Self::root_client().remote.reset().await?)
            }
        }
    }
}
