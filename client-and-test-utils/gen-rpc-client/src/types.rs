//! Shared data structures used by the RPC client API.
//!
//! ID types (`EntityId`, `ActivationId`, `ComponentId`, etc.) are re-exported
//! directly from `vm_primitives`. They carry their own `Serialize`/`Deserialize`
//! and `JsonSchema` implementations, so no string-wrapper layer is needed.
//!
//! Wire-format primitives (`U128String`, `Base64Bytes`, etc.) are defined in
//! the `rpc-types` crate and re-exported here.
//!
//! Types that are RPC-specific (response envelopes, domain-specific structs) are
//! defined here.
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;

pub use rpc_types::{
    Amount, Base64Bytes, Base64ValidationError, BlockIndex, GetAccountRequest,
    GetActivationRequest, GetBlockRequest, GetComponentRequest, GetStorageAtRequest,
    GetTraceRequest, GetVersionRequest, GetVersionResponse, RPC_PROTOCOL_VERSION,
    RPC_PROTOCOL_VERSION_HEADER_NAME, SimulateActivationRequest, U64String, U128String,
};
pub use rpc_types::{GetAbiByContractCodeIdRequest, GetAbiByContractIdRequest, GetContractRequest};

pub use vm_primitives::ActivationId;
pub use vm_primitives::ComponentId;
pub use vm_primitives::EntityId;
pub use vm_primitives::H256 as StorageKey;
pub use vm_primitives::TransactionId as TraceId;
pub use vm_primitives::gvm::GvmAccount;
pub use vm_primitives::gvm::GvmComponentId;
pub use vm_primitives::gvm::{ComponentOwner, DefaultGvmOrigin};

pub const ACTIVATION_TYPE_GVM: &str = "GVM";

/// Lamport timestamp serialized as a decimal string.
///
/// This is used by block order events.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Default,
    Serialize,
    Deserialize,
    JsonSchema,
)]
#[serde(transparent)]
pub struct LamportTimestamp(U64String);

impl LamportTimestamp {
    /// Returns the inner numeric value.
    pub fn value(&self) -> u64 {
        self.0.value()
    }
}

impl From<u64> for LamportTimestamp {
    fn from(value: u64) -> Self {
        Self(U64String::from(value))
    }
}

impl From<LamportTimestamp> for u64 {
    fn from(value: LamportTimestamp) -> Self {
        value.value()
    }
}

/// Balance amount in base units.
///
/// JSON always carries balances as a string to preserve precision and avoid
/// unsafe JSON number handling in clients. This type serializes to a
/// JSON string (e.g., `"12345"`). Deserialization expects a string and
/// rejects numeric inputs to ensure the caller does not lose precision.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(transparent)]
pub struct Balance(U128String);

impl Balance {
    /// Returns the inner numeric value.
    pub fn value(&self) -> u128 {
        self.0.value()
    }
}

impl From<u128> for Balance {
    fn from(value: u128) -> Self {
        Self(U128String::new(value))
    }
}

impl From<u64> for Balance {
    fn from(value: u64) -> Self {
        Self(U128String::new(u128::from(value)))
    }
}

impl From<Balance> for u128 {
    fn from(value: Balance) -> Self {
        value.0.value()
    }
}

/// Gas amount in base units.
///
/// JSON always carries gas as a string to preserve precision and avoid
/// unsafe JSON number handling in clients. This type serializes to a
/// JSON string (e.g., `"12345"`). Deserialization expects a string and
/// rejects numeric inputs to ensure the caller does not lose precision.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Default)]
#[serde(transparent)]
pub struct Gas(U128String);

impl Gas {
    /// Returns the inner numeric value.
    pub fn value(&self) -> u128 {
        self.0.value()
    }
}

impl From<u128> for Gas {
    fn from(value: u128) -> Self {
        Self(U128String::new(value))
    }
}

impl From<u64> for Gas {
    fn from(value: u64) -> Self {
        Self(U128String::new(u128::from(value)))
    }
}

impl From<Gas> for u128 {
    fn from(value: Gas) -> Self {
        value.0.value()
    }
}

/// Breakdown of consumed gas by resource type.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, JsonSchema, Default)]
pub struct ConsumedGas {
    pub cpu: Gas,
    pub storage_io: Gas,
    pub network: Gas,
}

impl ConsumedGas {
    /// Creates a new `ConsumedGas` from individual resource amounts.
    pub fn new(cpu: u64, storage_io: u64, network: u64) -> Self {
        Self {
            cpu: Gas::from(cpu),
            storage_io: Gas::from(storage_io),
            network: Gas::from(network),
        }
    }

    /// Creates a `ConsumedGas` from pre-constructed `Gas` values.
    pub fn from_gas(cpu: Gas, storage_io: Gas, network: Gas) -> Self {
        Self {
            cpu,
            storage_io,
            network,
        }
    }

    pub fn try_into_parts(self) -> Result<(u64, u64, u64), std::num::TryFromIntError> {
        Ok((
            u64::try_from(self.cpu.value())?,
            u64::try_from(self.storage_io.value())?,
            u64::try_from(self.network.value())?,
        ))
    }
}

/// Result wrapper for `gen_view`.
///
/// The underlying execution layer returns opaque bytes (often borsh-serialized values).
/// On the JSON-RPC wire, these bytes are encoded as base64.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, JsonSchema)]
pub struct ViewResult {
    /// Opaque result bytes encoded as base64 on the wire.
    pub bytes: Base64Bytes,
}

impl From<Base64Bytes> for ViewResult {
    fn from(bytes: Base64Bytes) -> Self {
        Self { bytes }
    }
}

/// Aggregated closed block returned by the RPC unit.
///
/// This is produced by fanning out `GetBlock` to all shards and collecting the per-shard results.
/// Each shard may return `null` if it does not have the requested block index.
///
/// The primary purpose of this response is to expose the **block order events**
/// required by block verification / proof generation.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, JsonSchema, bon::Builder)]
pub struct ClosedBlock {
    /// The block index (a monotonically increasing block number).
    pub block_index: BlockIndex,
    /// Block-level order events, aggregated across all shards.
    ///
    /// Notes:
    /// - This may be empty if the block was not found on any shard.
    /// - The server attempts to keep the output order deterministic by shard.
    pub order_events: Vec<BlockOrderEvent>,
}

/// Result of a single operation execution within an activation.
///
/// This corresponds to an executed operation inside an activation, including:
/// - continuations (internal activations) produced by the operation
/// - events emitted by the operation
/// - storage changes performed by the operation
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, JsonSchema, bon::Builder)]
pub struct OperationResult {
    /// The component that was the target of this operation.
    pub target_component: ComponentId,
    /// Continuations (internal activation IDs) created by this operation.
    pub continuations: Vec<ActivationId>,
    /// Events emitted by this operation.
    pub events: Vec<Event>,
    /// Storage changes made by this operation.
    pub changes: Vec<StorageChange>,
}

/// A single storage key/value write.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, JsonSchema, bon::Builder)]
pub struct StorageChange {
    /// Global storage key (32 bytes), serialized as a `0x`-prefixed hex string.
    pub key: StorageKey,
    /// Storage value as base64 bytes.
    pub value: Base64Bytes,
}

/// Coarse execution outcome of an activation, including a message on failure.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, JsonSchema, defmt::Format)]
pub enum ExecutionOutcome {
    Success,
    Failure {
        /// Human-readable failure message.
        message: String,
    },
}

/// Activation start event payload.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, JsonSchema, bon::Builder)]
pub struct ActivationStart {
    /// Entity sequence number for ordering within the entity.
    pub entity_sequence_number: U64String,
    /// The activation that started (internal or external), encoded as base64 bytes.
    pub activation: Base64Bytes,
}

/// Activation end event payload.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, JsonSchema, bon::Builder)]
pub struct ActivationEnd {
    /// The outcome of the activation execution.
    pub outcome: ExecutionOutcome,
    /// Root-level storage changes (outside of individual operations).
    pub root_changes: Vec<StorageChange>,
    /// Ordered list of operation results produced by executing the activation.
    pub operation_results: Vec<OperationResult>,
}

/// Block order event kind, with a payload depending on whether the activation
/// started or ended.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, JsonSchema)]
pub enum BlockOrderEventKind {
    ActivationStart(ActivationStart),
    ActivationEnd(ActivationEnd),
}

/// A block-level order event including its activation ID, entity ID, timestamp, and payload.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, JsonSchema, bon::Builder)]
pub struct BlockOrderEvent {
    /// Activation ID for which this event is recorded.
    pub activation_id: ActivationId,
    /// Entity ID on which this activation was executed.
    pub entity: EntityId,
    /// Lamport timestamp associated with this event.
    pub timestamp: LamportTimestamp,
    /// Event payload (start or end).
    pub kind: BlockOrderEventKind,
}

/// Describes a function argument: its name and type.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, JsonSchema)]
pub struct AbiParameter {
    /// Parameter name.
    pub name: String,
    /// Parameter type as a string.
    #[serde(rename = "type")]
    pub r#type: String,
}

/// Describes a return value type.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, JsonSchema)]
pub struct AbiType {
    /// Type as a string.
    #[serde(rename = "type")]
    pub r#type: String,
}

/// Describes a function in an ABI.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, JsonSchema)]
pub struct AbiFunction {
    /// Function name.
    pub name: String,
    /// Ordered parameters.
    pub params: Vec<AbiParameter>,
    /// Return value type.
    pub ret_value: AbiType,
}

/// Trace metadata returned by the API.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, JsonSchema)]
pub struct TraceInfo {
    /// Activation IDs included in this trace.
    pub activations: Vec<ActivationId>,
}

impl TraceInfo {
    /// Creates a new `TraceInfo`.
    pub fn new(activations: Vec<ActivationId>) -> Self {
        Self { activations }
    }
}

/// Transport response returned by `gen_getTrace`.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, JsonSchema)]
pub struct GetTraceResponse {
    activations: Vec<ActivationId>,
}

impl GetTraceResponse {
    /// Creates a new `GetTraceResponse`.
    pub fn new(activations: Vec<ActivationId>) -> Self {
        Self { activations }
    }

    /// Returns the activation ids included in this trace.
    pub fn activations(&self) -> &[ActivationId] {
        &self.activations
    }

    /// Consumes the response and returns the trace as a domain model.
    pub fn into_trace_info(self) -> TraceInfo {
        self.into()
    }
}

impl From<TraceInfo> for GetTraceResponse {
    fn from(value: TraceInfo) -> Self {
        Self::new(value.activations)
    }
}

impl From<GetTraceResponse> for TraceInfo {
    fn from(value: GetTraceResponse) -> Self {
        Self {
            activations: value.activations,
        }
    }
}

/// Transport response returned by `gen_getBlock`.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, JsonSchema)]
pub struct GetBlockResponse {
    block_index: BlockIndex,
    order_events: Vec<BlockOrderEvent>,
}

impl GetBlockResponse {
    /// Creates a new `GetBlockResponse`.
    pub fn new(block_index: BlockIndex, order_events: Vec<BlockOrderEvent>) -> Self {
        Self {
            block_index,
            order_events,
        }
    }

    /// Returns the block index.
    pub fn block_index(&self) -> &BlockIndex {
        &self.block_index
    }

    /// Returns the aggregated order events.
    pub fn order_events(&self) -> &[BlockOrderEvent] {
        &self.order_events
    }

    /// Consumes the response and returns the domain block model.
    pub fn into_closed_block(self) -> ClosedBlock {
        self.into()
    }
}

impl From<ClosedBlock> for GetBlockResponse {
    fn from(value: ClosedBlock) -> Self {
        Self::new(value.block_index, value.order_events)
    }
}

impl From<GetBlockResponse> for ClosedBlock {
    fn from(value: GetBlockResponse) -> Self {
        ClosedBlock::builder()
            .block_index(value.block_index)
            .order_events(value.order_events)
            .build()
    }
}

/// Entity metadata returned by the API.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, JsonSchema)]
pub struct EntityInfo {
    /// Entity owner address.
    pub owner: ComponentOwner,
    /// Component ids attached to this entity.
    pub components: Vec<GvmComponentId>,
}

/// Domain-specific event emitted during activation execution.
///
/// The `payload` field contains base64-encoded Borsh bytes whose concrete type depends
/// on `event_type`: "Gvm"/"GvmKernel" events carry a GvmEventPayload, and "Gss" events
/// carry a GssCodeData.
///
/// # Example
/// ```ignore
/// let event: Event = ...; // from RPC
/// match event.event_type.as_str() {
///     "Gvm" | "GvmKernel" => {
///         let payload: GvmEventPayload = borsh::from_slice(event.payload.as_ref())?;
///         // handle payload
///     }
///     "Gss" => {
///         let payload: GssCodeData = borsh::from_slice(event.payload.as_ref())?;
///         // handle payload
///     }
///     other => anyhow::bail!("unsupported event_type {other}"),
/// }
/// ```
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, JsonSchema, bon::Builder)]
pub struct Event {
    /// Event schema version.
    pub version: u16,
    /// Logical subsystem that emitted the event (e.g., `"Gvm"`).
    pub event_type: String,
    /// RFC3339 timestamp describing when the event was emitted.
    pub timestamp: String,
    /// Human-readable name describing the payload.
    pub event_name: String,
    /// Operation index that produced this event.
    pub operation_index: u32,
    /// Raw payload bytes of the event payload (base64 on the wire).
    pub payload: Base64Bytes,
}

/// Typed execution status for an activation.
///
/// Canonical wire values are lowercase: `"pending"`, `"running"`, `"success"`,
/// `"failed"`. Deserialization also accepts the aliases `"succeeded"` and
/// `"failure"` for backward compatibility with older status strings.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema, defmt::Format,
)]
#[serde(rename_all = "lowercase")]
pub enum ActivationStatus {
    Pending,
    Running,
    #[serde(alias = "succeeded")]
    Success,
    #[serde(alias = "failure")]
    Failed,
}

impl ActivationStatus {
    /// Returns `true` when the activation has reached a terminal state
    /// (either succeeded or failed).
    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Success | Self::Failed)
    }
}

impl std::fmt::Display for ActivationStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match self {
            Self::Pending => "pending",
            Self::Running => "running",
            Self::Success => "success",
            Self::Failed => "failed",
        };
        f.write_str(s)
    }
}

/// Error returned when a string cannot be parsed into an [`ActivationStatus`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("invalid activation status: {0:?}")]
pub struct InvalidActivationStatus(pub String);

impl TryFrom<&str> for ActivationStatus {
    type Error = InvalidActivationStatus;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        match value.to_ascii_lowercase().as_str() {
            "pending" => Ok(Self::Pending),
            "running" => Ok(Self::Running),
            "success" | "succeeded" | "completed" => Ok(Self::Success),
            "failed" | "failure" => Ok(Self::Failed),
            _ => Err(InvalidActivationStatus(value.to_owned())),
        }
    }
}

/// Activation details returned by the API.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, JsonSchema, bon::Builder)]
pub struct ActivationInfo {
    /// Sender entity.
    pub from: EntityId,
    /// Target entity.
    pub to: EntityId,
    /// Gas consumed by this activation, broken down by resource type.
    pub gas_used: ConsumedGas,
    /// Parent activation ID, if any.
    pub parent_activation: Option<ActivationId>,
    /// Continuation activation IDs, if any.
    pub continuations: Vec<ActivationId>,
    /// Block index where the activation started.
    pub start_block: BlockIndex,
    /// Block index where the activation ended.
    pub end_block: BlockIndex,
    /// Typed execution status.
    pub status: ActivationStatus,
    /// Activation body/details (schema depends on activation type).
    pub activation: Value,
    /// Activation type discriminator (e.g., `"GVM"`).
    pub activation_type: String,
    /// Domain-specific events emitted during execution.
    pub events: Vec<Event>,
}

/// Transport response returned by `gen_getActivation`.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, JsonSchema)]
pub struct GetActivationResponse {
    activation: ActivationInfo,
}

impl GetActivationResponse {
    /// Creates a new `GetActivationResponse`.
    pub fn new(activation: ActivationInfo) -> Self {
        Self { activation }
    }

    /// Returns the activation details.
    pub fn activation(&self) -> &ActivationInfo {
        &self.activation
    }
}

impl From<ActivationInfo> for GetActivationResponse {
    fn from(value: ActivationInfo) -> Self {
        Self::new(value)
    }
}

impl From<GetActivationResponse> for ActivationInfo {
    fn from(value: GetActivationResponse) -> Self {
        value.activation
    }
}

/// Per-activation result from activation simulation.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, JsonSchema, bon::Builder)]
pub struct SimulationActivationResult {
    /// ID of the activation that was executed.
    pub activation_id: ActivationId,
    /// Entity targeted by this activation.
    pub entity_id: EntityId,
    /// Execution outcome (success or failure with message).
    pub outcome: ExecutionOutcome,
    /// Per-operation results (changes, events, continuations).
    pub operation_results: Vec<OperationResult>,
    /// Borsh-serialized activation envelope.
    pub activation: Base64Bytes,
}

/// Response from a `simulate_activation` call.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, JsonSchema, bon::Builder)]
pub struct SimulateActivationResponse {
    /// Per-activation results in BFS execution order.
    pub activation_results: Vec<SimulationActivationResult>,
}
