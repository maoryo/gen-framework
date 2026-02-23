#![no_std]
#![cfg_attr(target_arch = "riscv32", no_main)]

//! # Operation Context Test Contract
//!
//! This contract is used by integration tests to validate `Component::current_operation_context()`
//! and `Component::get_owner()` semantics for:
//! - `from`: origin of the activation (signer vs component)
//! - `to`: the callee component
//! - `owner`: the owner of the component
//!
//! Tests cover external calls, async calls (call_response handler), and sync calls.

extern crate alloc;

use genie::contract;

#[contract]
pub mod operation_context {
    pub mod root {
        use super::OperationContextClient;
        use alloc::format;
        use borsh::{BorshDeserialize, BorshSerialize};
        use genie::prelude::{Component, Debug};
        use genie::{
            CallerIdentity, EntityId, GvmComponentId, GvmOrigin, Result, deploy,
            installation_request, owner, view,
        };

        /// Context information struct for validating execution context across different flows.
        #[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
        pub struct ContextInfo {
            pub owner: Option<CallerIdentity>,
            pub from: CallerIdentity,
            pub to: GvmComponentId,
        }

        pub struct OperationContextRoot;

        impl OperationContextRoot {
            #[deploy]
            pub async fn deploy() -> Result<Self> {
                Ok(Self)
            }

            /// Called when a component requests installation.
            #[installation_request]
            pub async fn installation_request(
                &mut self,
                _component_type: OperationContextComponents,
            ) -> Result<()> {
                Ok(())
            }

            /// Returns the current context (from, to) - used by existing tests.
            #[view]
            pub fn get_context() -> Result<(CallerIdentity, GvmComponentId)> {
                let ctx = Self::context();
                Ok((ctx.from, ctx.to))
            }

            // ========================================================================
            // Context Validation Methods for Testing Execution Context Flows
            // ========================================================================

            /// Returns the current full context info in a direct external call.
            #[owner]
            pub async fn get_context_in_external_call() -> Result<ContextInfo> {
                let ctx = Self::context();
                let owner = Self::owner();
                Debug::log(format!(
                    "get_context_in_external_call: owner={owner:?}, from={:?}, to={:?}",
                    ctx.from, ctx.to
                ));
                Ok(ContextInfo {
                    owner,
                    from: ctx.from,
                    to: ctx.to,
                })
            }

            /// Creates a new entity and installs a worker on it.
            /// Returns (entity_id, worker_component_id).
            #[owner]
            pub async fn create_entity_and_install_worker() -> Result<(EntityId, GvmComponentId)> {
                let me = Component::current_operation_context().to;
                let my_contract = *me.header().contract();

                // Create a new entity owned by this component
                let new_entity_id = Component::create_new_entity(GvmOrigin::Component(me)).await?;
                Debug::log(format!("Created new entity: {new_entity_id:?}"));

                // Cross-entity installs require owner to belong to the target entity.
                let new_entity_manager_component_id =
                    GvmComponentId::entity_manager_for(new_entity_id);

                // Install the worker component on the new entity
                let installation_result = OperationContextClient::installer()
                    .worker
                    .install_with_options(
                        my_contract,
                        new_entity_id,
                        new_entity_manager_component_id,
                    )
                    .await?;

                let worker_component_id = installation_result.installed_component;
                Debug::log(format!("Installed worker: {worker_component_id:?}"));

                Ok((new_entity_id, worker_component_id))
            }

            /// Makes an async call to a worker and returns OUR context info after receiving the response.
            /// This tests the call_response handler - context should be preserved after async await.
            #[owner]
            pub async fn get_context_after_async_call(
                worker_component_id: GvmComponentId,
            ) -> Result<ContextInfo> {
                Debug::log(format!(
                    "get_context_after_async_call: calling worker {worker_component_id:?}"
                ));

                // Make an async call to the worker - trigger call_response handler on our side.
                // For cross-entity workers, use a public entrypoint (owner checks are entity-local).
                let caller_component_id = Component::current_operation_context().to;
                let worker_is_cross_entity = worker_component_id.component_entity_id()
                    != caller_component_id.component_entity_id();
                let client = OperationContextClient::new(worker_component_id);
                if worker_is_cross_entity {
                    client.worker.remote.ping_public().await?;
                } else {
                    client.worker.remote.ping().await?;
                }

                // After resuming from the async call, capture OUR context
                let ctx = Component::current_operation_context();
                let owner = Component::get_owner();
                Debug::log(format!(
                    "get_context_after_async_call (after resume): owner={owner:?}, from={:?}, to={:?}",
                    ctx.from, ctx.to
                ));

                Ok(ContextInfo {
                    owner,
                    from: ctx.from,
                    to: ctx.to,
                })
            }

            /// Installs a worker component on the SAME entity as the root.
            /// This is needed for sync call testing.
            /// Returns the GvmComponentId of the installed worker.
            #[owner]
            pub async fn install_worker_on_same_entity() -> Result<GvmComponentId> {
                let me = Component::current_operation_context().to;
                let my_entity_id = *me.component_entity_id();
                let my_contract = *me.header().contract();

                Debug::log(format!(
                    "Installing worker on SAME entity: {my_entity_id:?}"
                ));

                // Install the worker component on the same entity as the root
                let installation_result = OperationContextClient::installer()
                    .worker
                    .install(my_contract)
                    .await?;

                let worker_component_id = installation_result.installed_component;

                Debug::log(format!(
                    "Installed local worker component: {worker_component_id:?}"
                ));

                Ok(worker_component_id)
            }

            /// Makes a sync call to a local worker and returns the worker's context.
            #[owner]
            pub async fn get_worker_context_via_sync(
                worker_component_id: GvmComponentId,
            ) -> Result<ContextInfo> {
                Debug::log(format!(
                    "get_worker_context_via_sync: {worker_component_id:?}"
                ));
                let client = OperationContextClient::new(worker_component_id);
                let worker_context = client.worker.local.get_context_info()?;
                // Convert worker::ContextInfo to root::ContextInfo
                Ok(ContextInfo {
                    owner: worker_context.owner,
                    from: worker_context.from,
                    to: worker_context.to,
                })
            }

            /// Makes a sync call and returns OUR (root's) context after the sync call.
            #[owner]
            pub async fn get_context_after_sync_call(
                worker_component_id: GvmComponentId,
            ) -> Result<ContextInfo> {
                Debug::log(format!(
                    "get_context_after_sync_call: calling worker {worker_component_id:?}"
                ));

                // Make a sync call to the worker
                let client = OperationContextClient::new(worker_component_id);
                client.worker.local.ping()?;

                // After the sync call returns, capture OUR context
                let ctx = Component::current_operation_context();
                let owner = Component::get_owner();
                Debug::log(format!(
                    "get_context_after_sync_call (after sync): owner={owner:?}, from={:?}, to={:?}",
                    ctx.from, ctx.to
                ));

                Ok(ContextInfo {
                    owner,
                    from: ctx.from,
                    to: ctx.to,
                })
            }
        }
    }

    pub mod caller_component {
        use genie::prelude::Component;
        use genie::{CallerIdentity, GvmComponentId, Result, install, view};

        pub struct CallerComponent;

        impl CallerComponent {
            #[install]
            pub async fn install(_metadata: ()) -> Result<Self> {
                Ok(Self)
            }

            /// Calls the root component and returns *its* context.
            ///
            /// This is used to assert that internal calls set `from` to the caller component.
            #[view]
            pub async fn call_root_get_context() -> Result<(CallerIdentity, GvmComponentId)> {
                let ctx = Component::current_operation_context();
                let client = super::OperationContextClient::new(ctx.to.root_component_id());
                Ok(client.root.remote.get_context().await?)
            }
        }
    }

    /// Worker role - a simple component that can be installed for sync/async call testing.
    pub mod worker {
        use alloc::format;
        use borsh::{BorshDeserialize, BorshSerialize};
        use genie::prelude::Debug;
        use genie::{CallerIdentity, GvmComponentId, Result, install, owner, public};

        /// Context information struct for validating execution context.
        #[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
        pub struct ContextInfo {
            pub owner: Option<CallerIdentity>,
            pub from: CallerIdentity,
            pub to: GvmComponentId,
        }

        pub struct OperationContextWorker;

        impl OperationContextWorker {
            /// Install function for the worker component.
            #[install]
            pub async fn install(_metadata: ()) -> Result<Self> {
                Debug::log("OperationContextWorker installed");
                Ok(Self)
            }

            /// Simple ping function (sync version for local calls, async for remote).
            #[owner]
            pub fn ping() -> Result<()> {
                Debug::log("Worker: Pong!");
                Ok(())
            }

            /// Public ping for cross-entity async call testing.
            #[public]
            pub fn ping_public() -> Result<()> {
                Debug::log("Worker: Public Pong!");
                Ok(())
            }

            /// Returns current context info (sync version for local calls).
            #[owner]
            pub fn get_context_info() -> Result<ContextInfo> {
                let ctx = Self::context();
                let owner = Self::owner();
                Debug::log(format!(
                    "Worker get_context_info: owner={owner:?}, from={:?}, to={:?}",
                    ctx.from, ctx.to
                ));
                Ok(ContextInfo {
                    owner,
                    from: ctx.from,
                    to: ctx.to,
                })
            }
        }
    }
}
