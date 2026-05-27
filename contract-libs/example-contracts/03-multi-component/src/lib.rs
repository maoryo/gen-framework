// ============================================================================
// Step 3: Multi-Component — Root + Sub-Components, Self-References
// ============================================================================
//
// WHAT'S NEW IN THIS STEP:
//   - Multiple components: `root` + `resetter` in the same contract
//   - `Root` trait + `#[installation_request]` — root approves new components
//   - `#[install]` — non-root component initializer (like `#[deploy]` for non-root)
//   - `#[private]` — method callable only by components within the same contract
//   - Remote calls via `Self::root_client().remote.reset().await`
//
// DEMO: A counter with a separate resetter component. The counter demonstrates
//   how multiple components within a single contract communicate via remote calls.
//   - Self-references: the `#[contract]` macro generates a `self_refs` module
//     with type-safe wrappers for each component type
//
// COMPONENT MODEL:
//   A Gen contract can have multiple component types. The root is special: exactly
//   one per contract, deployed via `#[deploy]` (index 0). Non-root components must be *installed*:
//
//   1. Someone requests installation → root's `installation_request()` is called
//   2. Root approves (returns Ok) or rejects
//   3. The non-root component's `#[install]` method runs
//
// SELF-REFERENCES:
//   The `#[contract]` macro auto-generates `self_refs::Root` and
//   `self_refs::Resetter` types. These validate that a component ID belongs
//   to the same contract instance at runtime. They are used internally by
//   `Self::root_client()` and can be used as method parameters for type safety.
//
// LOCAL vs REMOTE:
//   This step uses `.remote...await` (cross-entity here). `.local` (same entity) is the
//   other option — not used in this step.
// ============================================================================

#![no_std]

extern crate alloc;
use genie::contract;

#[contract]
pub mod multi_component {
    pub mod root {
        use genie::{Result, deploy, installation_request, private, public, view};

        pub struct MultiComponentCounter {
            counter: u64,
        }

        impl MultiComponentCounter {
            // `#[installation_request]` is required when your contract has non-root
            // components. It lets the root component approve or reject installation.
            // The first parameter is the auto-generated component enum.
            // Return Ok(value) to approve. The return value is passed to `#[install]`.
            // Return Err(...) to reject.
            #[installation_request]
            pub async fn installation_request(
                &mut self,
                _component_type: MultiComponentComponents,
            ) -> Result<()> {
                Ok(())
            }

            #[deploy]
            pub async fn deploy() -> Result<Self> {
                Ok(Self { counter: 0 })
            }

            #[view]
            pub fn get_counter(&self) -> Result<u64> {
                Ok(self.counter)
            }

            #[public]
            pub fn increment(&mut self) -> Result<u64> {
                self.counter = self.counter.saturating_add(1);
                Ok(self.counter)
            }

            // `#[private]` — only callable by other components within THIS contract.
            // External callers will get a permission error.
            // The resetter component calls this via `Self::root_client().remote.reset()`.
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
            // `#[install]` — the entry point for non-root components.
            // The first parameter receives whatever `installation_request` returned.
            // Since our installation_request returns `Result<()>`, the type here is `()`.
            #[install]
            pub async fn install(_metadata: ()) -> Result<Self> {
                Ok(Self)
            }

            // `#[owner]` — only the resetter's owner can call this.
            // `Self::root_client()` returns a typed client for the root
            // component of the same contract instance. Under the hood, it uses
            // the auto-generated `self_refs::Root` type for validation.
            // `.remote.reset()` is an async cross-component call.
            #[owner]
            pub async fn reset(&mut self) -> Result<u64> {
                Ok(Self::root_client().remote.reset().await?)
            }
        }
    }
}
