use chrono::{DateTime, SecondsFormat, Utc};
use prost_types::Timestamp;
use rpc_types::{GetBlockRequest, SubmitActivationRequest};
use tonic::Status;
use vm_primitives::{ActivationId, ComponentId, EntityId, H256 as StorageKey};

use crate::proto::{
    ActivationEnd as ProtoActivationEnd, ActivationId as ProtoActivationId,
    ActivationStart as ProtoActivationStart, BlockIndex as ProtoBlockIndex,
    BlockOrderEvent as ProtoBlockOrderEvent, BlockOrderEventKind as ProtoBlockOrderEventKind,
    ComponentId as ProtoComponentId, EntityId as ProtoEntityId, Event as ProtoEvent,
    ExecutionOutcome as ProtoExecutionOutcome, FailureOutcome as ProtoFailureOutcome,
    GetBlockRequest as ProtoGetBlockRequest, GetBlockResponse as ProtoGetBlockResponse,
    LamportTimestamp as ProtoLamportTimestamp, OperationResult as ProtoOperationResult,
    StorageChange as ProtoStorageChange, SubmitActivationRequest as ProtoSubmitActivationRequest,
    block_order_event_kind, execution_outcome,
};
use crate::types::{
    BlockOrderEvent, BlockOrderEventKind, ClosedBlock, Event, ExecutionOutcome, LamportTimestamp,
    OperationResult, StorageChange,
};

pub(crate) type ProtoDecodeError = Box<Status>;
pub(crate) type ProtoDecodeResult<T> = Result<T, ProtoDecodeError>;

impl From<SubmitActivationRequest> for ProtoSubmitActivationRequest {
    fn from(value: SubmitActivationRequest) -> Self {
        Self {
            payload: value.into_payload().into_bytes().to_vec(),
        }
    }
}

impl From<GetBlockRequest> for ProtoGetBlockRequest {
    fn from(value: GetBlockRequest) -> Self {
        Self {
            block_index: Some(ProtoBlockIndex::from(*value.block_index())),
        }
    }
}

impl From<rpc_types::BlockIndex> for ProtoBlockIndex {
    fn from(value: rpc_types::BlockIndex) -> Self {
        Self {
            value: value.value(),
        }
    }
}

impl TryFrom<ProtoGetBlockResponse> for ClosedBlock {
    type Error = ProtoDecodeError;

    fn try_from(value: ProtoGetBlockResponse) -> Result<Self, Self::Error> {
        let block_index = block_index_from_proto(required_field(value.block_index, "block_index")?);
        let order_events = value
            .order_events
            .into_iter()
            .map(BlockOrderEvent::try_from)
            .collect::<Result<Vec<_>, _>>()?;

        Ok(ClosedBlock::builder()
            .block_index(block_index)
            .order_events(order_events)
            .build())
    }
}

impl TryFrom<ProtoBlockOrderEvent> for BlockOrderEvent {
    type Error = ProtoDecodeError;

    fn try_from(value: ProtoBlockOrderEvent) -> Result<Self, Self::Error> {
        let activation_id =
            decode_activation_id(required_field(value.activation_id, "activation_id")?)?;
        let entity = entity_id_from_proto(required_field(value.entity, "entity")?)?;
        let timestamp = LamportTimestamp::from(required_field(value.timestamp, "timestamp")?);
        let kind = BlockOrderEventKind::try_from(required_field(value.kind, "kind")?)?;

        Ok(Self::builder()
            .activation_id(activation_id)
            .entity(entity)
            .timestamp(timestamp)
            .kind(kind)
            .build())
    }
}

impl TryFrom<ProtoBlockOrderEventKind> for BlockOrderEventKind {
    type Error = ProtoDecodeError;

    fn try_from(value: ProtoBlockOrderEventKind) -> Result<Self, Self::Error> {
        match required_field(value.kind, "kind")? {
            block_order_event_kind::Kind::ActivationStart(start) => {
                Ok(Self::ActivationStart(start.into()))
            }
            block_order_event_kind::Kind::ActivationEnd(end) => {
                Ok(Self::ActivationEnd(end.try_into()?))
            }
        }
    }
}

impl From<ProtoActivationStart> for crate::types::ActivationStart {
    fn from(value: ProtoActivationStart) -> Self {
        Self::builder()
            .entity_sequence_number(value.entity_sequence_number.into())
            .activation(value.activation.into())
            .build()
    }
}

impl TryFrom<ProtoActivationEnd> for crate::types::ActivationEnd {
    type Error = ProtoDecodeError;

    fn try_from(value: ProtoActivationEnd) -> Result<Self, Self::Error> {
        let outcome = ExecutionOutcome::try_from(required_field(value.outcome, "outcome")?)?;
        let root_changes = value
            .root_changes
            .into_iter()
            .map(StorageChange::try_from)
            .collect::<Result<Vec<_>, _>>()?;
        let operation_results = value
            .operation_results
            .into_iter()
            .map(OperationResult::try_from)
            .collect::<Result<Vec<_>, _>>()?;

        Ok(Self::builder()
            .outcome(outcome)
            .root_changes(root_changes)
            .operation_results(operation_results)
            .build())
    }
}

impl TryFrom<ProtoOperationResult> for OperationResult {
    type Error = ProtoDecodeError;

    fn try_from(value: ProtoOperationResult) -> Result<Self, Self::Error> {
        let target_component =
            component_id_from_proto(required_field(value.target_component, "target_component")?)?;
        let continuations = value
            .continuations
            .into_iter()
            .map(decode_activation_id)
            .collect::<Result<Vec<_>, _>>()?;
        let events = value
            .events
            .into_iter()
            .map(Event::try_from)
            .collect::<Result<Vec<_>, _>>()?;
        let changes = value
            .changes
            .into_iter()
            .map(StorageChange::try_from)
            .collect::<Result<Vec<_>, _>>()?;

        Ok(Self::builder()
            .target_component(target_component)
            .continuations(continuations)
            .events(events)
            .changes(changes)
            .build())
    }
}

impl TryFrom<ProtoEvent> for Event {
    type Error = ProtoDecodeError;

    fn try_from(value: ProtoEvent) -> Result<Self, Self::Error> {
        let timestamp = timestamp_to_rfc3339(required_field(value.timestamp, "timestamp")?)?;

        Ok(Self::builder()
            .version(
                u16::try_from(value.version)
                    .map_err(|_| internal_status("event.version exceeds u16"))?,
            )
            .event_type(value.event_type)
            .timestamp(timestamp)
            .event_name(value.event_name)
            .operation_index(value.operation_index)
            .payload(value.payload.into())
            .build())
    }
}

impl TryFrom<ProtoStorageChange> for StorageChange {
    type Error = ProtoDecodeError;

    fn try_from(value: ProtoStorageChange) -> Result<Self, Self::Error> {
        let key = storage_key_from_proto(required_field(value.key, "key")?)?;
        Ok(Self::builder().key(key).value(value.value.into()).build())
    }
}

impl TryFrom<ProtoExecutionOutcome> for ExecutionOutcome {
    type Error = ProtoDecodeError;

    fn try_from(value: ProtoExecutionOutcome) -> Result<Self, Self::Error> {
        match required_field(value.kind, "kind")? {
            execution_outcome::Kind::Success(()) => Ok(Self::Success),
            execution_outcome::Kind::Failure(ProtoFailureOutcome { message }) => {
                Ok(Self::Failure { message })
            }
        }
    }
}

impl From<ProtoLamportTimestamp> for LamportTimestamp {
    fn from(value: ProtoLamportTimestamp) -> Self {
        value.value.into()
    }
}

fn timestamp_to_rfc3339(value: Timestamp) -> ProtoDecodeResult<String> {
    let system_time = std::time::SystemTime::try_from(value)
        .map_err(|error| internal_status(format!("invalid timestamp from server: {error}")))?;
    Ok(DateTime::<Utc>::from(system_time).to_rfc3339_opts(SecondsFormat::AutoSi, true))
}

fn decode_activation_id(value: ProtoActivationId) -> ProtoDecodeResult<ActivationId> {
    let bytes = fixed_len_array::<64>(value.value, "activation_id")?;
    let hash =
        vm_primitives::H256::from_bytes(bytes[..32].try_into().map_err(internal_array_error)?);
    let entity = EntityId::from_bytes(bytes[32..64].try_into().map_err(internal_array_error)?);
    Ok(ActivationId::new(hash, entity))
}

fn entity_id_from_proto(value: ProtoEntityId) -> ProtoDecodeResult<EntityId> {
    let bytes = fixed_len_array::<32>(value.value, "entity_id")?;
    Ok(EntityId::from_bytes(bytes))
}

fn storage_key_from_proto(value: crate::proto::StorageKey) -> ProtoDecodeResult<StorageKey> {
    let bytes = fixed_len_array::<32>(value.value, "storage_key")?;
    Ok(StorageKey::from_bytes(bytes))
}

fn component_id_from_proto(value: ProtoComponentId) -> ProtoDecodeResult<ComponentId> {
    ComponentId::try_from_serialized_bytes(&value.value).map_err(|error| {
        internal_status(format!("invalid component_id bytes from server: {error}"))
    })
}

fn block_index_from_proto(value: ProtoBlockIndex) -> rpc_types::BlockIndex {
    value.value.into()
}

fn fixed_len_array<const N: usize>(
    bytes: Vec<u8>,
    field_name: &'static str,
) -> ProtoDecodeResult<[u8; N]> {
    bytes.try_into().map_err(|_| {
        internal_status(format!(
            "invalid {field_name} bytes from server: expected {N} bytes"
        ))
    })
}

fn required_field<T>(value: Option<T>, field_name: &'static str) -> ProtoDecodeResult<T> {
    value.ok_or_else(|| internal_status(format!("missing `{field_name}` in gRPC response")))
}

fn internal_array_error(_: std::array::TryFromSliceError) -> ProtoDecodeError {
    internal_status("invalid fixed-length bytes from server")
}

fn internal_status(message: impl Into<String>) -> ProtoDecodeError {
    Box::new(Status::internal(message.into()))
}
