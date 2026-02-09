#![no_std]
#![cfg_attr(target_arch = "riscv32", no_main)]

//! # Delegated Access Test Contract
//!
//! This contract tests delegated access functionality between components.
//!
//! ## Test Scenario
//!
//! Two worker instances (A and B) are created from the same contract:
//! - Worker A owns a holder
//! - Worker A calls Worker B (using `private` modifier) to burn tokens from A's holder
//! - Worker B needs delegated access from A to perform the burn (since B doesn't own the holder)
//!
//! This tests both async and sync call paths for delegated access.

extern crate alloc;

use genie::contract;

pub use crate::delegated_access_test::DelegatedAccessTestClient;

/// Implementation of the delegated access test contract
#[contract]
pub mod delegated_access_test {
    pub mod root {
        pub use genie::GvmComponentId;
        use genie::prelude::Storage;
        use genie::{Result, deploy, installation_request};

        /// Root component - minimal implementation
        pub struct DelegatedAccessTestRoot;

        impl DelegatedAccessTestRoot {
            /// Deploys the contract with a holder system
            ///
            /// # Arguments
            ///
            /// * `holder_system` - The fungible token contract to use for holders
            ///
            /// # Errors
            ///
            /// Returns error if storage operations fail
            #[deploy]
            pub async fn deploy(holder_system: GvmComponentId) -> Result<Self> {
                Storage::save(holder_system)?;
                Ok(Self)
            }

            /// Called when a component requests installation.
            #[installation_request]
            pub async fn installation_request(
                &mut self,
                _component_type: DelegatedAccessTestComponents,
            ) -> Result<GvmComponentId> {
                let holder_system = Storage::load::<GvmComponentId>()?;
                Ok(holder_system)
            }
        }
    }

    /// Worker component that can own a holder and call other workers
    pub mod worker {
        use borsh::{BorshDeserialize, BorshSerialize};
        use fungible_token::FungibleTokenClient;
        use genie::prelude::{Component, Storage};
        use genie::{
            AbacAttribute, AbacAttributes, AmountInSubunits, DefaultGvmOrigin, GrantScope, Result,
            UserDelegatedAccessModifier, UserDelegatedAccessModifierContainer,
            UserOperationMetadata, install, owner, private, view,
        };

        /// Worker configuration stored in component storage
        #[derive(BorshSerialize, BorshDeserialize, Clone)]
        struct WorkerConfig {
            /// The holder component owned by this worker
            my_holder: GvmComponentId,
        }

        /// Worker component implementation
        pub struct DelegatedAccessTestWorker;

        impl DelegatedAccessTestWorker {
            /// Installs the worker component with its own holder
            ///
            /// # Arguments
            ///
            /// * `holder_system` - The holder system ID returned by root installation request
            ///
            /// # Errors
            ///
            /// Returns error if installation or storage operations fail
            #[install]
            pub async fn install(holder_system: GvmComponentId) -> Result<Self> {
                // Install a holder owned by this worker
                let my_holder = FungibleTokenClient::installer()
                    .holder
                    .install(*holder_system.header().contract())
                    .await?
                    .installed_component;

                Storage::save(WorkerConfig { my_holder })?;

                // Set default route for holder operations
                Component::set_default_route(None, my_holder).await?;

                Ok(Self)
            }

            /// Returns the holder ID owned by this worker
            #[view]
            pub fn get_my_holder() -> Result<GvmComponentId> {
                let config = Storage::load::<WorkerConfig>()?;
                Ok(config.my_holder)
            }

            /// Returns the balance of the holder owned by this worker
            #[view]
            pub fn get_balance() -> Result<AmountInSubunits> {
                let config = Storage::load::<WorkerConfig>()?;
                let ft_client = FungibleTokenClient::new(config.my_holder);
                Ok(ft_client.holder.local.balance()?)
            }

            /// Calls another worker (async) to burn tokens from THIS worker's holder.
            ///
            /// This tests delegated access with async calls:
            /// - This worker owns the holder
            /// - The target worker will try to burn from this worker's holder
            /// - If `with_delegated_access` is true, grants Owner access to the target worker
            ///
            /// # Arguments
            ///
            /// * `target_worker` - The worker component to call
            /// * `amount` - The amount to burn
            /// * `with_delegated_access` - Whether to include delegated access grant
            ///
            /// # Errors
            ///
            /// Returns error if the async call or burn fails
            #[owner]
            pub async fn call_other_worker_to_burn_async(
                target_worker: GvmComponentId,
                amount: AmountInSubunits,
                with_delegated_access: bool,
            ) -> Result<()> {
                let config = Storage::load::<WorkerConfig>()?;
                let client = Self::client(target_worker);

                if with_delegated_access {
                    // Create delegated access: this worker (holder owner) grants Owner to target worker
                    let target_origin = DefaultGvmOrigin::Component(target_worker);
                    let owner_attrs = AbacAttributes::from_single(AbacAttribute::Owner);
                    let grant = UserDelegatedAccessModifier::new(
                        target_origin,
                        GrantScope::Specific(config.my_holder),
                        owner_attrs,
                    );
                    let delegated_access = UserDelegatedAccessModifierContainer::from_single(grant);
                    let metadata =
                        UserOperationMetadata::default().with_delegated_access(delegated_access);

                    // Call with delegated access metadata
                    client
                        .worker
                        .remote
                        .burn_from_holder(config.my_holder, amount)
                        .with_metadata(metadata)
                        .await?;
                } else {
                    // Call without delegated access - should fail with PermissionError
                    client
                        .worker
                        .remote
                        .burn_from_holder(config.my_holder, amount)
                        .await?;
                }
                Ok(())
            }

            /// Calls another worker (sync) to burn tokens from THIS worker's holder.
            ///
            /// This tests delegated access with sync calls:
            /// - This worker owns the holder
            /// - The target worker will try to burn from this worker's holder
            /// - This worker grants Owner access to the target worker for the holder
            ///
            /// # Arguments
            ///
            /// * `target_worker` - The worker component to call
            /// * `amount` - The amount to burn
            /// * `with_delegated_access` - Whether to include delegated access grant
            ///
            /// # Errors
            ///
            /// Returns error if the sync call or burn fails
            #[owner]
            pub fn call_other_worker_to_burn_sync(
                target_worker: GvmComponentId,
                amount: AmountInSubunits,
                with_delegated_access: bool,
            ) -> Result<()> {
                let config = Storage::load::<WorkerConfig>()?;
                let client = Self::client(target_worker);

                if with_delegated_access {
                    // Create delegated access: this worker (holder owner) grants Owner to target worker
                    let target_origin = DefaultGvmOrigin::Component(target_worker);
                    let owner_attrs = AbacAttributes::from_single(AbacAttribute::Owner);
                    let grant = UserDelegatedAccessModifier::new(
                        target_origin,
                        GrantScope::Specific(config.my_holder),
                        owner_attrs,
                    );
                    let delegated_access = UserDelegatedAccessModifierContainer::from_single(grant);
                    let metadata =
                        UserOperationMetadata::default().with_delegated_access(delegated_access);

                    // Call with delegated access metadata
                    client.worker.local.burn_from_holder_with_metadata(
                        config.my_holder,
                        amount,
                        metadata,
                    )?;
                } else {
                    // Call without delegated access - should fail with PermissionError
                    client
                        .worker
                        .local
                        .burn_from_holder(config.my_holder, amount)?;
                }
                Ok(())
            }

            /// Burns tokens from a holder (called by another worker).
            ///
            /// This is a private function - only callable by components in the same contract.
            /// The caller must have delegated Owner access to the holder for this to succeed.
            /// The delegated access is propagated automatically by the kernel from the incoming call.
            ///
            /// # Arguments
            ///
            /// * `holder` - The holder component to burn from
            /// * `amount` - The amount to burn
            ///
            /// # Errors
            ///
            /// Returns error if the burn fails (e.g., insufficient delegated access)
            #[private]
            pub fn burn_from_holder(
                holder: GvmComponentId,
                amount: AmountInSubunits,
            ) -> Result<()> {
                let ft_client = FungibleTokenClient::new(holder);
                ft_client.holder.local.burn(amount)?;
                Ok(())
            }
        }
    }
}
