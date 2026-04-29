// ============================================================================
// Step 4: Cross-Contract Install — External Component Installation
// ============================================================================
//
// WHAT'S NEW IN THIS STEP:
//   - Installing components of *another* contract from your own contract
//   - Using `Client::installer()` to programmatically install sub-components
//   - Storing `GvmComponentId` to interact with installed components later
//
// DEMO: This contract installs a resetter from Step 3's multi-component contract
//   onto another contract instance, demonstrating how contracts compose by
//   installing each other's components.
//
// CROSS-CONTRACT COMPOSITION:
//   This contract doesn't define a resetter — it installs one from Step 3's
//   contract. When deployed, it:
//   1. Takes a `GvmContract` pointing to a deployed Step 3 instance
//   2. Calls `MultiComponentClient::installer().resetter.install(contract_id)`
//   3. Stores the resulting `GvmComponentId` for future calls
//
//   This is the foundation of composability: contracts can install and use
//   components from other contracts without copying their code.
// ============================================================================

#![no_std]

extern crate alloc;
use genie::contract;

#[contract]
pub mod cross_contract_install {
    pub mod root {
        use genie::{GvmComponentId, GvmContract, Result, deploy, owner};
        // Import the generated client from Step 3's contract.
        // This gives us access to the installer and typed remote calls.
        use multi_component_example::multi_component::MultiComponentClient;

        pub struct CrossContractInstaller {
            // The component ID of the resetter we installed on the target contract.
            sub_component_id: GvmComponentId,
            number_of_resets: u64,
        }

        impl CrossContractInstaller {
            // Deploy takes a `GvmContract` — a reference to a deployed Step 3 instance.
            // During deployment, we install a resetter component on that contract.
            #[deploy]
            pub async fn deploy(contract_id: GvmContract) -> Result<Self> {
                // `Client::installer()` provides typed installation helpers.
                // `.resetter.install(contract_id)` sends an installation request
                // to the target contract's root, which must approve it.
                let sub_component_id = MultiComponentClient::installer()
                    .resetter
                    .install(contract_id)
                    .await?;

                Ok(Self {
                    sub_component_id,
                    number_of_resets: 0,
                })
            }

            // Use the stored component ID to call the resetter on the target contract.
            // `#[owner]` exposes this as an entry point only the entity owner
            // can invoke. Without an access macro the method wouldn't appear
            // in the generated ABI at all, so it would be silently
            // unreachable.
            #[owner]
            pub async fn reset(&mut self) -> Result<u64> {
                // Bump `number_of_resets` only after the remote reset returns
                // Ok, so a failed reset doesn't inflate the counter.
                let client = MultiComponentClient::new(self.sub_component_id);
                let pre_reset_value = client.resetter.remote.reset().await?;
                self.number_of_resets = self.number_of_resets.saturating_add(1);
                Ok(pre_reset_value)
            }
        }
    }
}
