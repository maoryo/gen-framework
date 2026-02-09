//! Mock transport implementation for testing.

#[cfg(test)]
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
};

use async_trait::async_trait;
use borsh::BorshSerialize;
use vm_primitives::UserOperationMetadata;
use vm_primitives::{ActivationId, gvm::GvmComponentId};

use crate::{
    errors::{Result, SdkError, TransportError},
    transport::Transport,
};
#[cfg(test)]
use gen_rpc_client::types::{ActivationId as RpcActivationId, ActivationInfo};

#[cfg(test)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordedCall {
    pub contract: GvmComponentId,
    pub func: String,
    pub args: Vec<u8>,
    pub metadata: Option<UserOperationMetadata>,
}

#[cfg(test)]
/// In-memory transport usable in unit tests.
#[derive(Debug, Clone, Default)]
pub struct MockTransport {
    call_responses: Arc<Mutex<VecDeque<Result<ActivationId>>>>,
    view_responses: Arc<Mutex<VecDeque<Result<Vec<u8>>>>>,
    activation_info_responses: Arc<Mutex<VecDeque<Result<Option<ActivationInfo>>>>>,
    calls: Arc<Mutex<VecDeque<RecordedCall>>>,
}

#[cfg(test)]
impl MockTransport {
    /// Create an empty mock transport.
    pub fn new() -> Self {
        Self::default()
    }

    /// Queue the next `/call` response.
    pub fn push_call_response(&self, resp: Result<ActivationId>) {
        self.call_responses
            .lock()
            .expect("poisoned call responses")
            .push_back(resp);
    }

    /// Queue the next `/view` response.
    pub fn push_view_response(&self, resp: Result<Vec<u8>>) {
        self.view_responses
            .lock()
            .expect("poisoned view responses")
            .push_back(resp);
    }

    /// Queue the next activation-info response.
    pub fn push_activation_info_response(&self, resp: Result<Option<ActivationInfo>>) {
        self.activation_info_responses
            .lock()
            .expect("poisoned activation info responses")
            .push_back(resp);
    }

    /// Drains all recorded `/call` invocations (FIFO).
    pub fn drain_calls(&self) -> Vec<RecordedCall> {
        let mut calls = self.calls.lock().expect("poisoned calls");
        calls.drain(..).collect()
    }

    fn pop_response<T>(queue: &Arc<Mutex<VecDeque<Result<T>>>>, empty_label: &str) -> Result<T> {
        queue
            .lock()
            .map_err(|_| TransportError::Other {
                message: "poisoned queue".into(),
            })?
            .pop_front()
            .ok_or_else(|| TransportError::Other {
                message: format!("mock transport missing queued {empty_label} response"),
            })?
    }
}

#[cfg(test)]
#[async_trait(?Send)]
impl Transport for MockTransport {
    async fn send_call<A: BorshSerialize>(
        &self,
        contract: &GvmComponentId,
        func: &str,
        args: A,
        metadata: Option<UserOperationMetadata>,
    ) -> Result<ActivationId> {
        let args = borsh::to_vec(&args).map_err(|err| SdkError::Encode(err.to_string()))?;
        self.calls
            .lock()
            .map_err(|_| TransportError::Other {
                message: "poisoned calls".into(),
            })?
            .push_back(RecordedCall {
                contract: *contract,
                func: func.to_string(),
                args,
                metadata,
            });
        Self::pop_response(&self.call_responses, "call")
    }

    async fn send_view<A: BorshSerialize>(
        &self,
        _contract: &GvmComponentId,
        _func: &str,
        _args: A,
    ) -> Result<Vec<u8>> {
        Self::pop_response(&self.view_responses, "view")
    }

    async fn get_activation_info(
        &self,
        _activation_id: RpcActivationId,
    ) -> Result<Option<ActivationInfo>> {
        Self::pop_response(&self.activation_info_responses, "activation info")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_utils::test_component_id;
    use vm_primitives::{EntityId, H256};

    #[tokio::test]
    async fn mock_transport_returns_queued_responses() {
        let transport = MockTransport::new();
        transport.push_view_response(Ok(vec![1, 2, 3]));

        let component_id = test_component_id();
        let bytes = transport
            .send_view(&component_id, "get", ())
            .await
            .expect("response");
        assert_eq!(bytes, vec![1, 2, 3]);
    }

    #[tokio::test]
    async fn mock_transport_errors_when_queue_empty() {
        let transport = MockTransport::new();
        let component_id = test_component_id();
        let err = transport
            .send_view(&component_id, "get", ())
            .await
            .expect_err("missing response");
        assert!(matches!(err, SdkError::Transport(_)));
    }

    #[tokio::test]
    async fn mock_transport_returns_queued_call_activation_id() {
        let transport = MockTransport::new();
        let expected = ActivationId::new(H256::from_bytes([3; 32]), EntityId::from_bytes([4; 32]));
        transport.push_call_response(Ok(expected));

        let component_id = test_component_id();
        let activation_id = transport
            .send_call(&component_id, "set", (), None)
            .await
            .expect("call response");
        assert_eq!(activation_id, expected);
    }
}
