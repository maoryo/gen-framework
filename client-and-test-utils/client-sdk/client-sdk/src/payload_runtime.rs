use async_trait::async_trait;
use gen_rpc_client::types::ActivationId;

use crate::activation_options::ActivationOptions;
use crate::activation_result::TraceOutcome;
use crate::errors::Result;
use crate::gen_client::GenClient;
use crate::gen_signer::GenSigner;
use crate::payload::{ActivationPayload, ViewPayload};

#[async_trait(?Send)]
/// Runtime surface for signed activation payload execution.
pub trait ActivationRuntime {
    /// Signs and submits an activation payload with default activation options.
    async fn sign_and_submit_activation(
        &self,
        signer: &GenSigner,
        payload: &ActivationPayload,
    ) -> Result<ActivationId> {
        self.sign_and_submit_activation_with_options(signer, payload, &ActivationOptions::default())
            .await
    }

    /// Signs and submits an activation payload using caller-supplied options.
    async fn sign_and_submit_activation_with_options(
        &self,
        signer: &GenSigner,
        payload: &ActivationPayload,
        options: &ActivationOptions,
    ) -> Result<ActivationId>;

    /// Waits for a submitted activation to finish and returns its outcome.
    async fn wait(&self, activation_id: ActivationId) -> Result<TraceOutcome>;
}

#[async_trait(?Send)]
/// Runtime surface for executing typed view payloads.
pub trait ViewRuntime {
    /// Executes a view payload and returns the raw response bytes.
    async fn view(&self, payload: &ViewPayload) -> Result<Vec<u8>>;
}

/// Combined runtime surface for activation and view payload execution.
pub trait PayloadRuntime: ActivationRuntime + ViewRuntime {}

impl<T: ActivationRuntime + ViewRuntime> PayloadRuntime for T {}

#[async_trait(?Send)]
impl ActivationRuntime for GenClient {
    async fn sign_and_submit_activation_with_options(
        &self,
        signer: &GenSigner,
        payload: &ActivationPayload,
        options: &ActivationOptions,
    ) -> Result<ActivationId> {
        GenClient::sign_and_submit_activation_with_options(self, signer, payload, options).await
    }

    async fn wait(&self, activation_id: ActivationId) -> Result<TraceOutcome> {
        GenClient::wait(self, activation_id).await
    }
}

#[async_trait(?Send)]
impl ViewRuntime for GenClient {
    async fn view(&self, payload: &ViewPayload) -> Result<Vec<u8>> {
        GenClient::view(self, payload).await
    }
}
