// ============================================================================
// Step 10: Fungible Token Integration — Cross-Contract Calls with FungibleTokenClient
// ============================================================================
//
// DEMO: A treasury contract that holds and manages fungible tokens. On deploy
//   it installs a FT holder component, then uses `FungibleTokenClient` to
//   transfer and burn tokens — the core cross-contract call pattern for
//   interacting with existing on-chain contracts.
//
// WHAT'S NEW IN THIS STEP:
//   - Using the real `FungibleTokenClient` from the genesis framework
//   - Installing a fungible token holder on your contract
//   - Cross-contract calls: transfer, burn, query balance
//   - `self_refs::Holder` — type-safe reference to FT holders within the same
//     contract instance (used as method parameters for validation)
//   - `GvmComponentId.try_into()?` — convert raw IDs to typed self-refs
//
// CROSS-CONTRACT CALLS:
//   This is the core pattern from the GVM-1017 ticket. Your contract installs
//   a fungible token holder component, then interacts with it through the
//   auto-generated `FungibleTokenClient`. The client provides typed access to
//   all FT methods: `holder.remote.transfer(...)`, `holder.remote.burn(...)`, etc.
//
// SELF-REFS IN ACTION:
//   The FT contract's `transfer()` method takes a `self_refs::Holder` parameter —
//   not a raw `GvmComponentId`. This ensures the destination is a valid FT holder
//   belonging to the same token contract. To convert a raw ID, use `.try_into()?`
//   which validates at runtime.
//
// INSTALLATION PATTERN:
//   1. `FungibleTokenClient::installer().holder.install(ft_contract)` sends an
//      installation request to the FT root component.
//   2. The FT root approves it and returns the installed component ID.
//   3. Store the ID in your state to interact with it later.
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

        #[event_type]
        pub struct TreasuryBurn {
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

            // Burn tokens from our holder (permanently destroy them).
            #[owner]
            pub async fn burn(&self, amount: AmountInSubunits) -> Result<()> {
                let client = FungibleTokenClient::new(self.holder_id);
                client.holder.remote.burn(amount).await?;

                TreasuryBurn { amount }.emit();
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
