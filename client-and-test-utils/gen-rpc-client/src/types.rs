//! Shared data structures used by the RPC client API.
//!
//! Types here mirror the shapes described in the workshop spec. They are
//! serialized/deserialized over JSON-RPC via `serde`.
use base64::{Engine as _, engine::general_purpose::STANDARD};
use bytes::Bytes;
use schemars::{
    JsonSchema,
    r#gen::SchemaGenerator,
    schema::{InstanceType, Metadata, Schema, SchemaObject, StringValidation},
};
use serde::{Deserialize, Serialize, de};
use serde_json::Value;
use std::fmt;
use vm_primitives::{ACTIVATION_ID_BYTES_LENGTH, COMPONENT_ID_BYTES_LEN};

use crate::errors::Base64ValidationError;
use crate::validations::validate_hex_id_str;
use gen_serialization::{
    hex_string_len_with_prefix, impl_hex_json_schema as impl_hex_id_json_schema,
};

pub const ACTIVATION_TYPE_GVM: &str = "GVM";
/// Hex-encoded identifiers used across the API, serialized as JSON strings.
#[derive(Clone, Debug, Serialize, PartialEq, Eq, PartialOrd, Ord, Hash, defmt::Format)]
#[serde(transparent)]
pub struct ComponentId(pub String);

/// Hex-encoded identifiers used across the API, serialized as JSON strings.
#[derive(
    Clone, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Hash, JsonSchema,
)]
#[serde(transparent)]
pub struct GvmComponentId(pub String);
#[derive(
    Clone, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Hash, JsonSchema,
)]
#[serde(transparent)]
pub struct DefaultGvmOrigin(pub String);

#[derive(Clone, Debug, Serialize, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[serde(transparent)]
pub struct TraceId(pub String);

#[derive(Clone, Debug, Serialize, PartialEq, Eq, PartialOrd, Ord, Hash, defmt::Format)]
#[serde(transparent)]
pub struct EntityId(pub String);

#[derive(Clone, Debug, Serialize, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[serde(transparent)]
pub struct ActivationId(pub String);

/// Hex-encoded 32-byte storage key, serialized as a `0x`-prefixed string.
#[derive(Clone, Debug, Serialize, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[serde(transparent)]
pub struct StorageKey(pub String);

/// Macro to implement `Deserialize` for hex ID types.
///
/// The macro generates a deserializer that validates hex strings with the "0x" prefix.
/// The `$expected_length` parameter should be the total string length including "0x" prefix
/// (e.g., from `hex_string_len_with_prefix(bytes)`).
///
/// # Arguments
/// * `$name` - The type name (e.g., `ComponentId`, `EntityId`)
/// * `$expected_length` - The expected total string length including "0x" (e.g., `hex_string_len_with_prefix(bytes)`)
macro_rules! impl_hex_id_deserialize {
    ($name:ident, $expected_length:expr) => {
        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
            where
                D: serde::Deserializer<'de>,
            {
                struct V;
                impl<'de> serde::de::Visitor<'de> for V {
                    type Value = $name;

                    fn expecting(
                        &self,
                        formatter: &mut std::fmt::Formatter<'_>,
                    ) -> std::fmt::Result {
                        formatter.write_str("a 0x-prefixed hex string with even number of digits")
                    }

                    fn visit_str<E>(self, v: &str) -> Result<Self::Value, E>
                    where
                        E: serde::de::Error,
                    {
                        validate_hex_id_str(v, $expected_length).map_err(E::custom)?;
                        Ok($name(v.to_string()))
                    }

                    fn visit_borrowed_str<E>(self, v: &'de str) -> Result<Self::Value, E>
                    where
                        E: serde::de::Error,
                    {
                        self.visit_str(v)
                    }

                    fn visit_string<E>(self, v: String) -> Result<Self::Value, E>
                    where
                        E: serde::de::Error,
                    {
                        validate_hex_id_str(&v, $expected_length).map_err(E::custom)?;
                        Ok($name(v))
                    }
                }
                deserializer.deserialize_any(V)
            }
        }
    };
}

const STANDARD_ID_BYTES: usize = 32;

// Pass total length including "0x" prefix from hex_string_len_with_prefix(). The macro internally converts
// this to hex character length (excluding "0x") for validate_hex_id_str.
impl_hex_id_deserialize!(
    ComponentId,
    Some(hex_string_len_with_prefix(COMPONENT_ID_BYTES_LEN))
);
impl_hex_id_deserialize!(
    TraceId,
    Some(hex_string_len_with_prefix(ACTIVATION_ID_BYTES_LENGTH))
);
impl_hex_id_deserialize!(
    EntityId,
    Some(hex_string_len_with_prefix(STANDARD_ID_BYTES))
);
impl_hex_id_deserialize!(
    ActivationId,
    Some(hex_string_len_with_prefix(ACTIVATION_ID_BYTES_LENGTH))
);
impl_hex_id_deserialize!(
    StorageKey,
    Some(hex_string_len_with_prefix(STANDARD_ID_BYTES))
);

impl_hex_id_json_schema!(ComponentId, COMPONENT_ID_BYTES_LEN);
impl_hex_id_json_schema!(TraceId, ACTIVATION_ID_BYTES_LENGTH);
impl_hex_id_json_schema!(EntityId, STANDARD_ID_BYTES);
impl_hex_id_json_schema!(ActivationId, ACTIVATION_ID_BYTES_LENGTH);
impl_hex_id_json_schema!(StorageKey, STANDARD_ID_BYTES);

/// A u128 value that serializes as a decimal string.
///
/// JSON always carries large integers as strings to preserve precision and avoid
/// unsafe JSON number handling in clients. This type serializes to a JSON string
/// (e.g., `"12345"`). Deserialization expects a string and rejects numeric inputs
/// to ensure the caller does not lose precision.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default, defmt::Format)]
pub struct U128String(pub u128);

impl U128String {
    /// Returns the inner u128 value.
    pub fn value(&self) -> u128 {
        self.0
    }
}

impl From<u128> for U128String {
    fn from(value: u128) -> Self {
        Self(value)
    }
}

impl From<u64> for U128String {
    fn from(value: u64) -> Self {
        Self(u128::from(value))
    }
}

impl From<U128String> for u128 {
    fn from(value: U128String) -> Self {
        value.0
    }
}

impl Serialize for U128String {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(&self.0.to_string())
    }
}

impl<'de> Deserialize<'de> for U128String {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        struct U128StringVisitor;

        impl<'de> de::Visitor<'de> for U128StringVisitor {
            type Value = U128String;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a string representing a decimal u128")
            }

            fn visit_str<E>(self, v: &str) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                v.parse::<u128>()
                    .map(U128String)
                    .map_err(|_| E::custom("invalid string, expected decimal u128"))
            }

            fn visit_borrowed_str<E>(self, v: &'de str) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                self.visit_str(v)
            }

            fn visit_string<E>(self, v: String) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                self.visit_str(&v)
            }
        }

        deserializer.deserialize_any(U128StringVisitor)
    }
}

impl JsonSchema for U128String {
    fn schema_name() -> String {
        "U128String".to_string()
    }

    fn json_schema(_gen: &mut SchemaGenerator) -> Schema {
        let mut obj = SchemaObject {
            instance_type: Some(InstanceType::String.into()),
            string: Some(Box::new(StringValidation {
                min_length: Some(1),
                max_length: None,
                pattern: Some(r"^[0-9]+$".to_string()),
            })),
            ..Default::default()
        };
        obj.metadata = Some(Box::new(Metadata {
            title: Some("U128String".to_string()),
            description: Some(
                "A u128 value serialized as a decimal string to preserve precision.".to_string(),
            ),
            ..Default::default()
        }));
        obj.into()
    }
}

/// Block index serialized as a decimal string.
///
/// This is a dedicated type (rather than reusing `U128String` directly) so the schema and API
/// are explicit about where a value represents a block index.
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
pub struct BlockIndex(pub U128String);

impl BlockIndex {
    /// Returns the inner numeric value.
    pub fn value(&self) -> u128 {
        self.0.value()
    }
}

impl From<u128> for BlockIndex {
    fn from(value: u128) -> Self {
        Self(U128String::from(value))
    }
}

impl From<u64> for BlockIndex {
    fn from(value: u64) -> Self {
        Self(U128String::from(value))
    }
}

impl From<BlockIndex> for u128 {
    fn from(value: BlockIndex) -> Self {
        value.value()
    }
}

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
pub struct LamportTimestamp(pub U128String);

impl LamportTimestamp {
    /// Returns the inner numeric value.
    pub fn value(&self) -> u128 {
        self.0.value()
    }
}

impl From<u128> for LamportTimestamp {
    fn from(value: u128) -> Self {
        Self(U128String::from(value))
    }
}

impl From<u64> for LamportTimestamp {
    fn from(value: u64) -> Self {
        Self(U128String::from(value))
    }
}

impl From<LamportTimestamp> for u128 {
    fn from(value: LamportTimestamp) -> Self {
        value.value()
    }
}

impl fmt::Display for ActivationId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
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
pub struct Balance(pub U128String);

impl From<u128> for Balance {
    fn from(value: u128) -> Self {
        Self(U128String(value))
    }
}

impl From<u64> for Balance {
    fn from(value: u64) -> Self {
        Self(U128String(u128::from(value)))
    }
}

impl From<Balance> for u128 {
    fn from(value: Balance) -> Self {
        value.0.value()
    }
}

/// Amount in base units.
///
/// JSON always carries amounts as a string to preserve precision and avoid
/// unsafe JSON number handling in clients. This type serializes to a
/// JSON string (e.g., `"12345"`). Deserialization expects a string and
/// rejects numeric inputs to ensure the caller does not lose precision.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(transparent)]
pub struct Amount(pub U128String);

impl From<u128> for Amount {
    fn from(value: u128) -> Self {
        Self(U128String(value))
    }
}

impl From<u64> for Amount {
    fn from(value: u64) -> Self {
        Self(U128String(u128::from(value)))
    }
}

impl From<Amount> for u128 {
    fn from(value: Amount) -> Self {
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
pub struct Gas(pub U128String);

impl From<u128> for Gas {
    fn from(value: u128) -> Self {
        Self(U128String(value))
    }
}

impl From<u64> for Gas {
    fn from(value: u64) -> Self {
        Self(U128String(u128::from(value)))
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

    pub fn into_parts(self) -> (u64, u64, u64) {
        (
            self.cpu.0.value() as u64,
            self.storage_io.0.value() as u64,
            self.network.0.value() as u64,
        )
    }
}

/// Base64-encoded bytes on the wire that remain `Bytes` internally.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Base64Bytes(pub Bytes);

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

impl JsonSchema for Base64Bytes {
    fn schema_name() -> String {
        "Base64Bytes".to_string()
    }

    fn json_schema(_gen: &mut SchemaGenerator) -> Schema {
        SchemaObject {
            instance_type: Some(InstanceType::String.into()),
            // Per OpenAPI 3.0 specification, base64-encoded strings require format: "byte", not "base64".
            format: Some("byte".to_string()),
            ..Default::default()
        }
        .into()
    }
}

impl Base64Bytes {
    /// Converts the wrapper into the underlying `Bytes`.
    pub fn into_bytes(self) -> Bytes {
        self.0
    }
}

impl From<Bytes> for Base64Bytes {
    fn from(value: Bytes) -> Self {
        Self(value)
    }
}

impl From<&[u8]> for Base64Bytes {
    fn from(value: &[u8]) -> Self {
        Self(Bytes::copy_from_slice(value))
    }
}

impl From<Vec<u8>> for Base64Bytes {
    fn from(value: Vec<u8>) -> Self {
        Self(Bytes::from(value))
    }
}

impl TryFrom<String> for Base64Bytes {
    type Error = Base64ValidationError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::try_from(value.as_str())
    }
}

impl TryFrom<&str> for Base64Bytes {
    type Error = Base64ValidationError;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        STANDARD
            .decode(value)
            .map(Bytes::from)
            .map(Base64Bytes)
            .map_err(|e| Base64ValidationError::InvalidFormat(e.to_string()))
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
    /// Continuations (internal activation ids) created by this operation.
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
    pub entity_sequence_number: U128String,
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

/// A block-level order event including its activation id, entity id, timestamp, and payload.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, JsonSchema, bon::Builder)]
pub struct BlockOrderEvent {
    /// Activation id (`0x...`) for which this event is recorded.
    pub activation_id: ActivationId,
    /// Entity id (`0x...`) on which this activation was executed.
    pub entity: EntityId,
    /// Lamport timestamp associated with this event.
    pub timestamp: LamportTimestamp,
    /// Event payload (start or end).
    pub kind: BlockOrderEventKind,
}

impl From<Base64Bytes> for Bytes {
    fn from(value: Base64Bytes) -> Self {
        value.0
    }
}

impl AsRef<[u8]> for Base64Bytes {
    fn as_ref(&self) -> &[u8] {
        self.0.as_ref()
    }
}

impl Serialize for Base64Bytes {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        if serializer.is_human_readable() {
            let encoded = STANDARD.encode(self.0.as_ref());
            serializer.serialize_str(&encoded)
        } else {
            serializer.serialize_bytes(self.0.as_ref())
        }
    }
}

impl<'de> Deserialize<'de> for Base64Bytes {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        if deserializer.is_human_readable() {
            struct Base64Visitor;

            impl<'de> de::Visitor<'de> for Base64Visitor {
                type Value = Base64Bytes;

                fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                    formatter.write_str("a base64-encoded string")
                }

                fn visit_str<E>(self, v: &str) -> Result<Self::Value, E>
                where
                    E: de::Error,
                {
                    STANDARD
                        .decode(v)
                        .map(Bytes::from)
                        .map(Base64Bytes)
                        .map_err(|err| E::custom(format!("invalid base64 string: {err}")))
                }

                fn visit_string<E>(self, v: String) -> Result<Self::Value, E>
                where
                    E: de::Error,
                {
                    self.visit_str(&v)
                }

                fn visit_borrowed_str<E>(self, v: &'de str) -> Result<Self::Value, E>
                where
                    E: de::Error,
                {
                    self.visit_str(v)
                }
            }

            deserializer.deserialize_str(Base64Visitor)
        } else {
            struct BytesVisitor;

            impl<'de> de::Visitor<'de> for BytesVisitor {
                type Value = Base64Bytes;

                fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                    formatter.write_str("raw bytes")
                }

                fn visit_bytes<E>(self, v: &[u8]) -> Result<Self::Value, E>
                where
                    E: de::Error,
                {
                    Ok(Base64Bytes::from(v))
                }

                fn visit_borrowed_bytes<E>(self, v: &'de [u8]) -> Result<Self::Value, E>
                where
                    E: de::Error,
                {
                    self.visit_bytes(v)
                }

                fn visit_byte_buf<E>(self, v: Vec<u8>) -> Result<Self::Value, E>
                where
                    E: de::Error,
                {
                    Ok(Base64Bytes::from(v))
                }
            }

            deserializer.deserialize_bytes(BytesVisitor)
        }
    }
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
    /// Activation ids included in this trace.
    pub activations: Vec<ActivationId>,
}

/// Entity metadata returned by the API.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, JsonSchema)]
pub struct EntityInfo {
    /// Entity owner address (hex).
    pub owner: DefaultGvmOrigin,
    /// Component ids attached to this entity.
    pub components: Vec<GvmComponentId>,
}

/// Domain-specific event emitted during activation execution.
///
/// `payload` is the base64-encoded Borsh bytes of the *concrete* payload type
/// for the event's `event_type`:
/// - `Gvm` / `GvmKernel`: `borsh(GvmEventPayload)`
/// - `Gss`: `borsh(GssCodeData)`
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
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, JsonSchema)]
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

/// Activation details returned by the API.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, JsonSchema)]
pub struct ActivationInfo {
    /// Sender address (hex).
    pub from: EntityId,
    /// Target address (hex).
    pub to: EntityId,
    /// Gas used as strings to preserve precision (implementation dependent).
    pub gas_used: ConsumedGas,
    /// Parent activation id, if any.
    pub parent_activation: Option<ActivationId>,
    /// Continuation activation ids, if any.
    pub continuations: Vec<ActivationId>,
    /// Block index where the activation started.
    pub start_block: BlockIndex,
    /// Block index where the activation ended.
    pub end_block: BlockIndex,
    /// Execution status (e.g., `"success"`).
    pub status: String,
    /// Activation body/details (schema depends on activation type).
    pub activation: Value,
    /// Activation type discriminator (e.g., `"GVM"`).
    pub activation_type: String,
    /// Domain-specific events emitted during execution.
    pub events: Vec<Event>,
}

/// Per-activation result in a simulation trace.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, JsonSchema, bon::Builder)]
pub struct RunTraceActivationResponse {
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

/// Response from a `run_trace` simulation.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, JsonSchema, bon::Builder)]
pub struct RunTraceJsonResponse {
    /// Per-activation results in BFS execution order.
    pub activation_results: Vec<RunTraceActivationResponse>,
}
