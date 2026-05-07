use ecalls::types::ACCOUNT_PUSH_FUNC;
use gen_riscv_artifact::RiscvCodeArtifact;
use gen_rpc_client::types::ActivationId;
use vm_primitives::EntityId;
use vm_primitives::gvm::{GvmComponentCodeId, GvmComponentId, GvmContractCodeId};

use super::ActivationPayload;
use crate::activation_options::ActivationOptions;
use crate::activation_result::TraceOutcome;
use crate::errors::{Result, SdkError, TracePollingError};
use crate::gen_signer::EddsaSigner;
use crate::payload_runtime::ActivationRuntime;
use crate::push::{PushError, PushResult};

#[derive(Clone, Debug)]
pub struct PushPayload {
    activation: ActivationPayload,
    pusher_entity_id: EntityId,
    expected_artifacts: usize,
}

impl PushPayload {
    pub fn from_code_artifacts(
        pusher_entity_id: EntityId,
        code_artifacts: Vec<RiscvCodeArtifact>,
    ) -> PushResult<Self> {
        if code_artifacts.is_empty() {
            return Err(PushError::EmptyArtifacts);
        }

        let expected_artifacts = code_artifacts.len();
        let args_bytes =
            borsh::to_vec(&(code_artifacts,)).map_err(PushError::SerializeArtifactsFailed)?;
        let activation = ActivationPayload::builder()
            .component_id(GvmComponentId::account_for(pusher_entity_id))
            .function(ACCOUNT_PUSH_FUNC)
            .args_bytes(args_bytes)
            .build();

        Ok(Self {
            activation,
            pusher_entity_id,
            expected_artifacts,
        })
    }

    pub fn new(
        activation: ActivationPayload,
        pusher_entity_id: EntityId,
        expected_artifacts: usize,
    ) -> Self {
        Self {
            activation,
            pusher_entity_id,
            expected_artifacts,
        }
    }

    pub fn activation(&self) -> &ActivationPayload {
        &self.activation
    }

    pub fn decode(&self, outcome: &TraceOutcome) -> PushResult<GvmContractCodeId> {
        let code_ids: Vec<GvmComponentCodeId> = outcome.result().map_err(SdkError::from)?;
        if code_ids.is_empty() {
            return Err(SdkError::TracePolling(TracePollingError::NoPushResult).into());
        }

        if code_ids.len() != self.expected_artifacts {
            return Err(PushError::WrongNumberOfCodeIds {
                expected: self.expected_artifacts,
                actual: code_ids.len(),
            });
        }

        Ok(GvmContractCodeId::new(
            self.pusher_entity_id,
            code_ids[0].push_index(),
        ))
    }

    pub async fn submit<S: EddsaSigner>(
        &self,
        client: &impl ActivationRuntime,
        signer: &S,
    ) -> Result<ActivationId> {
        client
            .sign_and_submit_activation(signer, self.activation())
            .await
    }

    pub async fn submit_with_options<S: EddsaSigner>(
        &self,
        client: &impl ActivationRuntime,
        signer: &S,
        options: &ActivationOptions,
    ) -> Result<ActivationId> {
        client
            .sign_and_submit_activation_with_options(signer, self.activation(), options)
            .await
    }

    pub async fn execute<S: EddsaSigner>(
        &self,
        client: &impl ActivationRuntime,
        signer: &S,
    ) -> PushResult<GvmContractCodeId> {
        self.execute_with_options(client, signer, &ActivationOptions::default())
            .await
    }

    pub async fn execute_with_options<S: EddsaSigner>(
        &self,
        client: &impl ActivationRuntime,
        signer: &S,
        options: &ActivationOptions,
    ) -> PushResult<GvmContractCodeId> {
        let activation_id = self.submit_with_options(client, signer, options).await?;
        let outcome = client.wait(activation_id).await?;
        self.decode(&outcome)
    }
}
