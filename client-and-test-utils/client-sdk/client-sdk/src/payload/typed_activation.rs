use std::marker::PhantomData;

use borsh::BorshDeserialize;
use gen_rpc_client::types::ActivationId;
use vm_primitives::UserOperationMetadata;

use super::ActivationPayload;
use crate::activation_options::ActivationOptions;
use crate::activation_result::{ActivationResultError, TraceOutcome};
use crate::errors::{Result, SdkError};
use crate::gen_signer::EddsaSigner;
use crate::payload_runtime::ActivationRuntime;

#[derive(Clone, Debug)]
pub struct TypedActivationPayload<R> {
    activation: ActivationPayload,
    _result: PhantomData<fn() -> R>,
}

impl<R> TypedActivationPayload<R> {
    pub fn new(activation: ActivationPayload) -> Self {
        Self {
            activation,
            _result: PhantomData,
        }
    }

    pub fn activation(&self) -> &ActivationPayload {
        &self.activation
    }

    pub fn into_activation(self) -> ActivationPayload {
        self.activation
    }

    pub fn with_metadata(mut self, metadata: UserOperationMetadata) -> Self {
        self.activation = self.activation.with_metadata(metadata);
        self
    }

    pub fn decode(&self, outcome: &TraceOutcome) -> core::result::Result<R, ActivationResultError>
    where
        R: BorshDeserialize,
    {
        outcome.result()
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
    ) -> Result<R>
    where
        R: BorshDeserialize,
    {
        self.execute_with_options(client, signer, &ActivationOptions::default())
            .await
    }

    pub async fn execute_with_options<S: EddsaSigner>(
        &self,
        client: &impl ActivationRuntime,
        signer: &S,
        options: &ActivationOptions,
    ) -> Result<R>
    where
        R: BorshDeserialize,
    {
        let activation_id = self.submit_with_options(client, signer, options).await?;
        let outcome = client.wait(activation_id).await?;
        self.decode(&outcome).map_err(SdkError::from)
    }
}
