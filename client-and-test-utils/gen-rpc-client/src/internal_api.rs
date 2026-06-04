//! Internal validator JSON-RPC API (Gen-internal callers only).
//!
//! Namespace `gen_internal_*`. External integrators should use [`GenRpcApiClient`](crate::GenRpcApiClient)
//! with canonical wire activations instead.
//!
//! On gRPC, the same logical API is the `InternalGenRpc` protobuf service on [`GrpcClient`](crate::GrpcClient).

use jsonrpsee::core::RpcResult;
use jsonrpsee::proc_macros::rpc;

use crate::types::{ActivationId, Amount, Base64Bytes, EntityId, ViewResult};

/// Internal validator JSON-RPC API (GenExternalActivation / GenReadOnlyActivation).
///
/// Namespace `gen_internal`; wire method names are `submit_activation` and `view`
/// (same as external API but under a separate namespace).
#[rpc(server, client, namespace = "gen_internal")]
pub trait InternalGenRpcApi {
    /// Sends a signed activation using the internal format (GenExternalActivation).
    #[method(name = "submit_activation")]
    async fn internal_submit_activation(&self, payload: Base64Bytes) -> RpcResult<ActivationId>;

    /// Executes a read-only activation using the internal format (GenReadOnlyActivation).
    #[method(name = "view")]
    async fn internal_view(&self, payload: Base64Bytes) -> RpcResult<ViewResult>;

    /// Returns the GCI (native token) balance for an entity.
    #[method(name = "gci_get_balance")]
    async fn gci_get_balance(&self, entity_id: EntityId) -> RpcResult<Amount>;
}
