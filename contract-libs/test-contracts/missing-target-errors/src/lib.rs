#![no_std]
// Contract entry points may be async without .await for framework consistency
#![allow(clippy::unused_async)]
#![allow(clippy::unnecessary_wraps)]

extern crate alloc;

use genie::contract;

#[contract]
pub mod missing_target_errors {
    pub mod root {
        use genie::{
            EntityId, ExecutionError, GvmError, Result, deploy, installation_request, public,
        };

        #[derive(Clone, Debug, PartialEq, Eq, borsh::BorshSerialize, borsh::BorshDeserialize)]
        pub enum PingResult {
            Ok,
            UndefinedEntity(EntityId),
            UndefinedComponent,
            UnknownComponent,
            AccessDenied,
        }

        pub struct MissingTargetErrorsRoot;

        impl MissingTargetErrorsRoot {
            #[deploy]
            pub async fn deploy() -> Result<Self> {
                Ok(Self)
            }

            #[installation_request]
            pub async fn installation_request(
                &mut self,
                _component_type: MissingTargetErrorsComponents,
            ) -> Result<()> {
                Ok(())
            }

            #[public]
            pub async fn ping(worker: super::self_refs::Worker) -> Result<PingResult> {
                classify_ping_outcome(worker.remote.pong().await)
            }

            #[public]
            pub async fn ping_owner(worker: super::self_refs::Worker) -> Result<PingResult> {
                classify_ping_outcome(worker.remote.owner_pong().await)
            }
        }

        fn classify_ping_outcome(
            outcome: core::result::Result<(), GvmError>,
        ) -> Result<PingResult> {
            match outcome {
                Ok(()) => Ok(PingResult::Ok),
                Err(error) => classify_ping_result(error),
            }
        }

        fn classify_ping_result(error: GvmError) -> Result<PingResult> {
            match error.try_as::<ExecutionError>() {
                Some(ExecutionError::UndefinedEntity(entity_id)) => {
                    Ok(PingResult::UndefinedEntity(entity_id))
                }
                Some(ExecutionError::UndefinedComponent(_)) => Ok(PingResult::UndefinedComponent),
                Some(ExecutionError::UnknownComponent(_)) => Ok(PingResult::UnknownComponent),
                Some(ExecutionError::AccessDenied(_)) => Ok(PingResult::AccessDenied),
                _ => Err(error.into()),
            }
        }
    }

    pub mod worker {
        use genie::{Result, install, owner, public};

        pub struct MissingTargetErrorsWorker;

        impl MissingTargetErrorsWorker {
            #[install]
            pub async fn install(_metadata: ()) -> Result<Self> {
                Ok(Self)
            }

            #[public]
            pub async fn pong() -> Result<()> {
                Ok(())
            }

            #[owner]
            pub async fn owner_pong() -> Result<()> {
                Ok(())
            }
        }
    }
}
