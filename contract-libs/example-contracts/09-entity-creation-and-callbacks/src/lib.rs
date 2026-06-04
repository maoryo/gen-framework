// ============================================================================
// Step 9: Entity Creation & Callbacks — New Entities, Success/Result Handlers
// ============================================================================
//
// WHAT'S NEW IN THIS STEP:
//   DEMO: A factory contract that creates new on-chain entities and installs
//   worker components on them. Pinging a worker demonstrates the three callback
//   patterns: fire-and-forget with `.on_success()`, and handling both outcomes
//   with `.on_result()`.
//
//   - `Component::create_new_entity(owner)` — create new on-chain entities
//   - `GvmOrigin::Component(me)` — `owner` arg for a component-owned entity (`me` = `Self::context().to`; or `Signer(...)` for a signer)
//   - `future.spawn().on_success(callback)` — handle successful async results
//   - `future.spawn().on_result(callback)` — handle both Ok and Err
//   - `Client::installer().component.install_with_options(...)` — install on specific entity
//
// THE THREE CALLBACK TYPES (completed trilogy):
//   Step 6 introduced `.on_error(callback)`:
//     - Signature: `fn(err: GvmError, ...original_args) -> Result<()>`
//     - Called ONLY on failure.
//
//   This step adds:
//     `.on_success(callback)`:
//       - Signature: `fn(value: T, ...original_args) -> Result<()>`
//       - Called ONLY on success. First param is the return value.
//
//     `.on_result(callback)`:
//       - Signature: `fn(result: Result<T, GvmError>, ...original_args) -> Result<()>`
//       - Called on BOTH success and error. Match on Ok/Err.
//
//   Note: Use `future.spawn()` (method on the future), NOT `genie::spawn(future)`.
//   Callbacks are referenced via `client.component.callbacks.method_name`.
//
// ENTITY CREATION:
//   Entities are on-chain accounts that own component instances.
//   `Component::create_new_entity(GvmOrigin::Component(me))` creates a new
//   entity owned by the calling component. You can then install components
//   on it using `Client::installer().component.install_with_options(...)`.
// ============================================================================

#![no_std]

extern crate alloc;
use genie::contract;

#[contract]
pub mod entity_creation_and_callbacks {
    pub mod root {
        use alloc::format;
        use genie::prelude::{Component, Debug};
        use genie::{
            EntityId, GvmComponentId, GvmOrigin, Result, deploy, event_type, installation_request,
            owner, view,
        };

        #[event_type]
        pub struct EntityCreated {
            pub count: u64,
        }

        pub struct EntityCreator {
            created_entity_count: u64,
            installed_worker_count: u64,
        }

        impl EntityCreator {
            #[installation_request]
            pub async fn installation_request(
                &mut self,
                _component_type: EntityCreationAndCallbacksComponents,
            ) -> Result<()> {
                Ok(())
            }

            #[deploy]
            pub async fn deploy() -> Result<Self> {
                Ok(Self {
                    created_entity_count: 0,
                    installed_worker_count: 0,
                })
            }

            // Create a new on-chain entity owned by this component.
            #[owner]
            pub async fn create_entity(&mut self) -> Result<EntityId> {
                let me = Self::context().to;

                // Create a new entity. The owner is this component.
                let new_entity_id = Component::create_new_entity(GvmOrigin::Component(me)).await?;

                self.created_entity_count = self.created_entity_count.saturating_add(1);
                Debug::log(format!("Created entity #{}", self.created_entity_count));

                EntityCreated {
                    count: self.created_entity_count,
                }
                .emit();

                Ok(new_entity_id)
            }

            // Install a worker on a specific entity (synchronous await).
            #[owner]
            pub async fn install_worker(&mut self, entity_id: EntityId) -> Result<GvmComponentId> {
                // We're about to install a worker of *this contract* onto the
                // *parameter entity* (`entity_id`). The runtime needs three
                // things to authorize that install:
                //
                //   (a) which contract to install — that's this contract. We
                //       fetch it from the activation context: `Self::context().to`
                //       is the component this method is currently running on
                //       (i.e. our root), and `header().contract()` extracts the
                //       `GvmContract` reference (entity + component-index) of
                //       the contract that root belongs to. So `my_contract` =
                //       "the same contract code I am part of".
                //
                //   (b) where to install it — the `entity_id` parameter names
                //       the destination entity.
                //
                //   (c) under whose authority it installs — installations on
                //       the parameter entity must be owned by *that entity's
                //       own account component*, not by us. `account_for(entity_id)`
                //       constructs that well-known account-component id.
                //       Passing it tells the runtime "the target entity is
                //       installing this worker on itself", which satisfies the
                //       same-entity-owner check.
                let me = Self::context().to;
                let my_contract = *me.header().contract();
                let new_account = GvmComponentId::account_for(entity_id);

                let worker_id = super::EntityCreationAndCallbacksClient::installer()
                    .worker
                    .install_with_options(my_contract, entity_id, new_account)
                    .await?;

                self.installed_worker_count = self.installed_worker_count.saturating_add(1);
                Ok(worker_id)
            }

            // Ping a worker using `.spawn().on_success()` — fire-and-forget with callback.
            #[owner]
            pub async fn ping_worker_async(&self, worker_id: GvmComponentId) -> Result<()> {
                let client = super::EntityCreationAndCallbacksClient::new(worker_id);

                // `future.spawn()` fires the call without waiting.
                // `.on_success(callback)` registers a handler for the success case.
                // The callback ref comes from `client.component.callbacks.method_name`.
                client
                    .worker
                    .remote
                    .ping()
                    .spawn()
                    .on_success(client.worker.callbacks.on_ping_success);

                Ok(())
            }

            // Ping a worker using `.spawn().on_result()` — handles both success and error.
            #[owner]
            pub async fn ping_worker_with_result(&self, worker_id: GvmComponentId) -> Result<()> {
                let client = super::EntityCreationAndCallbacksClient::new(worker_id);

                // `.on_result()` — called whether the remote call succeeds or fails.
                // The callback receives `Result<T, GvmError>` as the first parameter.
                client
                    .worker
                    .remote
                    .ping()
                    .spawn()
                    .on_result(client.worker.callbacks.on_ping_result);

                Ok(())
            }

            #[view]
            pub fn get_stats(&self) -> Result<(u64, u64)> {
                Ok((self.created_entity_count, self.installed_worker_count))
            }
        }
    }

    // A simple worker component that can be installed on entities.
    pub mod worker {
        use alloc::format;
        use genie::prelude::Debug;
        use genie::{CallbackResult, Result, install, owner, private, view};

        pub struct Worker {
            ping_count: u64,
        }

        impl Worker {
            #[install]
            pub async fn install(_metadata: ()) -> Result<Self> {
                Ok(Self { ping_count: 0 })
            }

            #[owner]
            pub fn ping(&mut self) -> Result<u64> {
                self.ping_count = self.ping_count.saturating_add(1);
                Ok(self.ping_count)
            }

            // SUCCESS CALLBACK for ping:
            // First param is the return value (u64 from ping).
            // Must be `#[private]` — only the runtime calls callbacks.
            #[private]
            pub fn on_ping_success(value: u64) -> Result<()> {
                Debug::log(format!("Ping succeeded with value: {value}"));
                Ok(())
            }

            // RESULT CALLBACK for ping:
            // First param is `CallbackResult<T>` (alias for Result<T, GvmError>).
            // The macro uses the `CallbackResult` name to identify the callback kind.
            #[private]
            pub fn on_ping_result(result: CallbackResult<u64>) -> Result<()> {
                match result {
                    Ok(value) => {
                        Debug::log(format!("Ping result: Ok({value})"));
                    }
                    Err(err) => {
                        Debug::log(format!("Ping result: Err({err:?})"));
                    }
                }
                Ok(())
            }

            #[view]
            pub fn get_ping_count(&self) -> Result<u64> {
                Ok(self.ping_count)
            }
        }
    }
}
