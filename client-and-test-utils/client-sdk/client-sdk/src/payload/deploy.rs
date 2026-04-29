use std::marker::PhantomData;

use gen_rpc_client::types::ActivationId;
use vm_primitives::EntityId;
use vm_primitives::gvm::GvmContract;

use super::{ActivationPayload, FromComponentId};
use crate::activation_options::ActivationOptions;
use crate::activation_result::{ActivationResultError, TraceOutcome};
use crate::errors::{Result, SdkError};
use crate::gen_signer::GenSigner;
use crate::payload_runtime::ActivationRuntime;
use crate::types::NewComponent;

#[derive(Clone, Debug)]
pub struct DeployPayload<C> {
    activation: ActivationPayload,
    deployer_entity_id: EntityId,
    _component: PhantomData<fn() -> C>,
}

impl<C: FromComponentId> DeployPayload<C> {
    pub fn new(activation: ActivationPayload, deployer_entity_id: EntityId) -> Self {
        Self {
            activation,
            deployer_entity_id,
            _component: PhantomData,
        }
    }

    pub fn activation(&self) -> &ActivationPayload {
        &self.activation
    }

    pub fn decode(&self, outcome: &TraceOutcome) -> core::result::Result<C, ActivationResultError> {
        let new_component: NewComponent = outcome.result()?;
        let contract = GvmContract::new(self.deployer_entity_id, new_component.new_component_index);
        let component_id = crate::account::component_id_from_new_component_entity_id(
            self.deployer_entity_id,
            contract,
            &new_component,
        );
        Ok(C::at(component_id))
    }

    pub async fn submit(
        &self,
        client: &impl ActivationRuntime,
        signer: &GenSigner,
    ) -> Result<ActivationId> {
        client
            .sign_and_submit_activation(signer, self.activation())
            .await
    }

    pub async fn submit_with_options(
        &self,
        client: &impl ActivationRuntime,
        signer: &GenSigner,
        options: &ActivationOptions,
    ) -> Result<ActivationId> {
        client
            .sign_and_submit_activation_with_options(signer, self.activation(), options)
            .await
    }

    pub async fn execute(&self, client: &impl ActivationRuntime, signer: &GenSigner) -> Result<C> {
        self.execute_with_options(client, signer, &ActivationOptions::default())
            .await
    }

    pub async fn execute_with_options(
        &self,
        client: &impl ActivationRuntime,
        signer: &GenSigner,
        options: &ActivationOptions,
    ) -> Result<C> {
        let activation_id = self.submit_with_options(client, signer, options).await?;
        let outcome = client.wait(activation_id).await?;
        self.decode(&outcome).map_err(SdkError::from)
    }
}
