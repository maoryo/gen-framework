//! Transport traits and support implementations.

use async_trait::async_trait;
use borsh::BorshSerialize;

use crate::errors::Result;
use gen_rpc_client::types::{ActivationId as RpcActivationId, ActivationInfo};
use vm_primitives::UserOperationMetadata;
use vm_primitives::{ActivationId, gvm::GvmComponentId};

/// Contract transport abstraction layered over `/call` and `/view` endpoints.
#[async_trait(?Send)]
pub trait Transport: Clone {
    /// Sends a state-changing call to the contract.
    ///
    /// # Arguments
    ///
    /// * `contract` - Target contract component ID.
    /// * `func` - The name of the contract function to invoke.
    /// * `args` - Arguments to pass to the contract function, must implement [`BorshSerialize`].
    /// * `metadata` - Optional user-provided operation metadata (e.g., delegated access modifiers).
    ///   The granter is set by the kernel to the caller's origin.
    ///
    /// # Returns
    ///
    /// Returns an activation ID that can be used to track this call.
    ///
    /// # Errors
    ///
    /// Returns an [`SdkError`] if the call fails (e.g. transport error, encoding/decoding error, or server error).
    async fn send_call<A: BorshSerialize>(
        &self,
        contract: &GvmComponentId,
        func: &str,
        args: A,
        metadata: Option<UserOperationMetadata>,
    ) -> Result<ActivationId>;

    /// Sends a read-only view call to the contract.
    ///
    /// # Arguments
    ///
    /// * `contract` - Target contract component ID.
    /// * `func` - The name of the contract function to invoke.
    /// * `args` - Arguments to pass to the contract function, must implement [`BorshSerialize`].
    ///
    /// # Returns
    ///
    /// Returns the raw bytes from the contract's borsh-encoded return value on success.
    ///
    /// # Errors
    ///
    /// Returns an [`SdkError`] if the operation fails (e.g. transport error, encoding/decoding error, or server error).
    async fn send_view<A: BorshSerialize>(
        &self,
        contract: &GvmComponentId,
        func: &str,
        args: A,
    ) -> Result<Vec<u8>>;

    /// Fetches activation info for an RPC activation id (one-shot).
    ///
    /// This is a **non-blocking** best-effort fetch: it returns `Ok(None)` if the activation is
    /// not available yet (or does not exist), and `Ok(Some(_))` once the activation info can be
    /// retrieved.
    ///
    /// Waiting/polling policy (timeouts, retry strategy, status checks) is intentionally handled
    /// at a higher layer in the SDK.
    ///
    /// # Arguments
    ///
    /// * `activation_id` - RPC activation id to fetch activation info for.
    ///
    /// # Returns
    ///
    /// Returns `Ok(None)` if activation info is not available yet (or does not exist), and
    /// `Ok(Some(_))` when activation info can be retrieved.
    ///
    /// # Errors
    ///
    /// Returns an [`SdkError`] if the fetch fails due to transport, server, or decoding errors.
    async fn get_activation_info(
        &self,
        activation_id: RpcActivationId,
    ) -> Result<Option<ActivationInfo>>;
}
