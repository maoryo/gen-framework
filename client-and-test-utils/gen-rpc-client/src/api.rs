use crate::types::{
    ActivationId, ActivationInfo, Amount, Base64Bytes, BlockIndex, ClosedBlock, ComponentId,
    EntityId, GvmComponentId, RunTraceJsonResponse, StorageKey, TraceId, TraceInfo, ViewResult,
};
use jsonrpsee::core::RpcResult;
use jsonrpsee::proc_macros::rpc;
use rpc_types::{
    GetAbiByContractCodeIdResponse, GetAbiByContractIdResponse, GetComponentResponse,
    GetContractResponse, GetEntityResponse,
};
use vm_primitives::gvm::{GvmContract, GvmContractCodeId};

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
/// ## Method naming map
///
/// | Rust fn                       | `#[method(name)]`        | JSON-RPC wire name              |
/// |-------------------------------|--------------------------|---------------------------------|
/// | `send_activation`             | `submitActivation`       | `gen_submitActivation`          |
/// | `view`                        | `view`                   | `gen_view`                      |
/// | `get_component`               | `getComponent`           | `gen_getComponent`              |
/// | `get_storage_at`              | `getStorageAt`           | `gen_getStorageAt`              |
/// | `get_block`                   | `getBlock`               | `gen_getBlock`                  |
/// | `get_contract`                | `getContract`            | `gen_getContract`               |
/// | `get_abi_by_contract_id`      | `getAbiByContractId`     | `gen_getAbiByContractId`        |
/// | `get_abi_by_contract_code_id` | `getAbiByContractCodeId` | `gen_getAbiByContractCodeId`    |
/// | `get_trace`                   | `getTrace`               | `gen_getTrace`                  |
/// | `get_entity`                  | `getEntity`              | `gen_getEntity`                 |
/// | `get_activation`              | `getActivation`          | `gen_getActivation`             |
/// | `run_trace`                   | `runTrace`               | `gen_runTrace`                  |
/// | `fund_account`                | `fundAccount`            | `gen_fundAccount`   (test-only) |
/// | `entity_faucet`               | `entityFaucet`           | `gen_entityFaucet`  (test-only) |
/// | `reset_state`                 | `resetState`             | `gen_resetState`    (test-only) |
///
/// ## Wire conventions
///
/// - Parameters that represent ids/addresses are hex strings prefixed with `0x`.
/// - Binary blobs are encoded on the wire as base64 strings and are converted back into raw
///   `bytes::Bytes` values before reaching the service implementation.
/// - Validation occurs in the server adapter, returning JSON-RPC InvalidParams on bad inputs.
#[cfg_attr(feature = "openrpc", open_rpc)]
#[rpc(server, client, namespace = "gen")]
pub trait ValidatorRpcApi {
    /// Sends a signed activation to the network. The server adapter enforces non-empty payload and signature.
    ///
    /// # Arguments
    /// - payload (Base64-encoded activation bytes): The activation payload encoded as base64
    /// - signature (Base64-encoded signature): Signature over the payload, encoded as base64
    ///
    /// # Returns
    /// - Activation ID (The activation ID (`0x<128_hex_chars>`) assigned to the submitted activation)
    ///
    /// # Errors
    /// - JSON-RPC InvalidParams on bad inputs
    /// - Server error on underlying failures
    #[method(name = "submitActivation")]
    async fn send_activation(&self, payload: Base64Bytes) -> RpcResult<ActivationId>;

    /// Executes a read-only activation payload. No state changes occur.
    ///
    /// # Arguments
    /// - payload (Base64-encoded read-only activation payload): The read-only activation payload encoded as base64
    ///
    /// # Returns
    /// - Execution result bytes (opaque bytes, encoded as base64 on the wire)
    ///
    /// # Errors
    /// - JSON-RPC InvalidParams on bad inputs
    /// - Server error on underlying failures
    #[method(name = "view")]
    async fn view(&self, payload: Base64Bytes) -> RpcResult<ViewResult>;

    /// Returns component metadata and ABI.
    ///
    /// # Arguments
    /// - `id` (GvmComponentId): GVM component identifier (`0x<...>`) that uniquely identifies the component
    ///
    /// # Returns
    /// - GetComponentResponse (Component metadata and ABI)
    ///
    /// # Errors
    /// - JSON-RPC InvalidParams on bad inputs
    /// - Server error on underlying failures
    #[method(name = "getComponent")]
    async fn get_component(&self, id: GvmComponentId) -> RpcResult<GetComponentResponse>;

    /// Returns the raw storage value for a component at a given key.
    ///
    /// # Arguments
    /// - component_id: Component ID (`0x<...>`) identifying the target component
    /// - key: 32-byte storage key (`0x<64_hex_chars>`) scoped to the component
    ///
    /// # Returns
    /// - Base64Bytes or `null` if the key is missing
    ///
    /// # Errors
    /// - JSON-RPC InvalidParams on bad inputs
    /// - Server error on underlying failures
    #[method(name = "getStorageAt")]
    async fn get_storage_at(
        &self,
        component_id: ComponentId,
        key: StorageKey,
    ) -> RpcResult<Option<Base64Bytes>>;

    /// Returns an aggregated closed block for a given block index.
    ///
    /// The RPC unit fans out `GetBlock` to all shards and blocks until either:
    /// - all shards return (including `null` for not-found), or
    /// - a timeout is reached.
    ///
    /// # Arguments
    /// - block_index: Block index as a decimal string
    ///
    /// # Returns
    /// - ClosedBlock aggregated from all shards
    ///
    /// # Errors
    /// - JSON-RPC InvalidParams on bad inputs
    /// - Server error if the fanout times out before all shards respond
    /// - Server error if any shard returns an error while serving the request
    #[method(name = "getBlock")]
    async fn get_block(&self, block_index: BlockIndex) -> RpcResult<ClosedBlock>;

    /// Returns contract metadata and ABI.
    ///
    /// # Arguments
    /// - `root_id` (GvmContract): GVM contract root identifier (`0x<...>`) that uniquely identifies the contract
    ///
    /// # Returns
    /// - ContractInfo (Contract metadata and ABI)
    ///
    /// # Errors
    /// - JSON-RPC InvalidParams on bad inputs
    /// - Server error on underlying failures
    #[method(name = "getContract")]
    async fn get_contract(&self, root_id: GvmContract) -> RpcResult<GetContractResponse>;

    /// Returns contract ABIs by contract ID.
    ///
    /// # Arguments
    /// - root_id: GVM contract root identifier (`0x<...>`) that uniquely identifies the contract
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
        root_id: GvmContract,
    ) -> RpcResult<GetAbiByContractIdResponse>;

    /// Returns contract ABIs by contract code ID.
    ///
    /// # Arguments
    /// - contract_code_id: GVM contract code identifier (`0x<...>`) that uniquely identifies the pushed code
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
        contract_code_id: GvmContractCodeId,
    ) -> RpcResult<GetAbiByContractCodeIdResponse>;

    /// Returns trace details by id.
    ///
    /// # Arguments
    /// - trace_id: Trace ID (`0x<128_hex_chars>`)
    /// - expanded_info: Flag used to request expanded info of the trace
    ///
    /// # Returns
    /// - TraceInfo (Trace details including activation IDs)
    ///
    /// # Errors
    /// - JSON-RPC InvalidParams on bad inputs
    /// - Server error on underlying failures
    #[method(name = "getTrace")]
    async fn get_trace(&self, trace_id: TraceId, expanded_info: bool) -> RpcResult<TraceInfo>;

    /// Returns entity details by id.
    ///
    /// # Arguments
    /// - entity_id: Entity ID (`0x<64_hex_chars>`)
    /// - expanded_info: Flag used to request expanded info of the entity
    ///
    /// # Returns
    /// - GetEntityResponse (Entity details including owner and components)
    ///
    /// # Errors
    /// - JSON-RPC InvalidParams on bad inputs
    /// - Server error on underlying failures
    #[method(name = "getEntity")]
    async fn get_entity(
        &self,
        entity_id: EntityId,
        expanded_info: bool,
    ) -> RpcResult<GetEntityResponse>;

    /// Returns activation details by id.
    ///
    /// # Arguments
    /// - activation_id: Activation ID (`0x<128_hex_chars>`)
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
        activation_id: ActivationId,
    ) -> RpcResult<Option<ActivationInfo>>;

    /// Executes a simulation trace for the given activation at a specific block height.
    ///
    /// The activation is executed locally and all continuations are followed BFS-style.
    /// State queries are resolved against the specified block height.
    ///
    /// # Arguments
    /// - payload: Borsh-encoded GenExternalActivation (base64)
    /// - block_index: Target block height for point-in-time state reads
    ///
    /// # Returns
    /// - JSON response with per-activation results (outcome, operation_results, activation bytes)
    ///
    /// # Errors
    /// - JSON-RPC InvalidParams if payload is not valid GenExternalActivation
    /// - Server error if simulation execution fails
    #[method(name = "runTrace")]
    async fn run_trace(
        &self,
        payload: Base64Bytes,
        block_index: BlockIndex,
    ) -> RpcResult<RunTraceJsonResponse>;

    /// [Test] Funds an account with a specific amount.
    ///
    /// # Arguments
    /// - entity_id: Account/entity ID (`0x<64_hex_chars>`)
    /// - amount: Amount (> 0, base units, JSON string encoded)
    ///
    /// # Returns
    /// - Success (true on success)
    ///
    /// # Errors
    /// - JSON-RPC InvalidParams on bad inputs
    /// - Server error on underlying failures
    #[method(name = "fundAccount")]
    async fn fund_account(&self, entity_id: EntityId, amount: Amount) -> RpcResult<bool>;

    /// Create an entity which eventually, will have an initialized balance to test your smart contracts,
    /// apps, and blockchain integrations.
    /// # Arguments
    /// - entity_id: Entity ID (`0x<64_hex_chars>`) to create
    ///
    /// # Returns
    /// - Activation ID of the submitted activation
    ///
    /// # Errors
    /// - JSON-RPC InvalidParams if entity_id is invalid
    /// - Server error if submission fails
    #[method(name = "entityFaucet")]
    async fn entity_faucet(&self, entity_id: EntityId) -> RpcResult<ActivationId>;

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
