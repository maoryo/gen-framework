//! Contract runtime helper.

use borsh::{BorshDeserialize, BorshSerialize};
use gen_rpc_client::conversions;
use vm_primitives::UserOperationMetadata;
use vm_primitives::gvm::{GvmComponentId, GvmContract};

use crate::{
    FromContract,
    activation_result::TraceReceipt,
    client::Client,
    errors::{Result, SdkError},
    transport::Transport,
};

/// Strongly-typed handle for invoking a deployed contract.
pub struct Contract<T: Transport> {
    /// Contract component ID.
    component_id: GvmComponentId,
    /// Client used to execute RPC calls and poll activations.
    client: Client<T>,
    /// Optional user-provided operation metadata (e.g., delegated access modifiers).
    /// The granter is set by the kernel to the caller's origin.
    metadata: Option<UserOperationMetadata>,
}

impl<T: Transport> Contract<T> {
    /// Create a new contract handle.
    ///
    /// Note: this constructor is **id-first** (`component_id, client`) to match the common usage
    /// pattern where the client is constant and only the target component changes.
    pub fn new(component_id: GvmComponentId, client: Client<T>) -> Self {
        Self {
            component_id,
            client,
            metadata: None,
        }
    }

    /// Sets operation metadata for subsequent calls.
    ///
    /// # Example
    /// ```ignore
    /// let metadata = UserOperationMetadata::default().with_delegated_access(container);
    /// client.at(component_id).with_metadata(metadata).call("func", args).await?;
    /// ```
    pub fn with_metadata(mut self, metadata: UserOperationMetadata) -> Self {
        self.metadata = Some(metadata);
        self
    }

    pub fn component_id(&self) -> &GvmComponentId {
        &self.component_id
    }

    /// Returns this contract's `GvmContract` identifier.
    ///
    /// This is a convenience wrapper around `self.component_id().to_gvm_contract()`.
    pub fn gvm_contract(&self) -> GvmContract {
        self.component_id.to_gvm_contract()
    }

    pub fn client(&self) -> &Client<T> {
        &self.client
    }

    pub fn transport(&self) -> &T {
        self.client.transport()
    }

    /// Invoke a state-changing contract function via `/call`.
    ///
    /// This is a **non-blocking** operation. It returns a [`TraceReceipt<T, R>`], which contains
    /// the activation ID and can trace continuations to decode the typed result `R`.
    ///
    /// `R` is inferred at the call site (typically from the surrounding function signature)
    /// and must implement `BorshDeserialize` for result decoding.
    pub async fn call<A, R>(&self, func: &str, args: A) -> Result<TraceReceipt<T, R>>
    where
        A: BorshSerialize + Send + Sync,
        R: BorshDeserialize,
    {
        let activation_id = self
            .client
            .transport()
            .send_call(&self.component_id, func, args, self.metadata.clone())
            .await?;
        let rpc_activation_id = conversions::activation_id_to_rpc(activation_id);
        Ok(self.client.trace_receipt(rpc_activation_id))
    }

    /// Invoke a state-changing contract function via `/call`, expecting no return value.
    ///
    /// This is a convenience wrapper around [`Self::call`] that fixes the receipt type to `()`,
    /// which makes common “fire-and-forget” calls easier to write without turbofish.
    pub async fn call_no_return<A>(&self, func: &str, args: A) -> Result<TraceReceipt<T, ()>>
    where
        A: BorshSerialize + Send + Sync,
    {
        self.call::<A, ()>(func, args).await
    }

    /// Invoke a read-only contract function via `/view`.
    pub async fn view<A, R>(&self, func: &str, args: A) -> Result<R>
    where
        A: BorshSerialize + Send + Sync,
        R: BorshDeserialize,
    {
        let bytes = self
            .client
            .transport()
            .send_view(&self.component_id, func, args)
            .await?;
        R::try_from_slice(&bytes).map_err(|err| SdkError::Decode(err.to_string()))
    }
}

/// `FromContract` is what powers [`crate::Client::at`].
///
/// `Client::at(component_id)` always constructs a generic [`Contract`] first and then turns it into
/// the requested typed wrapper `C` via `C: FromContract<T>`.
///
/// We implement it for `Contract` itself so callers can write:
/// `let contract: Contract<_> = client.at(component_id);`
/// and keep the same id-first ergonomics even without generated bindings.
impl<T: Transport> FromContract<T> for Contract<T> {
    fn from_contract(contract: Contract<T>) -> Self {
        contract
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    use crate::MockTransport;
    use crate::NoWaitStrategy;
    use crate::test_utils::test_component_id;
    use vm_primitives::ActivationId;
    use vm_primitives::{EntityId, H256};

    #[tokio::test]
    async fn call_returns_activation_id() {
        let transport = MockTransport::new();
        let expected = ActivationId::new(H256::from_bytes([1; 32]), EntityId::from_bytes([2; 32]));
        transport.push_call_response(Ok(expected));

        let client = Client::builder()
            .transport(transport)
            .wait_strategy(Arc::new(NoWaitStrategy))
            .build();
        let contract = Contract::new(test_component_id(), client);
        let receipt = contract
            .call::<_, ()>("set", (1u64,))
            .await
            .expect("call result");
        assert_eq!(
            receipt.activation_id(),
            &conversions::activation_id_to_rpc(expected)
        );
    }

    #[tokio::test]
    async fn call_no_return_returns_activation_id_without_type_annotations() {
        let transport = MockTransport::new();
        let expected = ActivationId::new(H256::from_bytes([5; 32]), EntityId::from_bytes([6; 32]));
        transport.push_call_response(Ok(expected));

        let client = Client::builder()
            .transport(transport)
            .wait_strategy(Arc::new(NoWaitStrategy))
            .build();
        let contract = Contract::new(test_component_id(), client);

        let receipt = contract
            .call_no_return("set", (1u64,))
            .await
            .expect("call_no_return result");
        assert_eq!(
            receipt.activation_id(),
            &conversions::activation_id_to_rpc(expected)
        );
    }

    #[tokio::test]
    async fn call_propagates_transport_errors() {
        let transport = MockTransport::new();
        transport.push_call_response(Err(crate::errors::TransportError::Other {
            message: "boom".into(),
        }
        .into()));

        let client = Client::builder()
            .transport(transport)
            .wait_strategy(Arc::new(NoWaitStrategy))
            .build();
        let contract = Contract::new(test_component_id(), client);
        let err = contract
            .call::<_, ()>("set", (1u64,))
            .await
            .expect_err("should fail");
        assert!(matches!(err, SdkError::Transport(_)));
    }

    #[tokio::test]
    async fn view_decodes_successful_response() {
        let transport = MockTransport::new();
        transport.push_view_response(Ok(encode(&42u64)));

        let client = Client::builder()
            .transport(transport)
            .wait_strategy(Arc::new(NoWaitStrategy))
            .build();
        let contract = Contract::new(test_component_id(), client);
        let value: u64 = contract.view("get", ()).await.expect("view result");
        assert_eq!(value, 42);
    }

    #[tokio::test]
    async fn view_returns_error_when_decode_fails() {
        let transport = MockTransport::new();
        transport.push_view_response(Ok(vec![0u8; 1])); // invalid borsh data

        let client = Client::builder()
            .transport(transport)
            .wait_strategy(Arc::new(NoWaitStrategy))
            .build();
        let contract = Contract::new(test_component_id(), client);
        let err = contract
            .view::<_, u64>("get", ())
            .await
            .expect_err("should fail");
        assert!(matches!(err, SdkError::Decode(_)));
    }

    fn encode<T: BorshSerialize>(value: &T) -> Vec<u8> {
        let mut buf = Vec::new();
        value.serialize(&mut buf).expect("borsh encode");
        buf
    }
}
