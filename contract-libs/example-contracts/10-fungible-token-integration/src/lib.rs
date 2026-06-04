// ============================================================================
// Step 10: Fungible Token Integration — Cross-Contract Calls with genesis FungibleTokenClient
// ============================================================================
//
// DEMO: A treasury contract that holds and manages fungible tokens. On deploy
//   it installs a FT holder on itself, then uses `FungibleTokenClient` to
//   transfer and read balance.
//
// ALREADY COVERED (Steps 3–4):
//   Install a foreign component (`installer()...install`) and call it via
//   `.remote...await`. This step reuses that wiring; the counterparty is genesis FT.
//
// WHAT'S NEW IN THIS STEP:
//   - Compose with the genesis FT — `fungible_token` crate, `FungibleTokenClient`,
//     `installer().holder.install(ft_contract)` at deploy
//   - `self_refs::Holder` on `transfer` — the FT wants a typed holder ref for the
//     destination; `destination_id.try_into()?` validates it belongs to that token
// ============================================================================

#![no_std]

extern crate alloc;
use genie::contract;

#[contract]
pub mod fungible_token_integration {
    pub mod root {
        use fungible_token::FungibleTokenClient;
        use genie::{
            AmountInSubunits, GvmComponentId, GvmContract, Result, deploy, event_type, owner, view,
        };

        // ---- Events ----

        #[event_type]
        pub struct TreasuryTransfer {
            pub amount: AmountInSubunits,
        }

        // ---- Component ----

        pub struct Treasury {
            // The GvmComponentId of our installed FT holder.
            holder_id: GvmComponentId,
            // The FT contract reference for future installations.
            ft_contract: GvmContract,
        }

        impl Treasury {
            // Deploy takes a reference to an already-deployed fungible token contract.
            // We install a holder component on ourselves to hold tokens.
            #[deploy]
            pub async fn deploy(ft_contract: GvmContract) -> Result<Self> {
                // Install a fungible token holder on our entity.
                // This sends an installation_request to the FT root, which approves it.
                let holder_id = FungibleTokenClient::installer()
                    .holder
                    .install(ft_contract)
                    .await?;

                Ok(Self {
                    holder_id,
                    ft_contract,
                })
            }

            // Transfer tokens from our holder to another FT holder.
            // `destination_id` is a raw GvmComponentId of the target holder.
            #[owner]
            pub async fn transfer(
                &self,
                destination_id: GvmComponentId,
                amount: AmountInSubunits,
            ) -> Result<()> {
                // Create a typed client for our holder component.
                let client = FungibleTokenClient::new(self.holder_id);

                // `destination_id.try_into()?` converts the raw GvmComponentId
                // to a `self_refs::Holder` type. This validates that the
                // destination is a real FT holder belonging to the same token
                // contract instance. If validation fails, it returns an error.
                client
                    .holder
                    .remote
                    .transfer(amount, destination_id.try_into()?)
                    .await?;

                TreasuryTransfer { amount }.emit();
                Ok(())
            }

            // Query our token balance via a remote view call.
            #[view]
            pub async fn get_balance(&self) -> Result<AmountInSubunits> {
                let client = FungibleTokenClient::new(self.holder_id);
                Ok(client.holder.remote.balance().await?)
            }

            #[view]
            pub fn get_holder_id(&self) -> Result<GvmComponentId> {
                Ok(self.holder_id)
            }

            #[view]
            pub fn get_ft_contract(&self) -> Result<GvmContract> {
                Ok(self.ft_contract)
            }
        }
    }
}
