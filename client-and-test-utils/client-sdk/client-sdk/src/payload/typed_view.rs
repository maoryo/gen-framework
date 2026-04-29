use std::marker::PhantomData;

use borsh::BorshDeserialize;
use vm_primitives::UserOperationMetadata;

use super::ViewPayload;
use crate::errors::{Result, SdkError};
use crate::payload_runtime::ViewRuntime;

#[derive(Clone, Debug)]
pub struct TypedViewPayload<R> {
    view: ViewPayload,
    _result: PhantomData<fn() -> R>,
}

impl<R> TypedViewPayload<R> {
    pub fn new(view: ViewPayload) -> Self {
        Self {
            view,
            _result: PhantomData,
        }
    }

    pub fn view(&self) -> &ViewPayload {
        &self.view
    }

    pub fn into_view(self) -> ViewPayload {
        self.view
    }

    pub fn with_metadata(mut self, metadata: UserOperationMetadata) -> Self {
        self.view = self.view.with_metadata(metadata);
        self
    }

    pub fn decode(&self, bytes: &[u8]) -> core::result::Result<R, SdkError>
    where
        R: BorshDeserialize,
    {
        R::try_from_slice(bytes).map_err(|err| SdkError::Decode(err.to_string()))
    }

    pub async fn execute(&self, client: &impl ViewRuntime) -> Result<R>
    where
        R: BorshDeserialize,
    {
        let bytes = client.view(self.view()).await?;
        self.decode(&bytes)
    }
}
