use crate::types::{
    ActivationId, ActivationInfo, Base64Bytes, ClosedBlock, SimulateActivationResponse, TraceInfo,
    ViewResult,
};
use jsonrpsee::core::RpcResult;
use jsonrpsee::proc_macros::rpc;
use rpc_types::{
    EntityFaucetRequest, FundAccountRequest, GetAbiByContractCodeIdRequest,
    GetAbiByContractCodeIdResponse, GetAbiByContractIdRequest, GetAbiByContractIdResponse,
    GetActivationRequest, GetBlockRequest, GetComponentRequest, GetComponentResponse,
    GetContractRequest, GetContractResponse, GetCurrentBlockIndexRequest,
    GetCurrentBlockIndexResponse, GetEntityRequest, GetEntityResponse, GetStorageAtRequest,
    GetTraceRequest, SimulateActivationRequest, SubmitActivationRequest, ViewRequest,
};

#[cfg(feature = "openrpc")]
use open_rpc::open_rpc;

/// Gen Validator RPC API (v1.0.0).
///
/// This trait is expanded by `jsonrpsee` to generate both the client and the
/// server sides. The `#[rpc(namespace = "gen")]` attribute prepends `gen_` to
/// every `#[method(name)]` value, producing the full JSON-RPC wire name.
///
/// Rust function names remain `snake_case`; only the wire names are `camelCase`.
///
/// Every method accepts a single request struct from the `rpc-types` crate,
/// which decouples the wire API from internal `vm-primitives` types.
///
/// ## Method naming map
///
/// | Rust fn                       | `#[method(name)]`        | JSON-RPC wire name              |
/// |-------------------------------|--------------------------|---------------------------------|
/// | `submit_activation`           | `submitActivation`       | `gen_submitActivation`          |
/// | `view`                        | `view`                   | `gen_view`                      |
/// | `get_component`               | `getComponent`           | `gen_getComponent`              |
/// | `get_storage_at`              | `getStorageAt`           | `gen_getStorageAt`              |
/// | `get_block`                   | `getBlock`               | `gen_getBlock`                  |
/// | `get_current_block_index`     | `getCurrentBlockIndex`   | `gen_getCurrentBlockIndex`      |
/// | `get_contract`                | `getContract`            | `gen_getContract`               |
/// | `get_abi_by_contract_id`      | `getAbiByContractId`     | `gen_getAbiByContractId`        |
/// | `get_abi_by_contract_code_id` | `getAbiByContractCodeId` | `gen_getAbiByContractCodeId`    |
/// | `get_trace`                   | `getTrace`               | `gen_getTrace`                  |
/// | `get_entity`                  | `getEntity`              | `gen_getEntity`                 |
/// | `get_activation`              | `getActivation`          | `gen_getActivation`             |
/// | `simulate_activation`         | `simulateActivation`     | `gen_simulateActivation`       |
/// | `fund_account`                | `fundAccount`            | `gen_fundAccount`   (test-only) |
/// | `entity_faucet`               | `entityFaucet`           | `gen_entityFaucet`  (test-only) |
/// | `reset_state`                 | `resetState`             | `gen_resetState`    (test-only) |
///
/// ## Wire conventions
///
/// - All ID types (`EntityId`, `ActivationId`, `ComponentId`, `StorageKey`, `TraceId`)
///   are serialized as `0x`-prefixed hex strings by their `vm_primitives` serde impls.
/// - Binary blobs are encoded on the wire as base64 strings and are converted back into raw
///   `bytes::Bytes` values before reaching the service implementation.
/// - Every method accepts a single JSON object parameter containing its request fields.
#[cfg_attr(feature = "openrpc", open_rpc)]
#[rpc(server, client, namespace = "gen")]
pub trait ValidatorRpcApi {
    /// Sends a signed activation to the network.
    ///
    /// # Arguments
    /// - request: SubmitActivationRequest containing the base64-encoded activation payload
    ///
    /// # Returns
    /// - Activation ID assigned to the submitted activation
    ///
    /// # Errors
    /// - JSON-RPC InvalidParams on bad inputs
    /// - Server error on underlying failures
    #[method(name = "submitActivation")]
    async fn submit_activation(&self, request: SubmitActivationRequest) -> RpcResult<ActivationId>;

    /// Executes a read-only activation payload. No state changes occur.
    ///
    /// # Arguments
    /// - request: ViewRequest containing the base64-encoded read-only activation payload
    ///
    /// # Returns
    /// - Execution result bytes (opaque bytes, encoded as base64 on the wire)
    ///
    /// # Errors
    /// - JSON-RPC InvalidParams on bad inputs
    /// - Server error on underlying failures
    #[method(name = "view")]
    async fn view(&self, request: ViewRequest) -> RpcResult<ViewResult>;

    /// Returns component metadata and ABI.
    ///
    /// # Arguments
    /// - request: GetComponentRequest containing the GVM component identifier
    ///
    /// # Returns
    /// - GetComponentResponse (Component metadata and ABI)
    ///
    /// # Errors
    /// - JSON-RPC InvalidParams on bad inputs
    /// - Server error on underlying failures
    #[method(name = "getComponent")]
    async fn get_component(&self, request: GetComponentRequest) -> RpcResult<GetComponentResponse>;

    /// Returns the raw storage value for a component at a given key.
    ///
    /// # Arguments
    /// - request: GetStorageAtRequest containing the component ID and storage key
    ///
    /// # Returns
    /// - Base64Bytes or `null` if the key is missing
    ///
    /// # Errors
    /// - JSON-RPC InvalidParams on bad inputs
    /// - Server error on underlying failures
    #[method(name = "getStorageAt")]
    async fn get_storage_at(&self, request: GetStorageAtRequest) -> RpcResult<Option<Base64Bytes>>;

    /// Returns an aggregated closed block for a given block index.
    ///
    /// # Arguments
    /// - request: GetBlockRequest containing the block index
    ///
    /// # Returns
    /// - ClosedBlock aggregated from all shards
    ///
    /// # Errors
    /// - JSON-RPC InvalidParams on bad inputs
    /// - Server error if the fanout times out before all shards respond
    /// - Server error if any shard returns an error while serving the request
    #[method(name = "getBlock")]
    async fn get_block(&self, request: GetBlockRequest) -> RpcResult<ClosedBlock>;

    /// Returns the latest finalized block index known to this RPC unit.
    ///
    /// # Arguments
    /// - request: GetCurrentBlockIndexRequest
    ///
    /// # Returns
    /// - GetCurrentBlockIndexResponse containing the current finalized block index
    ///
    /// # Errors
    /// - Server unavailable if finalized block index is not cached yet
    #[method(name = "getCurrentBlockIndex")]
    async fn get_current_block_index(
        &self,
        request: GetCurrentBlockIndexRequest,
    ) -> RpcResult<GetCurrentBlockIndexResponse>;

    /// Returns contract metadata and ABI.
    ///
    /// # Arguments
    /// - request: GetContractRequest containing the GVM contract root identifier
    ///
    /// # Returns
    /// - GetContractResponse (Contract metadata and ABI)
    ///
    /// # Errors
    /// - JSON-RPC InvalidParams on bad inputs
    /// - Server error on underlying failures
    #[method(name = "getContract")]
    async fn get_contract(&self, request: GetContractRequest) -> RpcResult<GetContractResponse>;

    /// Returns contract ABIs by contract ID.
    ///
    /// # Arguments
    /// - request: GetAbiByContractIdRequest containing the GVM contract root identifier
    ///
    /// # Returns
    /// - GetAbiByContractIdResponse containing the ABIs for all contract components
    ///
    /// # Errors
    /// - JSON-RPC InvalidParams on bad inputs
    /// - Server error if contract not found or underlying failures
    #[method(name = "getAbiByContractId")]
    async fn get_abi_by_contract_id(
        &self,
        request: GetAbiByContractIdRequest,
    ) -> RpcResult<GetAbiByContractIdResponse>;

    /// Returns contract ABIs by contract code ID.
    ///
    /// # Arguments
    /// - request: GetAbiByContractCodeIdRequest containing the GVM contract code identifier
    ///
    /// # Returns
    /// - GetAbiByContractCodeIdResponse containing the ABIs for all contract components
    ///
    /// # Errors
    /// - JSON-RPC InvalidParams on bad inputs
    /// - Server error if contract code not found or underlying failures
    #[method(name = "getAbiByContractCodeId")]
    async fn get_abi_by_contract_code_id(
        &self,
        request: GetAbiByContractCodeIdRequest,
    ) -> RpcResult<GetAbiByContractCodeIdResponse>;

    /// Returns trace details by id.
    ///
    /// # Arguments
    /// - request: GetTraceRequest containing the trace/transaction ID
    ///
    /// # Returns
    /// - TraceInfo (Trace details including activation IDs)
    ///
    /// # Errors
    /// - JSON-RPC InvalidParams on bad inputs
    /// - Server error on underlying failures
    #[method(name = "getTrace")]
    async fn get_trace(&self, request: GetTraceRequest) -> RpcResult<TraceInfo>;

    /// Returns entity details by id.
    ///
    /// # Arguments
    /// - request: GetEntityRequest containing the entity ID
    ///
    /// # Returns
    /// - GetEntityResponse (Entity details including owner and components)
    ///
    /// # Errors
    /// - JSON-RPC InvalidParams on bad inputs
    /// - Server error on underlying failures
    #[method(name = "getEntity")]
    async fn get_entity(&self, request: GetEntityRequest) -> RpcResult<GetEntityResponse>;

    /// Returns activation details by id.
    ///
    /// # Arguments
    /// - request: GetActivationRequest containing the activation ID
    ///
    /// # Returns
    /// - ActivationInfo (Activation details if found, null otherwise)
    ///
    /// # Errors
    /// - JSON-RPC InvalidParams on bad inputs
    /// - Server error on underlying failures
    #[method(name = "getActivation")]
    async fn get_activation(
        &self,
        request: GetActivationRequest,
    ) -> RpcResult<Option<ActivationInfo>>;

    /// Simulates an activation without submitting it to the network.
    ///
    /// The activation is executed locally and all continuations are followed BFS-style.
    /// State queries are resolved against the specified block height (if provided).
    ///
    /// # Arguments
    /// - request: SimulateActivationRequest containing the base64-encoded activation payload and optional block height
    ///
    /// # Returns
    /// - JSON response with per-activation results (outcome, operation_results, activation bytes)
    ///
    /// # Errors
    /// - JSON-RPC InvalidParams if payload is not valid ExternalActivation
    /// - Server error if simulation execution fails
    #[method(name = "simulateActivation")]
    async fn simulate_activation(
        &self,
        request: SimulateActivationRequest,
    ) -> RpcResult<SimulateActivationResponse>;

    /// [Test] Funds an account with a specific amount.
    ///
    /// # Arguments
    /// - request: FundAccountRequest containing the entity ID and amount
    ///
    /// # Returns
    /// - Success (true on success)
    ///
    /// # Errors
    /// - JSON-RPC InvalidParams on bad inputs
    /// - Server error on underlying failures
    #[method(name = "fundAccount")]
    async fn fund_account(&self, request: FundAccountRequest) -> RpcResult<bool>;

    /// Create an entity which eventually, will have an initialized balance to test your smart contracts,
    /// apps, and blockchain integrations.
    ///
    /// # Arguments
    /// - request: EntityFaucetRequest containing the entity ID to create
    ///
    /// # Returns
    /// - Activation ID of the submitted activation
    ///
    /// # Errors
    /// - JSON-RPC InvalidParams if entity_id is invalid
    /// - Server error if submission fails
    #[method(name = "entityFaucet")]
    async fn entity_faucet(&self, request: EntityFaucetRequest) -> RpcResult<ActivationId>;

    /// [Test] Resets the blockchain state to genesis.
    ///
    /// # Returns
    /// - Success (true on success)
    ///
    /// # Errors
    /// - Server error on underlying failures
    #[method(name = "resetState")]
    async fn reset_state(&self) -> RpcResult<bool>;
}
