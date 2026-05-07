use std::marker::PhantomData;

use gen_rpc_client::types::ActivationId;
use vm_primitives::EntityId;
use vm_primitives::gvm::GvmContract;

use super::{ActivationPayload, FromComponentId};
use crate::activation_options::ActivationOptions;
use crate::activation_result::{ActivationResultError, TraceOutcome};
use crate::errors::{Result, SdkError};
use crate::gen_signer::EddsaSigner;
use crate::payload_runtime::ActivationRuntime;
use crate::types::NewComponent;

#[derive(Clone, Debug)]
pub struct InstallPayload<C> {
    activation: ActivationPayload,
    entity_id: EntityId,
    root: GvmContract,
    _component: PhantomData<fn() -> C>,
}

impl<C: FromComponentId> InstallPayload<C> {
    pub fn new(activation: ActivationPayload, entity_id: EntityId, root: GvmContract) -> Self {
        Self {
            activation,
            entity_id,
            root,
            _component: PhantomData,
        }
    }

    pub fn activation(&self) -> &ActivationPayload {
        &self.activation
    }

    pub fn decode(&self, outcome: &TraceOutcome) -> core::result::Result<C, ActivationResultError> {
        let new_component: NewComponent = outcome.result()?;
        let component_id = crate::account::component_id_from_new_component_entity_id(
            self.entity_id,
            self.root,
            &new_component,
        );
        Ok(C::at(component_id))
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
    ) -> Result<C> {
        self.execute_with_options(client, signer, &ActivationOptions::default())
            .await
    }

    pub async fn execute_with_options<S: EddsaSigner>(
        &self,
        client: &impl ActivationRuntime,
        signer: &S,
        options: &ActivationOptions,
    ) -> Result<C> {
        let activation_id = self.submit_with_options(client, signer, options).await?;
        let outcome = client.wait(activation_id).await?;
        self.decode(&outcome).map_err(SdkError::from)
    }
}
