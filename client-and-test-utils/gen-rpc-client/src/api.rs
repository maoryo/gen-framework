use crate::types::{
    ActivationId, Base64Bytes, GetActivationResponse, GetBlockResponse, GetTraceResponse,
    SimulateActivationResponse, ViewResult,
};
use jsonrpsee::core::RpcResult;
use jsonrpsee::proc_macros::rpc;
use rpc_types::{
    GetAbiByContractCodeIdRequest, GetAbiByContractCodeIdResponse, GetAbiByContractIdRequest,
    GetAbiByContractIdResponse, GetAccountRequest, GetAccountResponse, GetActivationRequest,
    GetBalanceRequest, GetBalancesRequest, GetBalancesResponse, GetBlockRequest,
    GetComponentRequest, GetComponentResponse, GetContractRequest, GetContractResponse,
    GetCurrentBlockIndexRequest, GetCurrentBlockIndexResponse, GetStorageAtRequest,
    GetTraceRequest, GetVersionRequest, GetVersionResponse, SimulateActivationRequest,
    SubmitActivationRequest, ViewRequest,
};

#[cfg(feature = "openrpc")]
use open_rpc::open_rpc;

/// Gen Validator RPC API.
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
/// | `get_balance`                 | `getBalance`             | `gen_getBalance`                |
/// | `get_balances`                | `getBalances`            | `gen_getBalances`               |
/// | `get_component`               | `getComponent`           | `gen_getComponent`              |
/// | `get_storage_at`              | `getStorageAt`           | `gen_getStorageAt`              |
/// | `get_block`                   | `getBlock`               | `gen_getBlock`                  |
/// | `get_current_block_index`     | `getCurrentBlockIndex`   | `gen_getCurrentBlockIndex`      |
/// | `get_version`                 | `getVersion`             | `gen_getVersion`                |
/// | `get_contract`                | `getContract`            | `gen_getContract`               |
/// | `get_abi_by_contract_id`      | `getAbiByContractId`     | `gen_getAbiByContractId`        |
/// | `get_abi_by_contract_code_id` | `getAbiByContractCodeId` | `gen_getAbiByContractCodeId`    |
/// | `get_trace`                   | `getTrace`               | `gen_getTrace`                  |
/// | `get_account`                 | `getAccount`             | `gen_getAccount`                |
/// | `get_activation`              | `getActivation`          | `gen_getActivation`             |
/// | `simulate_activation`         | `simulateActivation`     | `gen_simulateActivation`        |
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
pub trait GenRpcApi {
    /// Sends a signed activation to the network.
    ///
    /// # Arguments
    /// - request: The base64-encoded signed activation payload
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
    /// - request: The base64-encoded read-only activation payload
    ///
    /// # Returns
    /// - Opaque result bytes, encoded as base64 on the wire.
    ///
    /// # Errors
    /// - JSON-RPC InvalidParams on bad inputs
    /// - Server error on underlying failures
    #[method(name = "view")]
    async fn view(&self, request: ViewRequest) -> RpcResult<ViewResult>;

    /// Returns the routed fungible balance for an account.
    ///
    /// # Arguments
    /// - request: The account to query and an optional contract override
    ///
    /// # Returns
    /// - Balance for the requested contract, or for the configured GEN contract when omitted.
    ///
    /// # Errors
    /// - JSON-RPC InvalidParams on bad inputs
    /// - Server error on underlying failures
    #[method(name = "getBalance")]
    async fn get_balance(&self, request: GetBalanceRequest) -> RpcResult<rpc_types::Amount>;

    /// Returns all configured fungible balances for an account.
    ///
    /// # Arguments
    /// - request: The account whose balances should be returned
    ///
    /// # Returns
    /// - Balances for the account, keyed by contract.
    ///
    /// # Errors
    /// - JSON-RPC InvalidParams on bad inputs
    /// - Server error on underlying failures
    #[method(name = "getBalances")]
    async fn get_balances(&self, request: GetBalancesRequest) -> RpcResult<GetBalancesResponse>;

    /// Returns component metadata and ABI.
    ///
    /// # Arguments
    /// - request: The GVM component identifier to look up
    ///
    /// # Returns
    /// - Component metadata, ABI, and owner
    ///
    /// # Errors
    /// - JSON-RPC InvalidParams on bad inputs
    /// - Server error on underlying failures
    #[method(name = "getComponent")]
    async fn get_component(&self, request: GetComponentRequest) -> RpcResult<GetComponentResponse>;

    /// Returns the raw storage value for a component at a given key.
    ///
    /// # Arguments
    /// - request: The component ID and 32-byte storage key to query
    ///
    /// # Returns
    /// - The raw storage value as base64 bytes, or null if the key is missing.
    ///
    /// # Errors
    /// - JSON-RPC InvalidParams on bad inputs
    /// - Server error on underlying failures
    #[method(name = "getStorageAt")]
    async fn get_storage_at(&self, request: GetStorageAtRequest) -> RpcResult<Option<Base64Bytes>>;

    /// Returns an aggregated closed block for a given block index.
    ///
    /// # Arguments
    /// - request: The block index to query
    ///
    /// # Returns
    /// - Closed block aggregated from all shards.
    ///
    /// # Errors
    /// - JSON-RPC InvalidParams on bad inputs
    /// - Server error if the fanout times out before all shards respond
    /// - Server error if any shard returns an error while serving the request
    #[method(name = "getBlock")]
    async fn get_block(&self, request: GetBlockRequest) -> RpcResult<GetBlockResponse>;

    /// Returns the latest finalized block index known to this RPC unit.
    ///
    /// # Arguments
    /// - request: Empty request object (no parameters required)
    ///
    /// # Returns
    /// - The current finalized block index.
    ///
    /// # Errors
    /// - Server unavailable if finalized block index is not cached yet
    #[method(name = "getCurrentBlockIndex")]
    async fn get_current_block_index(
        &self,
        request: GetCurrentBlockIndexRequest,
    ) -> RpcResult<GetCurrentBlockIndexResponse>;

    /// Returns the artifact release version and developer-owned RPC protocol version.
    ///
    /// # Arguments
    /// - request: GetVersionRequest
    ///
    /// # Returns
    /// - GetVersionResponse containing the running artifact release version and RPC protocol version
    ///
    /// # Errors
    /// - Server error on underlying failures
    #[method(name = "getVersion")]
    async fn get_version(&self, request: GetVersionRequest) -> RpcResult<GetVersionResponse>;

    /// Returns contract metadata and ABI.
    ///
    /// # Arguments
    /// - request: The GVM contract root identifier to look up
    ///
    /// # Returns
    /// - Contract metadata, ABIs, and details
    ///
    /// # Errors
    /// - JSON-RPC InvalidParams on bad inputs
    /// - Server error on underlying failures
    #[method(name = "getContract")]
    async fn get_contract(&self, request: GetContractRequest) -> RpcResult<GetContractResponse>;

    /// Returns contract ABIs by contract ID.
    ///
    /// # Arguments
    /// - request: The GVM contract root identifier to query ABIs for
    ///
    /// # Returns
    /// - ABIs for all components in the contract.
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
    /// - request: The GVM contract code identifier to query ABIs for
    ///
    /// # Returns
    /// - ABIs for all components in the contract code.
    ///
    /// # Errors
    /// - JSON-RPC InvalidParams on bad inputs
    /// - Server error if contract code not found or underlying failures
    #[method(name = "getAbiByContractCodeId")]
    async fn get_abi_by_contract_code_id(
        &self,
        request: GetAbiByContractCodeIdRequest,
    ) -> RpcResult<GetAbiByContractCodeIdResponse>;

    /// Returns trace details by ID.
    ///
    /// # Arguments
    /// - request: The trace/transaction ID to look up
    ///
    /// # Returns
    /// - Trace details including activation IDs.
    ///
    /// # Errors
    /// - JSON-RPC InvalidParams on bad inputs
    /// - Server error on underlying failures
    #[method(name = "getTrace")]
    async fn get_trace(&self, request: GetTraceRequest) -> RpcResult<GetTraceResponse>;

    /// Returns account details by ID.
    ///
    /// # Arguments
    /// - request: The account to look up
    ///
    /// # Returns
    /// - Account details including owner and installed components.
    ///
    /// # Errors
    /// - JSON-RPC InvalidParams on bad inputs
    /// - Server error on underlying failures
    #[method(name = "getAccount")]
    async fn get_account(&self, request: GetAccountRequest) -> RpcResult<GetAccountResponse>;

    /// Returns activation details by ID.
    ///
    /// # Arguments
    /// - request: The activation ID to look up
    ///
    /// # Returns
    /// - Activation details for the requested activation.
    ///
    /// # Errors
    /// - JSON-RPC InvalidParams on bad inputs
    /// - Server error on underlying failures
    #[method(name = "getActivation")]
    async fn get_activation(
        &self,
        request: GetActivationRequest,
    ) -> RpcResult<GetActivationResponse>;

    /// Simulates an activation without submitting it to the network.
    ///
    /// The activation is executed locally and all continuations are followed in BFS order.
    /// State queries are resolved against the specified block height (if provided).
    ///
    /// # Arguments
    /// - request: The base64-encoded activation payload and optional block height for state reads
    ///
    /// # Returns
    /// - Per-activation simulation results including outcome, operation results, and activation bytes.
    ///
    /// # Errors
    /// - JSON-RPC InvalidParams if payload is not a valid canonical wire `GenExternalActivation`
    /// - Server error if simulation execution fails
    #[method(name = "simulateActivation")]
    async fn simulate_activation(
        &self,
        request: SimulateActivationRequest,
    ) -> RpcResult<SimulateActivationResponse>;
}
