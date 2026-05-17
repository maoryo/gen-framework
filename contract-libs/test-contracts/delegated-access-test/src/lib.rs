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
        use genie::{GvmContract, Result, deploy, installation_request};

        /// Root component - minimal implementation
        pub struct DelegatedAccessTestRoot {
            fungible_token_contract: GvmContract,
        }

        impl DelegatedAccessTestRoot {
            #[deploy]
            pub async fn deploy(fungible_token_contract: GvmContract) -> Result<Self> {
                Ok(Self {
                    fungible_token_contract,
                })
            }

            /// Called when a component requests installation.
            #[installation_request]
            pub async fn installation_request(
                &mut self,
                _component_type: DelegatedAccessTestComponents,
            ) -> Result<GvmContract> {
                Ok(self.fungible_token_contract)
            }
        }
    }

    /// Worker component that can own a holder and call other workers
    pub mod worker {
        use borsh::{BorshDeserialize, BorshSerialize};
        use fungible_token::fungible_token_contract::implementation::implementation as ft_impl;
        use genie::prelude::Storage;
        use genie::{
            AbacAttribute, AbacAttributes, AmountInSubunits, CallOptions, DefaultGvmOrigin,
            GrantScope, GvmComponentId, GvmContract, Result, UserDelegatedAccessModifier,
            UserDelegatedAccessModifierContainer, UserOperationMetadata, install, owner, private,
            view,
        };

        /// Worker configuration stored in component storage
        #[derive(BorshSerialize, BorshDeserialize, Clone)]
        struct WorkerConfig {
            /// The holder component owned by this worker
            my_holder: ft_impl::Holder,
        }

        /// Worker component implementation
        pub struct DelegatedAccessTestWorker;

        impl DelegatedAccessTestWorker {
            /// Builds a delegated-access container granting Owner authority over `holder`.
            fn delegated_owner_access(
                target_worker: GvmComponentId,
                holder: GvmComponentId,
            ) -> UserDelegatedAccessModifierContainer {
                let grant = UserDelegatedAccessModifier::new(
                    DefaultGvmOrigin::Component(target_worker),
                    GrantScope::Specific(holder),
                    AbacAttributes::from_single(AbacAttribute::Owner),
                );

                UserDelegatedAccessModifierContainer::from_single(grant)
            }

            /// Builds delegated-owner metadata using the original low-level metadata primitives.
            ///
            /// This is intentionally kept in the test contract as the "raw" reference flow so we
            /// can test both the advanced escape hatch and the router-scoped builder DevEx path.
            fn delegated_owner_metadata(
                target_worker: GvmComponentId,
                holder: GvmComponentId,
            ) -> UserOperationMetadata {
                UserOperationMetadata::default()
                    .with_delegated_access(Self::delegated_owner_access(target_worker, holder))
            }

            /// Installs the worker component with its own holder.
            ///
            /// # Errors
            ///
            /// Returns error if installation or storage operations fail
            #[install]
            pub async fn install(fungible_token_contract: GvmContract) -> Result<Self> {
                let my_holder = ft_impl::Holder::install(fungible_token_contract).await?;
                Self::set_default_route(*my_holder).await?;

                Storage::save(WorkerConfig { my_holder })?;

                Ok(Self)
            }

            /// Returns the holder ID owned by this worker
            #[view]
            pub fn get_my_holder() -> Result<GvmComponentId> {
                let config = Storage::load::<WorkerConfig>()?;
                Ok(*config.my_holder.component_id())
            }

            /// Returns the balance of the holder owned by this worker
            #[view]
            pub fn get_balance() -> Result<AmountInSubunits> {
                let config = Storage::load::<WorkerConfig>()?;
                Ok(config.my_holder.local.balance()?)
            }

            /// Baseline async call without delegated access.
            ///
            /// This is the control case for the test contract and is expected to fail because the
            /// target worker does not own `my_holder_id`.
            #[owner]
            pub async fn call_other_worker_to_burn_async_without_delegation(
                target_worker: GvmComponentId,
                amount: AmountInSubunits,
            ) -> Result<()> {
                let config = Storage::load::<WorkerConfig>()?;
                let my_holder_id = *config.my_holder.component_id();
                Self::client(target_worker)
                    .remote
                    .burn_from_holder(my_holder_id, amount)
                    .await?;
                Ok(())
            }

            /// Low-level delegated-access example for async calls.
            ///
            /// This keeps the original raw metadata flow in the test contract as a reference for
            /// advanced callers and for validating that the escape hatch remains supported.
            #[owner]
            pub async fn call_other_worker_to_burn_async_low_level_delegated_access(
                target_worker: GvmComponentId,
                amount: AmountInSubunits,
            ) -> Result<()> {
                let config = Storage::load::<WorkerConfig>()?;
                let my_holder_id = *config.my_holder.component_id();
                Self::client(target_worker)
                    .remote
                    .with_options(
                        Self::delegated_owner_metadata(target_worker, my_holder_id).into(),
                    )
                    .burn_from_holder(my_holder_id, amount)
                    .await?;
                Ok(())
            }

            /// Preferred delegated-access example for async calls.
            ///
            /// This is the intended contract-author flow: configure the router, then call the
            /// target method normally.
            #[owner]
            pub async fn call_other_worker_to_burn_async_preferred_flow(
                target_worker: GvmComponentId,
                amount: AmountInSubunits,
            ) -> Result<()> {
                let config = Storage::load::<WorkerConfig>()?;
                let my_holder_id = *config.my_holder.component_id();
                Self::client(target_worker)
                    .remote
                    .with_delegated_owner(my_holder_id)
                    .burn_from_holder(my_holder_id, amount)
                    .await?;
                Ok(())
            }

            /// Baseline sync call without delegated access.
            ///
            /// This is the control case for the test contract and is expected to fail because the
            /// target worker does not own `my_holder_id`.
            #[owner]
            pub fn call_other_worker_to_burn_sync_without_delegation(
                target_worker: GvmComponentId,
                amount: AmountInSubunits,
            ) -> Result<()> {
                let config = Storage::load::<WorkerConfig>()?;
                let my_holder_id = *config.my_holder.component_id();
                Self::client(target_worker)
                    .local
                    .burn_from_holder(my_holder_id, amount)?;
                Ok(())
            }

            /// Explicit delegated-access container example for sync calls.
            ///
            /// This exercises the `.with_delegated_access(...)` builder directly so tests cover
            /// both the container-based API and the higher-level delegated-owner shorthand.
            #[owner]
            pub fn call_other_worker_to_burn_sync_low_level_delegated_access(
                target_worker: GvmComponentId,
                amount: AmountInSubunits,
            ) -> Result<()> {
                let config = Storage::load::<WorkerConfig>()?;
                let my_holder_id = *config.my_holder.component_id();
                Self::client(target_worker)
                    .local
                    .with_delegated_access(Self::delegated_owner_access(
                        target_worker,
                        my_holder_id,
                    ))
                    .burn_from_holder(my_holder_id, amount)?;
                Ok(())
            }

            /// Preferred delegated-access example for sync calls.
            ///
            /// This is the intended contract-author flow: configure the router with the
            /// dedicated delegated-owner helper, then call the target method normally.
            #[owner]
            pub fn call_other_worker_to_burn_sync_preferred_flow(
                target_worker: GvmComponentId,
                amount: AmountInSubunits,
            ) -> Result<()> {
                let config = Storage::load::<WorkerConfig>()?;
                let my_holder_id = *config.my_holder.component_id();
                Self::client(target_worker)
                    .local
                    .with_delegated_owner(my_holder_id)
                    .burn_from_holder(my_holder_id, amount)?;
                Ok(())
            }

            /// General `CallOptions` example for sync calls.
            ///
            /// This covers the generic `.with_options(...)` entrypoint separately from the
            /// preferred `.with_delegated_owner(...)` shorthand.
            #[owner]
            pub fn call_other_worker_to_burn_sync_with_options(
                target_worker: GvmComponentId,
                amount: AmountInSubunits,
            ) -> Result<()> {
                let config = Storage::load::<WorkerConfig>()?;
                let my_holder_id = *config.my_holder.component_id();
                Self::client(target_worker)
                    .local
                    .with_options(CallOptions::new().with_delegated_owner(
                        DefaultGvmOrigin::Component(target_worker),
                        my_holder_id,
                    ))
                    .burn_from_holder(my_holder_id, amount)?;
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
                let holder_ref: ft_impl::Holder = holder.try_into()?;
                holder_ref.local.burn(amount)?;
                Ok(())
            }
        }
    }
}
