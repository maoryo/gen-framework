#![no_std]

extern crate alloc;

use genie::contract;

#[contract]
pub mod create_entity {
    pub mod root {
        use super::CreateEntityClient;
        use alloc::format;
        use genie::prelude::{Component, Debug};
        use genie::{
            CallerIdentity, EntityId, GvmComponentId, GvmOrigin, Result, deploy,
            installation_request, owner,
        };

        pub struct CreateEntityRoot;

        impl CreateEntityRoot {
            #[deploy]
            pub async fn deploy() -> Result<Self> {
                Debug::log("CreateEntityRoot deployed");
                Ok(Self)
            }

            /// Called when a component requests installation.
            #[installation_request]
            pub async fn installation_request(
                &mut self,
                _component_type: CreateEntityComponents,
            ) -> Result<()> {
                Ok(())
            }

            /// Creates a new empty entity owned by the calling component.
            /// Returns the EntityId of the newly created entity.
            #[owner]
            pub async fn test_create_entity() -> Result<EntityId> {
                Debug::log("Entering test_create_entity");
                let me = Component::current_operation_context().to;

                // Create a new entity owned by this component
                let new_entity_id = Component::create_new_entity(GvmOrigin::Component(me)).await?;

                Debug::log(format!("Created new entity: {new_entity_id:?}"));

                Ok(new_entity_id)
            }

            /// Installs a worker component on a given entity.
            /// Returns the GvmComponentId of the installed worker.
            #[owner]
            pub async fn install_worker_on_entity(entity_id: EntityId) -> Result<GvmComponentId> {
                Debug::log(format!("Installing worker on entity: {entity_id:?}"));

                let me = Component::current_operation_context().to;
                let my_contract = *me.header().contract();

                // Install the worker component on the specified entity
                let installation_result = CreateEntityClient::installer()
                    .worker
                    .install_with_options(
                        my_contract, // Use our contract
                        entity_id,   // Install on the new entity
                        me,          // Owner is this component
                    )
                    .await?;

                let worker_component_id = installation_result.installed_component;

                Debug::log(format!(
                    "Installed worker component: {worker_component_id:?}"
                ));

                Ok(worker_component_id)
            }

            /// Calls ping on a worker component to verify it's functional.
            #[owner]
            pub async fn call_worker_ping(target: GvmComponentId) -> Result<()> {
                Debug::log(format!("Calling ping on worker: {target:?}"));
                let client = CreateEntityClient::new(target);
                Ok(client.worker.remote.ping().await?)
            }

            /// Creates a new empty entity owned by a signer (external user).
            /// This demonstrates creating entities for users rather than components.
            /// Returns the EntityId of the newly created entity.
            #[owner]
            pub async fn test_create_entity_for_signer(
                signer_entity_id: EntityId,
            ) -> Result<EntityId> {
                Debug::log(format!("Creating entity for signer: {signer_entity_id:?}"));

                // Create a signer origin from the provided EntityId
                let signer_origin = GvmOrigin::from(signer_entity_id);

                // Create a new entity owned by the signer
                let new_entity_id = Component::create_new_entity(signer_origin).await?;

                Debug::log(format!(
                    "Created new entity {new_entity_id:?} owned by signer {signer_entity_id:?}"
                ));

                Ok(new_entity_id)
            }

            /// Returns the owner of this system component.
            /// Used for testing the get_owner() API.
            #[owner]
            pub async fn get_my_owner() -> Result<Option<CallerIdentity>> {
                let owner = Component::get_owner();
                Debug::log(format!("System get_my_owner: {owner:?}"));
                Ok(owner)
            }

            /// Calls get_owner on a worker component and returns the result.
            /// Used for testing that worker components correctly report their owner.
            #[owner]
            pub async fn get_worker_owner(
                worker_component_id: GvmComponentId,
            ) -> Result<Option<CallerIdentity>> {
                Debug::log(format!(
                    "Calling get_owner on worker: {worker_component_id:?}"
                ));
                let client = CreateEntityClient::new(worker_component_id);
                Ok(client.worker.remote.get_my_owner().await?)
            }
        }
    }

    /// Worker role - a simple component that can be installed on entities.
    pub mod worker {
        use alloc::format;
        use genie::prelude::{Component, Debug};
        use genie::{CallerIdentity, Result, install, owner};

        pub struct CreateEntityWorker;

        impl CreateEntityWorker {
            /// Simple ping function to verify the worker is functional.
            #[owner]
            pub async fn ping() -> Result<()> {
                Debug::log("Worker: Pong!");
                Ok(())
            }

            /// Install function for the worker component.
            #[install]
            pub async fn install(_metadata: ()) -> Result<Self> {
                Debug::log("Worker component installed");
                Ok(Self)
            }

            /// Returns the owner of this worker component.
            /// Used for testing the get_owner() API.
            #[owner]
            pub async fn get_my_owner() -> Result<Option<CallerIdentity>> {
                let owner = Component::get_owner();
                Debug::log(format!("Worker get_my_owner: {owner:?}"));
                Ok(owner)
            }
        }
    }
}
