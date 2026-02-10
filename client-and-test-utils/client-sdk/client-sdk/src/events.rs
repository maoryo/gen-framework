//! Event decoding utilities for parsing contract events.
//!
//! This module provides types and utilities for decoding typed events from
//! activation results and block data.
//!
//! # Overview
//!
//! Contract events are emitted during execution and can be decoded in two ways:
//! 1. **JSON decoding**: Using `dynamic_codecs::decode_event()` with the ABI
//! 2. **Rust type decoding**: Using the generated `events::Events::decode()` method
//!
//! There are two types of events:
//! - **User events**: Contract-defined events that require ABI or generated types to decode
//! - **Kernel events**: System events with known types (ActivationResult, EndpointCall, etc.)
//!
//! # Event Structure
//!
//! Events in the Gen blockchain are structured as follows:
//!
//! ```text
//! ClosedBlock
//!   └── order_events: Vec<BlockOrderEvent>
//!         └── kind: ActivationEnd
//!               └── operation_results: Vec<OperationResult>
//!                     ├── target_component: ComponentId  <-- Contract that emitted events
//!                     └── events: Vec<Event>
//! ```
//!
//! # Example: Parsing all events (user + kernel) from blocks
//!
//! ```ignore
//! use client_sdk::events::{extract_gvm_events_from_block, GvmEvent};
//!
//! let events = extract_gvm_events_from_block(&closed_block)?;
//!
//! for (context, gvm_event) in events {
//!     match gvm_event {
//!         GvmEvent::User(raw_event) => {
//!             let event = my_contract::root::events::Events::decode(
//!                 raw_event.event_name(),
//!                 raw_event.event_bytes()
//!             )?;
//!             println!("User event: {:?}", event);
//!         }
//!         GvmEvent::Kernel(kernel_event) => {
//!             println!("Kernel event: {:?}", kernel_event);
//!         }
//!     }
//! }
//! ```
//!
//! # Example: Parsing only user events from ActivationInfo
//!
//! ```ignore
//! use client_sdk::events::{EventDecodeError, RawUserEvent, extract_user_events_from_activation};
//!
//! // Extract user events from activation info
//! let user_events = extract_user_events_from_activation(&activation_info)?;
//!
//! for raw_event in user_events {
//!     // Decode using the generated events::Events enum
//!     let event = my_contract::root::events::Events::decode(
//!         raw_event.event_name(),
//!         raw_event.event_bytes()
//!     )?;
//!     println!("Event: {:?}", event);
//! }
//! ```

use bon::bon;
use gen_events::GvmEventPayload;
use gen_rpc_client::types::{
    ActivationInfo, BlockOrderEventKind, ClosedBlock, ComponentId, Event, OperationResult,
};
use std::any::{Any, type_name};
use std::collections::{HashMap, HashSet};
use std::fmt::{self, Debug, Display, Formatter};
use std::sync::Arc;
use thiserror::Error;
use tracing::warn;
use vm_primitives::UniqueExecutionId;
use vm_primitives::gvm::{GvmComponentId, GvmContractCodeId};

// Re-export types for convenient access
pub use gen_events::{
    CallRoutedData, EntrypointCallData, EntrypointCallResultData, ExecutionYieldData, KernelEvent,
    KernelEventKind,
};
pub use vm_primitives::gvm::GvmComponentId as ComponentGvmId;
pub use vm_primitives::gvm::GvmContractCodeId as ContractCodeId;

/// Errors that can occur when decoding events.
#[derive(Debug, Clone, Error, PartialEq, Eq)]
pub enum EventDecodeError {
    /// The event name is not recognized by this contract.
    #[error("unknown event: {0}")]
    UnknownEvent(String),

    /// Failed to deserialize the event bytes.
    #[error("failed to deserialize event: {0}")]
    Deserialize(String),

    /// Failed to deserialize the GVM event payload.
    #[error("failed to deserialize GVM event payload: {0}")]
    InvalidPayload(String),

    /// The component index is not recognized by this contract.
    #[error("unknown component index: {0}")]
    UnknownComponent(u32),

    /// Failed to parse the component ID.
    #[error("invalid component ID: {0}")]
    InvalidComponentId(String),
}

/// Describes why a user event could not be decoded and was classified as unknown.
///
/// Attached to [`ParsedEvent::UnknownEvent`] to provide actionable diagnostics
/// about why the event parser could not decode a particular event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnknownEventReason {
    /// No `GvmComponentId` could be resolved from kernel events, the block-level
    /// execution map, or the cross-block pending executions map.
    /// Without a component ID the parser cannot determine which contract code
    /// emitted the event.
    MissingGvmComponentId,

    /// A `GvmComponentId` was resolved but no decoder is registered for the
    /// contract code ID it carries. Call `EventParser::register` with the
    /// matching contract code ID.
    NoRegisteredDecoder {
        /// The contract code ID that was resolved but has no registered decoder.
        contract_code_id: GvmContractCodeId,
    },

    /// The GVM event payload was malformed and could not be deserialized from
    /// the wire format. The raw bytes were present but Borsh deserialization
    /// failed.
    MalformedPayload {
        /// The deserialization error message.
        error: String,
    },
}

impl Display for UnknownEventReason {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingGvmComponentId => {
                write!(
                    f,
                    "no GvmComponentId resolved from kernel events, block map, \
                     or pending executions"
                )
            }
            Self::NoRegisteredDecoder { contract_code_id } => {
                write!(
                    f,
                    "no registered decoder for contract code ID {contract_code_id:?}"
                )
            }
            Self::MalformedPayload { error } => {
                write!(f, "malformed GVM event payload: {error}")
            }
        }
    }
}

/// The GVM event type identifier for user contract events.
pub const GVM_EVENT_TYPE: &str = "Gvm";

/// The GVM kernel event type identifier for system events.
pub const GVM_KERNEL_EVENT_TYPE: &str = "GvmKernel";

// ============================================================================
// Kernel Event JSON Serialization
// ============================================================================

/// Converts a `KernelEvent` to a JSON representation using serde serialization.
///
/// `KernelEvent` derives `serde::Serialize`, so this function leverages
/// `serde_json::to_value` for a complete, structured JSON representation
/// that stays in sync with the Rust types automatically.
///
/// # Arguments
///
/// * `event` - The kernel event to convert
///
/// # Returns
///
/// A `serde_json::Value` representing the kernel event.
///
/// # Example
///
/// ```ignore
/// use client_sdk::events::{KernelEvent, kernel_event_to_json};
///
/// // Kernel events are available via EnrichedUserEvent::kernel_events()
/// for kernel_event in parsed_event.kernel_events() {
///     let json = kernel_event_to_json(kernel_event);
///     println!("Kernel event: {}", serde_json::to_string_pretty(&json)?);
/// }
/// ```
pub fn kernel_event_to_json(event: &KernelEvent) -> serde_json::Value {
    serde_json::to_value(event).unwrap_or_else(|e| {
        warn!(
            error = %e,
            event_name = event.event_name(),
            "Failed to serialize kernel event to JSON"
        );
        serde_json::json!({
            "error": format!("Failed to serialize kernel event: {e}"),
            "debug": format!("{event:?}"),
        })
    })
}

/// A raw user event extracted from an RPC event.
///
/// This struct holds the event name and serialized bytes, ready for decoding
/// using either JSON (via dynamic-codecs) or Rust types (via events::Events::decode).
#[derive(Debug, Clone)]
pub struct RawUserEvent {
    /// The name of the event (e.g., "CounterIncremented").
    event_name: String,
    /// The Borsh-serialized event data.
    event_bytes: Vec<u8>,
    /// The RFC3339 timestamp of when the event was emitted.
    timestamp: String,
    /// The operation index within the activation.
    operation_index: u32,
}

#[bon]
impl RawUserEvent {
    /// Create a new raw user event.
    ///
    /// # Arguments
    ///
    /// * `event_name` - The name of the event
    /// * `event_bytes` - The Borsh-serialized event data
    /// * `timestamp` - The RFC3339 timestamp of when the event was emitted
    /// * `operation_index` - The operation index within the activation
    #[builder]
    pub fn new(
        event_name: String,
        event_bytes: Vec<u8>,
        timestamp: String,
        operation_index: u32,
    ) -> Self {
        Self {
            event_name,
            event_bytes,
            timestamp,
            operation_index,
        }
    }

    /// Returns the event name.
    pub fn event_name(&self) -> &str {
        &self.event_name
    }

    /// Returns the serialized event bytes.
    pub fn event_bytes(&self) -> &[u8] {
        &self.event_bytes
    }

    /// Returns the timestamp of when the event was emitted.
    pub fn timestamp(&self) -> &str {
        &self.timestamp
    }

    /// Returns the operation index within the activation.
    pub fn operation_index(&self) -> u32 {
        self.operation_index
    }
}

/// A borrowed view of a raw user event for zero-copy access.
///
/// This struct provides borrowed references to event data, avoiding allocations
/// when you only need to inspect the event without taking ownership.
///
/// Use [`RawUserEventRef::to_owned`] to convert to an owned [`RawUserEvent`]
/// when you need to store the event data.
#[derive(Debug, Clone, Copy)]
pub struct RawUserEventRef<'a> {
    /// The name of the event (e.g., "CounterIncremented").
    event_name: &'a str,
    /// The Borsh-serialized event data.
    event_bytes: &'a [u8],
    /// The RFC3339 timestamp of when the event was emitted.
    timestamp: &'a str,
    /// The operation index within the activation.
    operation_index: u32,
}

#[bon]
impl<'a> RawUserEventRef<'a> {
    /// Creates a new borrowed view of a raw user event.
    #[builder]
    pub fn new(
        event_name: &'a str,
        event_bytes: &'a [u8],
        timestamp: &'a str,
        operation_index: u32,
    ) -> Self {
        Self {
            event_name,
            event_bytes,
            timestamp,
            operation_index,
        }
    }

    /// Returns the event name.
    pub fn event_name(&self) -> &str {
        self.event_name
    }

    /// Returns the serialized event bytes.
    pub fn event_bytes(&self) -> &[u8] {
        self.event_bytes
    }

    /// Returns the timestamp of when the event was emitted.
    pub fn timestamp(&self) -> &str {
        self.timestamp
    }

    /// Returns the operation index within the activation.
    pub fn operation_index(&self) -> u32 {
        self.operation_index
    }

    /// Converts this borrowed view to an owned [`RawUserEvent`].
    pub fn to_owned(&self) -> RawUserEvent {
        RawUserEvent::builder()
            .event_name(self.event_name.to_string())
            .event_bytes(self.event_bytes.to_vec())
            .timestamp(self.timestamp.to_string())
            .operation_index(self.operation_index)
            .build()
    }
}

impl RawUserEvent {
    /// Creates a borrowed view of this event.
    pub fn to_ref(&self) -> RawUserEventRef<'_> {
        RawUserEventRef {
            event_name: &self.event_name,
            event_bytes: &self.event_bytes,
            timestamp: &self.timestamp,
            operation_index: self.operation_index,
        }
    }
}

/// Context information about a decoded event from block data.
///
/// This struct provides metadata about where the event was emitted,
/// useful for indexers and block explorers.
#[derive(Debug, Clone)]
pub struct BlockEventContext {
    /// The component ID (contract address) that emitted the event.
    contract_id: ComponentId,

    /// The component type index within the contract (0 = root, 1+ = other components).
    ///
    /// This is `None` if the component index could not be parsed from the component ID.
    component_index: Option<u32>,

    /// The entity ID where the event was emitted.
    entity_id: String,

    /// The activation ID during which the event was emitted.
    activation_id: String,
}

#[bon]
impl BlockEventContext {
    /// Create a new block event context.
    #[builder]
    pub fn new(contract_id: ComponentId, entity_id: String, activation_id: String) -> Self {
        let component_index = parse_component_index(&contract_id).ok();
        Self {
            contract_id,
            component_index,
            entity_id,
            activation_id,
        }
    }

    /// Returns the component ID (contract address) that emitted the event.
    pub fn contract_id(&self) -> &ComponentId {
        &self.contract_id
    }

    /// Returns the component type index within the contract.
    pub fn component_index(&self) -> Option<u32> {
        self.component_index
    }

    /// Returns the entity ID where the event was emitted.
    pub fn entity_id(&self) -> &str {
        &self.entity_id
    }

    /// Returns the activation ID during which the event was emitted.
    pub fn activation_id(&self) -> &str {
        &self.activation_id
    }
}

/// Parses the component type index from a ComponentId string.
///
/// The ComponentId can be in one of two formats:
/// - Hex-encoded bytes (e.g., "0x...") - used by RPC/block data
/// - Bech32m format (e.g., "grd@...,grd@...,grd@...,grd@...") - used by display
///
/// # Arguments
///
/// * `component_id` - The component ID to parse
///
/// # Returns
///
/// The component type index (0 for root, 1+ for other components).
///
/// # Errors
///
/// Returns `EventDecodeError::InvalidComponentId` if the component ID cannot be parsed.
pub fn parse_component_index(component_id: &ComponentId) -> Result<u32, EventDecodeError> {
    use std::str::FromStr;

    // First, try to parse as bech32m format (display format)
    if let Ok(gvm_component_id) = GvmComponentId::from_str(&component_id.0) {
        let component_type_index = gvm_component_id
            .header()
            .component_code_id()
            .component_type_index()
            .as_u32();
        return Ok(component_type_index);
    }

    // Otherwise, try to parse as hex-encoded bytes (RPC format)
    let hex_str = component_id.0.strip_prefix("0x").unwrap_or(&component_id.0);
    let bytes = hex::decode(hex_str).map_err(|e| {
        EventDecodeError::InvalidComponentId(format!("{}: invalid hex: {}", component_id.0, e))
    })?;

    let gvm_component_id: GvmComponentId = borsh::from_slice(&bytes).map_err(|e| {
        EventDecodeError::InvalidComponentId(format!(
            "{}: failed to deserialize GvmComponentId: {}",
            component_id.0, e
        ))
    })?;

    // Get the component type index from the header's component_code_id
    let component_type_index = gvm_component_id
        .header()
        .component_code_id()
        .component_type_index()
        .as_u32();

    Ok(component_type_index)
}

/// Parses the contract code ID from a ComponentId string.
///
/// The contract code ID uniquely identifies the contract code (push result),
/// independent of where it's deployed. This is used to match events by contract code
/// rather than by specific deployment address.
///
/// The ComponentId can be in one of two formats:
/// - Hex-encoded bytes (e.g., "0x...") - used by RPC/block data
/// - Bech32m format (e.g., "grd@...,grd@...,grd@...,grd@...") - used by display
///
/// # Arguments
///
/// * `component_id` - The component ID to parse
///
/// # Returns
///
/// The contract code ID.
///
/// # Errors
///
/// Returns `EventDecodeError::InvalidComponentId` if the component ID cannot be parsed.
pub fn parse_contract_code_id(
    component_id: &ComponentId,
) -> Result<GvmContractCodeId, EventDecodeError> {
    use std::str::FromStr;

    // First, try to parse as bech32m format (display format)
    if let Ok(gvm_component_id) = GvmComponentId::from_str(&component_id.0) {
        return Ok(gvm_component_id
            .header()
            .component_code_id()
            .contract_code_id());
    }

    // Otherwise, try to parse as hex-encoded bytes (RPC format)
    let hex_str = component_id.0.strip_prefix("0x").unwrap_or(&component_id.0);
    let bytes = hex::decode(hex_str).map_err(|e| {
        EventDecodeError::InvalidComponentId(format!("{}: invalid hex: {}", component_id.0, e))
    })?;

    let gvm_component_id: GvmComponentId = borsh::from_slice(&bytes).map_err(|e| {
        EventDecodeError::InvalidComponentId(format!(
            "{}: failed to deserialize GvmComponentId: {}",
            component_id.0, e
        ))
    })?;

    Ok(gvm_component_id
        .header()
        .component_code_id()
        .contract_code_id())
}

/// Extracts a user event from an RPC Event if it's a GVM user event.
///
/// # Arguments
///
/// * `event` - The RPC event to extract from
///
/// # Returns
///
/// * `Ok(Some(RawUserEvent))` - If the event is a GVM user event
/// * `Ok(None)` - If the event is not a GVM event or is a kernel event
/// * `Err(EventDecodeError)` - If the event payload cannot be deserialized
pub fn extract_user_event(event: &Event) -> Result<Option<RawUserEvent>, EventDecodeError> {
    // Only process GVM events (not GvmKernel or other types)
    if event.event_type != GVM_EVENT_TYPE {
        return Ok(None);
    }

    // Deserialize the GVM event payload
    let gvm_payload: GvmEventPayload = borsh::from_slice(event.payload.as_ref())
        .map_err(|e| EventDecodeError::InvalidPayload(e.to_string()))?;

    // Extract UserEvent from the payload
    match gvm_payload {
        GvmEventPayload::UserEvent(user_event) => Ok(Some(
            RawUserEvent::builder()
                .event_name(user_event.name().to_string())
                .event_bytes(user_event.serialized_data().to_vec())
                .timestamp(event.timestamp.clone())
                .operation_index(event.operation_index)
                .build(),
        )),
        GvmEventPayload::KernelEvent(_) => {
            // This is a kernel event, skip
            Ok(None)
        }
    }
}

/// Extracts all user events from an ActivationInfo.
///
/// # Arguments
///
/// * `activation_info` - The activation info to extract events from
///
/// # Returns
///
/// A vector of raw user events that can be decoded using events::Events::decode.
///
/// # Errors
///
/// Returns an error if any event payload cannot be deserialized.
pub fn extract_user_events_from_activation(
    activation_info: &ActivationInfo,
) -> Result<Vec<RawUserEvent>, EventDecodeError> {
    let mut result = Vec::new();

    for event in &activation_info.events {
        if let Some(user_event) = extract_user_event(event)? {
            result.push(user_event);
        }
    }

    Ok(result)
}

/// Extracts all user events from a ClosedBlock with their context.
///
/// This function iterates through all activations in the block and extracts
/// user events along with their context (contract address, entity ID, activation ID).
///
/// # Arguments
///
/// * `block` - The closed block to extract events from
///
/// # Returns
///
/// A vector of tuples containing (BlockEventContext, RawUserEvent) for each user event.
///
/// # Errors
///
/// Returns an error if any event payload cannot be deserialized.
pub fn extract_user_events_from_block(
    block: &ClosedBlock,
) -> Result<Vec<(BlockEventContext, RawUserEvent)>, EventDecodeError> {
    let mut result = Vec::new();

    for order_event in &block.order_events {
        // Only process ActivationEnd events (which contain the operation results)
        let activation_end = match &order_event.kind {
            BlockOrderEventKind::ActivationEnd(end) => end,
            BlockOrderEventKind::ActivationStart(_) => continue,
        };

        let entity_id = order_event.entity.0.clone();
        let activation_id = order_event.activation_id.0.clone();

        for op_result in &activation_end.operation_results {
            let contract_address = op_result.target_component.clone();

            for event in &op_result.events {
                if let Some(user_event) = extract_user_event(event)? {
                    let context = BlockEventContext::builder()
                        .contract_id(contract_address.clone())
                        .entity_id(entity_id.clone())
                        .activation_id(activation_id.clone())
                        .build();
                    result.push((context, user_event));
                }
            }
        }
    }

    Ok(result)
}

/// Checks if an event is a GVM user event (not a kernel event).
///
/// # Arguments
///
/// * `event` - The RPC event to check
///
/// # Returns
///
/// `true` if the event is a GVM user event, `false` otherwise.
pub fn is_gvm_user_event(event: &Event) -> bool {
    event.event_type == GVM_EVENT_TYPE
}

/// Checks if an event is a GVM kernel event.
///
/// # Arguments
///
/// * `event` - The RPC event to check
///
/// # Returns
///
/// `true` if the event is a GVM kernel event, `false` otherwise.
pub fn is_gvm_kernel_event(event: &Event) -> bool {
    event.event_type == GVM_KERNEL_EVENT_TYPE
}

/// A parsed GVM event, which can be either a user event or a kernel event.
///
/// Use this enum when you want to process all events from a block or activation,
/// including both user-defined contract events and system kernel events.
#[derive(Debug, Clone)]
pub enum GvmEvent {
    /// A user-defined contract event that needs to be decoded using
    /// the contract's ABI or generated `events::Events::decode()` method.
    User(RawUserEvent),

    /// A kernel event emitted by the GVM runtime.
    /// These are fully typed and don't require additional decoding.
    Kernel(KernelEvent),
}

impl GvmEvent {
    /// Returns `true` if this is a user event.
    pub fn is_user(&self) -> bool {
        matches!(self, Self::User(_))
    }

    /// Returns `true` if this is a kernel event.
    pub fn is_kernel(&self) -> bool {
        matches!(self, Self::Kernel(_))
    }

    /// Returns the user event if this is a user event, `None` otherwise.
    pub fn as_user(&self) -> Option<&RawUserEvent> {
        match self {
            Self::User(event) => Some(event),
            Self::Kernel(_) => None,
        }
    }

    /// Returns the kernel event if this is a kernel event, `None` otherwise.
    pub fn as_kernel(&self) -> Option<&KernelEvent> {
        match self {
            Self::User(_) => None,
            Self::Kernel(event) => Some(event),
        }
    }

    /// Returns the event name.
    ///
    /// For user events, returns the contract event name (e.g., "CounterIncremented").
    /// For kernel events, returns the variant name (e.g., "ActivationResult").
    pub fn event_name(&self) -> &str {
        match self {
            Self::User(event) => event.event_name(),
            Self::Kernel(event) => event.event_name(),
        }
    }
}

/// Extracts a GVM event (user or kernel) from an RPC Event.
///
/// # Arguments
///
/// * `event` - The RPC event to extract from
///
/// # Returns
///
/// * `Ok(Some(GvmEvent))` - If the event is a GVM event (user or kernel)
/// * `Ok(None)` - If the event is not a GVM event
/// * `Err(EventDecodeError)` - If the event payload cannot be deserialized
pub fn extract_gvm_event(event: &Event) -> Result<Option<GvmEvent>, EventDecodeError> {
    // Check if it's a GVM user event
    if event.event_type == GVM_EVENT_TYPE {
        let gvm_payload: GvmEventPayload = borsh::from_slice(event.payload.as_ref())
            .map_err(|e| EventDecodeError::InvalidPayload(e.to_string()))?;

        match gvm_payload {
            GvmEventPayload::UserEvent(user_event) => Ok(Some(GvmEvent::User(
                RawUserEvent::builder()
                    .event_name(user_event.name().to_string())
                    .event_bytes(user_event.serialized_data().to_vec())
                    .timestamp(event.timestamp.clone())
                    .operation_index(event.operation_index)
                    .build(),
            ))),
            GvmEventPayload::KernelEvent(kernel_event) => Ok(Some(GvmEvent::Kernel(kernel_event))),
        }
    } else if event.event_type == GVM_KERNEL_EVENT_TYPE {
        // Kernel events are also serialized as GvmEventPayload (Borsh enum)
        let gvm_payload: GvmEventPayload = borsh::from_slice(event.payload.as_ref())
            .map_err(|e| EventDecodeError::InvalidPayload(e.to_string()))?;
        match gvm_payload {
            GvmEventPayload::KernelEvent(kernel_event) => Ok(Some(GvmEvent::Kernel(kernel_event))),
            GvmEventPayload::UserEvent(_) => Ok(None),
        }
    } else {
        Ok(None)
    }
}

/// Extracts all GVM events (user and kernel) from an ActivationInfo.
///
/// # Arguments
///
/// * `activation_info` - The activation info to extract events from
///
/// # Returns
///
/// A vector of GVM events (both user and kernel).
///
/// # Errors
///
/// Returns an error if any event payload cannot be deserialized.
pub fn extract_gvm_events_from_activation(
    activation_info: &ActivationInfo,
) -> Result<Vec<GvmEvent>, EventDecodeError> {
    let mut result = Vec::new();

    for event in &activation_info.events {
        if let Some(gvm_event) = extract_gvm_event(event)? {
            result.push(gvm_event);
        }
    }

    Ok(result)
}

/// Extracts all GVM events (user and kernel) from a ClosedBlock with their context.
///
/// This function iterates through all activations in the block and extracts
/// both user and kernel events along with their context.
///
/// # Arguments
///
/// * `block` - The closed block to extract events from
///
/// # Returns
///
/// A vector of tuples containing (BlockEventContext, GvmEvent) for each event.
///
/// # Errors
///
/// Returns an error if any event payload cannot be deserialized.
pub fn extract_gvm_events_from_block(
    block: &ClosedBlock,
) -> Result<Vec<(BlockEventContext, GvmEvent)>, EventDecodeError> {
    let mut result = Vec::new();

    for order_event in &block.order_events {
        // Only process ActivationEnd events (which contain the operation results)
        let activation_end = match &order_event.kind {
            BlockOrderEventKind::ActivationEnd(end) => end,
            BlockOrderEventKind::ActivationStart(_) => continue,
        };

        let entity_id = order_event.entity.0.clone();
        let activation_id = order_event.activation_id.0.clone();

        for op_result in &activation_end.operation_results {
            let contract_address = op_result.target_component.clone();

            for event in &op_result.events {
                if let Some(gvm_event) = extract_gvm_event(event)? {
                    let context = BlockEventContext::builder()
                        .contract_id(contract_address.clone())
                        .entity_id(entity_id.clone())
                        .activation_id(activation_id.clone())
                        .build();
                    result.push((context, gvm_event));
                }
            }
        }
    }

    Ok(result)
}

// ============================================================================
// Phase 2: EventParser Registry
// ============================================================================

/// Trait for contract-level event decoders.
///
/// This trait is implemented by the generated contract-level `Events` enum,
/// allowing type-safe decoding of events by component index and event name.
///
/// # Example
///
/// ```ignore
/// // The macro generates this implementation
/// impl ContractEventDecoder for my_contract::Events {
///     fn decode(
///         component_index: u32,
///         event_name: &str,
///         bytes: &[u8],
///     ) -> Result<Self, EventDecodeError> {
///         match component_index {
///             0 => root::events::Events::decode(event_name, bytes).map(Self::Root),
///             1 => holder::events::Events::decode(event_name, bytes).map(Self::Holder),
///             _ => Err(EventDecodeError::UnknownComponent(component_index)),
///         }
///     }
/// }
/// ```
pub trait ContractEventDecoder: Sized + Debug + Send + Sync + 'static {
    /// Number of component types that can emit events in this contract.
    ///
    /// This is used to limit the brute-force search when the component index
    /// is unknown, avoiding unnecessary decode attempts.
    const COMPONENT_COUNT: u32;

    /// Decode an event from its component index, name, and serialized bytes.
    ///
    /// # Arguments
    ///
    /// * `component_index` - The component type index (0 = root, 1+ = other components)
    /// * `event_name` - The name of the event
    /// * `bytes` - The Borsh-serialized event data
    ///
    /// # Returns
    ///
    /// The decoded event, or an error if decoding fails.
    ///
    /// # Errors
    ///
    /// * [`EventDecodeError::UnknownComponent`] - If the component index is not recognized
    /// * [`EventDecodeError::UnknownEvent`] - If the event name is not recognized
    /// * [`EventDecodeError::Deserialize`] - If the event bytes cannot be deserialized
    ///
    /// # Panics
    ///
    /// This function does not panic.
    fn decode(
        component_index: u32,
        event_name: &str,
        bytes: &[u8],
    ) -> Result<Self, EventDecodeError>;

    /// Check if a given event name is known to this contract.
    ///
    /// # Arguments
    ///
    /// * `event_name` - The name of the event to check
    ///
    /// # Returns
    ///
    /// `true` if the event name is recognized by this contract, `false` otherwise.
    ///
    /// # Panics
    ///
    /// This function does not panic.
    fn is_known_event(event_name: &str) -> bool;
}

// ============================================================================
// EventParser: Type-erased parser with typed registration
// ============================================================================

/// A type-erased event that can hold any contract event type.
///
/// This is used by `EventParser` to store events from different contracts
/// without requiring a unified event enum.
pub struct AnyEvent {
    inner: Arc<dyn Any + Send + Sync>,
    type_name: &'static str,
}

impl Debug for AnyEvent {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.debug_struct("AnyEvent")
            .field("type_name", &self.type_name)
            .finish_non_exhaustive()
    }
}

impl Clone for AnyEvent {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
            type_name: self.type_name,
        }
    }
}

impl AnyEvent {
    /// Creates a new AnyEvent wrapping the given value.
    fn new<T: Any + Send + Sync + 'static>(value: T) -> Self {
        Self {
            inner: Arc::new(value),
            type_name: type_name::<T>(),
        }
    }

    /// Returns the type name of the wrapped event.
    pub fn type_name(&self) -> &'static str {
        self.type_name
    }

    /// Attempts to downcast to a concrete event type.
    ///
    /// Returns `Some(&T)` if the event is of type `T`, `None` otherwise.
    pub fn downcast_ref<T: 'static>(&self) -> Option<&T> {
        self.inner.downcast_ref()
    }

    /// Checks if this event is of the given type.
    pub fn is<T: 'static>(&self) -> bool {
        self.inner.is::<T>()
    }
}

/// A decoded user event enriched with kernel event context.
///
/// This struct wraps a type-erased decoded event and attaches the `GvmComponentId`
/// resolved from kernel events in the same operation, plus the kernel events themselves
/// for debugging and correlation.
pub struct EnrichedUserEvent {
    inner: AnyEvent,
    gvm_component_id: Option<GvmComponentId>,
    kernel_events: Vec<KernelEvent>,
}

impl Debug for EnrichedUserEvent {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.debug_struct("EnrichedUserEvent")
            .field("type_name", &self.inner.type_name())
            .field("gvm_component_id", &self.gvm_component_id)
            .field("kernel_events_count", &self.kernel_events.len())
            .finish()
    }
}

impl Clone for EnrichedUserEvent {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
            gvm_component_id: self.gvm_component_id,
            kernel_events: self.kernel_events.clone(),
        }
    }
}

impl EnrichedUserEvent {
    /// Returns the GVM component ID extracted from kernel events, if available.
    ///
    /// This is resolved from `EntrypointCallData.callee` or `CallRoutedData.original_callee`
    /// kernel events in the same operation result.
    pub fn gvm_component_id(&self) -> Option<&GvmComponentId> {
        self.gvm_component_id.as_ref()
    }

    /// Returns kernel events from the same operation result.
    ///
    /// These are provided for debugging and correlation purposes. They describe
    /// the execution context (call, yield, result) surrounding the user event.
    pub fn kernel_events(&self) -> &[KernelEvent] {
        &self.kernel_events
    }

    /// Returns the type name of the wrapped decoded event.
    pub fn type_name(&self) -> &'static str {
        self.inner.type_name()
    }

    /// Attempts to downcast to a concrete event type.
    ///
    /// Returns `Some(&T)` if the event is of type `T`, `None` otherwise.
    pub fn downcast_ref<T: 'static>(&self) -> Option<&T> {
        self.inner.downcast_ref()
    }

    /// Checks if this event is of the given type.
    pub fn is<T: 'static>(&self) -> bool {
        self.inner.is::<T>()
    }
}

/// Result of parsing an event.
///
/// Only user events are emitted; kernel events are embedded inside the user
/// event as debugging context via [`EnrichedUserEvent::kernel_events`].
#[derive(Debug)]
pub enum ParsedEvent {
    /// Successfully decoded user event with kernel context.
    User {
        /// Context about where the event was emitted.
        context: BlockEventContext,
        /// The decoded event enriched with kernel context.
        event: EnrichedUserEvent,
    },
    /// Event that could not be decoded (no registered decoder or unknown event type).
    UnknownEvent {
        /// Context about where the event was emitted.
        context: BlockEventContext,
        /// The raw event data.
        raw: RawUserEvent,
        /// Kernel events from the same operation result.
        kernel_events: Vec<KernelEvent>,
        /// Why the event could not be decoded.
        reason: UnknownEventReason,
    },
    /// Failed to decode a user event.
    DecodeFailed {
        /// Context about where the event was emitted.
        context: BlockEventContext,
        /// The error that occurred.
        error: EventDecodeError,
        /// The raw event data.
        raw: RawUserEvent,
        /// Kernel events from the same operation result.
        kernel_events: Vec<KernelEvent>,
    },
}

impl ParsedEvent {
    /// Returns the context for this event.
    pub fn context(&self) -> &BlockEventContext {
        match self {
            Self::User { context, .. }
            | Self::UnknownEvent { context, .. }
            | Self::DecodeFailed { context, .. } => context,
        }
    }

    /// Returns `true` if this is a successfully decoded user event.
    pub fn is_user(&self) -> bool {
        matches!(self, Self::User { .. })
    }

    /// Attempts to get the user event as a specific type.
    ///
    /// Returns `Some(&T)` if this is a `User` variant and the event is of type `T`.
    pub fn as_user<T: 'static>(&self) -> Option<&T> {
        match self {
            Self::User { event, .. } => event.downcast_ref(),
            _ => None,
        }
    }

    /// Returns the kernel events associated with this parsed event.
    pub fn kernel_events(&self) -> &[KernelEvent] {
        match self {
            Self::User { event, .. } => event.kernel_events(),
            Self::UnknownEvent { kernel_events, .. } | Self::DecodeFailed { kernel_events, .. } => {
                kernel_events
            }
        }
    }

    /// Returns the raw event if this is an unknown event or decode failed.
    pub fn as_raw(&self) -> Option<&RawUserEvent> {
        match self {
            Self::UnknownEvent { raw, .. } | Self::DecodeFailed { raw, .. } => Some(raw),
            _ => None,
        }
    }

    /// Returns the reason an event was classified as unknown.
    ///
    /// Returns `Some` only for the `UnknownEvent` variant.
    pub fn reason(&self) -> Option<&UnknownEventReason> {
        match self {
            Self::UnknownEvent { reason, .. } => Some(reason),
            _ => None,
        }
    }
}

/// Type alias for decoder functions in EventParser.
type AnyDecoderFn =
    Box<dyn Fn(u32, &str, &[u8]) -> Result<AnyEvent, EventDecodeError> + Send + Sync>;

/// Entry storing a decoder function and its associated metadata.
struct DecoderEntry {
    /// The decoder function.
    decoder: AnyDecoderFn,
    /// Number of component types that can emit events.
    component_count: u32,
}

/// Event parser that supports registering different event types per contract code.
///
/// The `EventParser` allows registering decoders for different contracts identified
/// by their contract code ID (the result of a push operation). This means events
/// are matched by the contract code, not by the specific deployment address.
///
/// Events are stored as type-erased `AnyEvent` values that can be downcast
/// to their concrete types.
///
/// # Example
///
/// ```ignore
/// use client_sdk::events::{EventParser, ParsedEvent};
///
/// // Create parser and register decoders for different contracts
/// let mut parser = EventParser::new();
///
/// // Register using the push result (contract code ID)
/// let token_push_id = fungible_token::push_contract(...).await?;
/// parser.register::<fungible_token::Events>(token_push_id);
///
/// // Parse events from a block -- only user events are returned
/// let events = parser.parse_block(&block);
///
/// for event in &events {
///     match event {
///         ParsedEvent::User { context, event } => {
///             // Access the GvmComponentId from kernel events
///             if let Some(gvm_id) = event.gvm_component_id() {
///                 println!("Component: {:?}", gvm_id);
///             }
///             // Inspect related kernel events
///             for ke in event.kernel_events() {
///                 println!("Kernel: {}", ke.event_name());
///             }
///             // Downcast to a concrete type
///             if let Some(ft) = event.downcast_ref::<fungible_token::Events>() {
///                 println!("Fungible token event: {:?}", ft);
///             }
///         }
///         _ => {}
///     }
/// }
/// ```
///
/// Accumulates mutable state while parsing a single block.
///
/// This is a temporary struct that groups per-block mutable data used during
/// the two-pass event parsing algorithm. It is created at the start of
/// `parse_block` and consumed at the end. Its fields include the block-level
/// execution-ID-to-component-ID map, finished execution tracking, and the
/// accumulated parsed events.
struct BlockParsingState {
    /// Block-level map: execution_id -> GvmComponentId.
    /// Accumulated across OperationResults so that result-only operations
    /// (which lack a callee) can still find their component ID.
    execution_map: HashMap<UniqueExecutionId, GvmComponentId>,
    /// Execution IDs that finished in this block (ExecutionYield with Finish).
    finished_executions: HashSet<UniqueExecutionId>,
    /// Parsed events collected during block processing.
    parsed_events: Vec<ParsedEvent>,
}

impl BlockParsingState {
    fn new() -> Self {
        Self {
            execution_map: HashMap::new(),
            finished_executions: HashSet::new(),
            parsed_events: Vec::new(),
        }
    }
}

/// Opaque handle returned by [`EventParser::register_filter`] to identify a
/// registered filter when retrieving results from [`FilteredResults`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FilterId(u32);

/// Type-erased boxed value produced by a filter match.
type AnyBoxed = Box<dyn Any + Send + Sync>;

/// Type alias for the per-filter match list stored in [`FilteredResults`].
type FilterMatchList = Vec<(BlockEventContext, AnyBoxed)>;

/// Type-erased filter closure signature.
type FilterApplyFn = Box<dyn Fn(&AnyEvent) -> Option<AnyBoxed> + Send + Sync>;

/// Type-erased filter that can be applied to a decoded [`AnyEvent`].
struct RegisteredFilter {
    /// Attempts to apply the filter. Returns `Some(AnyBoxed)` when the
    /// event matches, `None` otherwise.
    apply: FilterApplyFn,
}

pub struct EventParser {
    decoders: HashMap<GvmContractCodeId, DecoderEntry>,
    /// Persistent map of execution IDs to their `GvmComponentId` for executions
    /// that have yielded but not yet finished. This enables cross-block resolution
    /// when a call starts in one block and the result/user events land in a later block.
    pending_executions: HashMap<UniqueExecutionId, GvmComponentId>,
    /// Registered filters keyed by their [`FilterId`].
    filters: HashMap<FilterId, RegisteredFilter>,
    /// Monotonic counter for generating unique [`FilterId`] values.
    next_filter_id: u32,
}

impl Default for EventParser {
    fn default() -> Self {
        Self::new()
    }
}

impl EventParser {
    /// Creates a new empty event parser.
    pub fn new() -> Self {
        Self {
            decoders: HashMap::new(),
            pending_executions: HashMap::new(),
            filters: HashMap::new(),
            next_filter_id: 0,
        }
    }

    /// Registers a decoder for a contract using its contract code ID.
    ///
    /// The contract code ID is typically the result of `push_contract()`.
    /// All deployments of the same contract code will use this decoder.
    ///
    /// # Arguments
    ///
    /// * `contract_code_id` - The contract code ID (from push result)
    ///
    /// # Type Parameters
    ///
    /// * `D` - The event type that implements `ContractEventDecoder`
    pub fn register<D>(&mut self, contract_code_id: GvmContractCodeId)
    where
        D: ContractEventDecoder,
    {
        self.decoders.insert(
            contract_code_id,
            DecoderEntry {
                decoder: Box::new(|idx, name, bytes| {
                    D::decode(idx, name, bytes).map(AnyEvent::new)
                }),
                component_count: D::COMPONENT_COUNT,
            },
        );
    }

    /// Registers a custom decoder function for a contract.
    ///
    /// Use this when you need custom decoding logic beyond what `ContractEventDecoder` provides.
    ///
    /// # Arguments
    ///
    /// * `contract_code_id` - The contract code ID (from push result)
    /// * `component_count` - Number of component types that can emit events
    /// * `decoder` - Function that decodes events and returns the concrete type
    pub fn register_fn<D, F>(
        &mut self,
        contract_code_id: GvmContractCodeId,
        component_count: u32,
        decoder: F,
    ) where
        D: Any + Send + Sync + 'static,
        F: Fn(u32, &str, &[u8]) -> Result<D, EventDecodeError> + Send + Sync + 'static,
    {
        self.decoders.insert(
            contract_code_id,
            DecoderEntry {
                decoder: Box::new(move |idx, name, bytes| {
                    decoder(idx, name, bytes).map(AnyEvent::new)
                }),
                component_count,
            },
        );
    }

    /// Checks if a decoder is registered for the given contract code ID.
    pub fn has_decoder(&self, contract_code_id: &GvmContractCodeId) -> bool {
        self.decoders.contains_key(contract_code_id)
    }

    /// Returns the number of registered decoders.
    pub fn decoder_count(&self) -> usize {
        self.decoders.len()
    }

    /// Returns an iterator over parsed events from a block.
    ///
    /// The two-pass algorithm requires collecting events per `OperationResult`,
    /// so this method collects internally and returns an iterator over the result.
    ///
    /// # Arguments
    ///
    /// * `block` - The closed block to iterate events from
    ///
    /// # Returns
    ///
    /// An iterator yielding `ParsedEvent` for each decoded user event in the block.
    ///
    /// # Example
    ///
    /// ```ignore
    /// for event in parser.iter_block(&block) {
    ///     if let ParsedEvent::User { event, .. } = event {
    ///         if let Some(ft) = event.downcast_ref::<fungible_token::Events>() {
    ///             println!("Fungible token event: {:?}", ft);
    ///         }
    ///     }
    /// }
    /// ```
    pub fn iter_block(&mut self, block: &ClosedBlock) -> impl Iterator<Item = ParsedEvent> {
        self.parse_block(block).into_iter()
    }

    /// Parses block events with a type-safe filter.
    ///
    /// The filter receives the decoded event and returns `Some(T)` for events to keep.
    /// This is useful for extracting specific event types without manual pattern matching.
    ///
    /// # Type Parameters
    ///
    /// * `D` - The contract event type that implements `ContractEventDecoder`
    /// * `T` - The type returned by the filter for matching events
    /// * `F` - The filter function type
    ///
    /// # Arguments
    ///
    /// * `block` - The closed block to parse events from
    /// * `filter` - Function that receives decoded events and returns `Some(T)` for matches
    ///
    /// # Returns
    ///
    /// A vector of (context, filtered_value) tuples for events that matched the filter.
    ///
    /// # Example
    ///
    /// ```ignore
    /// // Extract only MintEvent data from the block
    /// let mints = parser.parse_block_filtered::<fungible_token::Events, _, _>(
    ///     &block,
    ///     |event| match event {
    ///         fungible_token::Events::Root(
    ///             fungible_token::root::events::Events::MintEvent(data)
    ///         ) => Some(data.clone()),
    ///         _ => None,
    ///     },
    /// );
    ///
    /// for (context, mint_data) in mints {
    ///     println!("Minted {} tokens", mint_data.amount.0);
    /// }
    /// ```
    pub fn parse_block_filtered<D, T, F>(
        &mut self,
        block: &ClosedBlock,
        filter: F,
    ) -> Vec<(BlockEventContext, T)>
    where
        D: ContractEventDecoder + 'static,
        T: 'static,
        F: Fn(&D) -> Option<T> + 'static,
    {
        self.iter_block_filtered(block, filter).collect()
    }

    /// Returns an iterator over filtered events from a block.
    ///
    /// Similar to `parse_block_filtered` but returns an iterator for lazy evaluation.
    ///
    /// # Type Parameters
    ///
    /// * `D` - The contract event type that implements `ContractEventDecoder`
    /// * `T` - The type returned by the filter for matching events
    /// * `F` - The filter function type
    ///
    /// # Arguments
    ///
    /// * `block` - The closed block to iterate events from
    /// * `filter` - Function that receives decoded events and returns `Some(T)` for matches
    ///
    /// # Returns
    ///
    /// An iterator yielding (context, filtered_value) tuples for matching events.
    pub fn iter_block_filtered<D, T, F>(
        &mut self,
        block: &ClosedBlock,
        filter: F,
    ) -> impl Iterator<Item = (BlockEventContext, T)>
    where
        D: ContractEventDecoder + 'static,
        T: 'static,
        F: Fn(&D) -> Option<T> + 'static,
    {
        self.iter_block(block).filter_map(move |parsed| {
            if let ParsedEvent::User { context, event } = parsed {
                let typed = event.downcast_ref::<D>()?;
                let result = filter(typed)?;
                Some((context, result))
            } else {
                None
            }
        })
    }

    /// Parses all events from a closed block.
    ///
    /// Uses a two-pass approach per `OperationResult`:
    /// 1. **Phase 1**: Classify events, extract kernel events and build
    ///    `execution_id -> GvmComponentId` mappings.
    /// 2. **Phase 2**: Decode user events using the `GvmComponentId` from kernel events
    ///    to look up the correct decoder via `GvmContractCodeId`.
    ///
    /// Only user events are returned. Kernel events are attached to each user event
    /// via [`EnrichedUserEvent::kernel_events`] for debugging.
    ///
    /// # Arguments
    ///
    /// * `block` - The closed block to parse events from
    ///
    /// # Returns
    ///
    /// A vector of parsed user events.
    pub fn parse_block(&mut self, block: &ClosedBlock) -> Vec<ParsedEvent> {
        let mut state = BlockParsingState::new();

        for order_event in &block.order_events {
            let activation_end = match &order_event.kind {
                BlockOrderEventKind::ActivationEnd(end) => end,
                BlockOrderEventKind::ActivationStart(_) => continue,
            };

            let entity_id = order_event.entity.0.clone();
            let activation_id = order_event.activation_id.0.clone();

            for op_result in &activation_end.operation_results {
                let contract_address = op_result.target_component.clone();

                self.parse_operation_result(
                    op_result,
                    &contract_address,
                    &entity_id,
                    &activation_id,
                    &mut state,
                );
            }
        }

        // Update persistent state for cross-block resolution:
        // 1. Add unfinished executions discovered in this block
        for (exec_id, gvm_id) in &state.execution_map {
            if !state.finished_executions.contains(exec_id) {
                self.pending_executions.insert(*exec_id, *gvm_id);
            }
        }
        // 2. Remove finished executions from persistent state
        for exec_id in &state.finished_executions {
            self.pending_executions.remove(exec_id);
        }

        state.parsed_events
    }

    /// Two-pass parsing of a single `OperationResult`.
    fn parse_operation_result(
        &self,
        op_result: &OperationResult,
        contract_address: &ComponentId,
        entity_id: &str,
        activation_id: &str,
        block_state: &mut BlockParsingState,
    ) {
        // Phase 1: classify all events in this operation
        let mut kernel_events: Vec<KernelEvent> = Vec::new();
        let mut raw_user_events: Vec<RawUserEvent> = Vec::new();
        let mut malformed_error: Option<String> = None;

        for event in &op_result.events {
            match extract_gvm_event(event) {
                Ok(Some(GvmEvent::Kernel(ke))) => {
                    if let Some(gvm_id) = ke.gvm_component_id() {
                        block_state.execution_map.insert(ke.execution_id(), *gvm_id);
                    }
                    if ke.is_execution_finished() {
                        block_state.finished_executions.insert(ke.execution_id());
                    }
                    kernel_events.push(ke);
                }
                Ok(Some(GvmEvent::User(raw))) => {
                    raw_user_events.push(raw);
                }
                Ok(None) => {
                    // Non-GVM event type — skip silently
                }
                Err(e) => {
                    // GVM-typed event that failed to deserialize.
                    // Record the first error; if there are user events in this
                    // operation they will be marked as MalformedPayload.
                    if malformed_error.is_none() {
                        warn!(
                            error = %e,
                            event_type = %event.event_type,
                            "Failed to deserialize GVM event payload"
                        );
                        malformed_error = Some(e.to_string());
                    }
                }
            }
        }

        // Skip OperationResults with no user events
        if raw_user_events.is_empty() {
            return;
        }

        // If we encountered a malformed payload error, all user events in this
        // operation are tainted — we cannot trust the kernel context.
        if let Some(ref payload_error) = malformed_error {
            for raw_event in raw_user_events {
                let context = BlockEventContext::builder()
                    .contract_id(contract_address.clone())
                    .entity_id(entity_id.to_string())
                    .activation_id(activation_id.to_string())
                    .build();
                block_state.parsed_events.push(ParsedEvent::UnknownEvent {
                    context,
                    raw: raw_event,
                    kernel_events: kernel_events.clone(),
                    reason: UnknownEventReason::MalformedPayload {
                        error: payload_error.clone(),
                    },
                });
            }
            return;
        }

        // Phase 2: resolve GvmComponentId for this operation
        // Checks: direct kernel events -> block-level map -> cross-block persistent map
        let gvm_component_id = Self::resolve_gvm_component_id(
            &kernel_events,
            &block_state.execution_map,
            &self.pending_executions,
        );

        // Determine the reason and decoder entry based on resolution result
        let decoder_info = match gvm_component_id {
            Some(gvm_id) => {
                let code_id = gvm_id.header().component_code_id().contract_code_id();
                let component_type_index = gvm_id
                    .header()
                    .component_code_id()
                    .component_type_index()
                    .as_u32();
                match self.decoders.get(&code_id) {
                    Some(entry) => Ok((entry, component_type_index)),
                    None => Err(UnknownEventReason::NoRegisteredDecoder {
                        contract_code_id: code_id,
                    }),
                }
            }
            None => Err(UnknownEventReason::MissingGvmComponentId),
        };

        // Phase 3: decode each user event
        for raw_event in raw_user_events {
            let context = BlockEventContext::builder()
                .contract_id(contract_address.clone())
                .entity_id(entity_id.to_string())
                .activation_id(activation_id.to_string())
                .build();

            let parsed = match &decoder_info {
                Ok((entry, component_type_index)) => self.decode_user_event_with_entry(
                    raw_event,
                    context,
                    entry,
                    *component_type_index,
                    gvm_component_id,
                    &kernel_events,
                ),
                Err(reason) => ParsedEvent::UnknownEvent {
                    context,
                    raw: raw_event,
                    kernel_events: kernel_events.clone(),
                    reason: reason.clone(),
                },
            };

            block_state.parsed_events.push(parsed);
        }
    }

    /// Resolves the `GvmComponentId` for an operation from its kernel events.
    ///
    /// Resolution order:
    /// 1. **Direct**: Extract from call variants (`callee` / `original_callee` fields)
    /// 2. **Block-level**: Look up `execution_id` in the current block's map
    /// 3. **Cross-block**: Look up `execution_id` in the persistent pending executions map
    fn resolve_gvm_component_id(
        kernel_events: &[KernelEvent],
        block_execution_map: &HashMap<UniqueExecutionId, GvmComponentId>,
        pending_executions: &HashMap<UniqueExecutionId, GvmComponentId>,
    ) -> Option<GvmComponentId> {
        // Direct: look for kernel events that carry a GvmComponentId
        for ke in kernel_events {
            if let Some(gvm_id) = ke.gvm_component_id() {
                return Some(*gvm_id);
            }
        }

        // Block-level: look up via execution_id in the current block's map
        for ke in kernel_events {
            if let Some(gvm_id) = block_execution_map.get(&ke.execution_id()) {
                return Some(*gvm_id);
            }
        }

        // Cross-block: look up via execution_id in the persistent map
        for ke in kernel_events {
            if let Some(gvm_id) = pending_executions.get(&ke.execution_id()) {
                return Some(*gvm_id);
            }
        }

        None
    }

    /// Decodes a single user event using a resolved decoder entry.
    fn decode_user_event_with_entry(
        &self,
        raw_event: RawUserEvent,
        context: BlockEventContext,
        entry: &DecoderEntry,
        component_type_index: u32,
        gvm_component_id: Option<GvmComponentId>,
        kernel_events: &[KernelEvent],
    ) -> ParsedEvent {
        // Try with the exact component type index from the GvmComponentId first
        match (entry.decoder)(
            component_type_index,
            raw_event.event_name(),
            raw_event.event_bytes(),
        ) {
            Ok(decoded) => {
                return ParsedEvent::User {
                    context,
                    event: EnrichedUserEvent {
                        inner: decoded,
                        gvm_component_id,
                        kernel_events: kernel_events.to_vec(),
                    },
                };
            }
            Err(_) => {
                // Fall through to brute-force if the exact index didn't work
            }
        }

        // Brute-force: try all component indices
        let mut last_error = None;
        for idx in 0..entry.component_count {
            if idx == component_type_index {
                continue; // Already tried
            }
            match (entry.decoder)(idx, raw_event.event_name(), raw_event.event_bytes()) {
                Ok(decoded) => {
                    return ParsedEvent::User {
                        context,
                        event: EnrichedUserEvent {
                            inner: decoded,
                            gvm_component_id,
                            kernel_events: kernel_events.to_vec(),
                        },
                    };
                }
                Err(e) => {
                    last_error = Some(e);
                }
            }
        }

        ParsedEvent::DecodeFailed {
            context,
            error: last_error.unwrap_or_else(|| {
                EventDecodeError::UnknownEvent(raw_event.event_name().to_string())
            }),
            raw: raw_event,
            kernel_events: kernel_events.to_vec(),
        }
    }

    // ========================================================================
    // Multi-filter API
    // ========================================================================

    /// Registers a typed filter and returns a [`FilterId`] handle.
    ///
    /// The filter closure receives a reference to the decoded contract event
    /// (`&D`) and returns `Some(T)` for events that match, or `None` to skip.
    /// Multiple filters can be registered and applied in a single pass via
    /// [`parse_block_with_filters`](Self::parse_block_with_filters).
    ///
    /// # Type Parameters
    ///
    /// * `D` - The contract event type that implements [`ContractEventDecoder`]
    /// * `T` - The type extracted by the filter for matching events
    /// * `F` - The filter function type
    ///
    /// # Arguments
    ///
    /// * `filter` - Closure that inspects a decoded event and returns `Some(T)` for matches
    ///
    /// # Returns
    ///
    /// A [`FilterId`] that identifies this filter in subsequent calls.
    pub fn register_filter<D, T, F>(&mut self, filter: F) -> FilterId
    where
        D: ContractEventDecoder + 'static,
        T: Send + Sync + 'static,
        F: Fn(&D) -> Option<T> + Send + Sync + 'static,
    {
        let id = FilterId(self.next_filter_id);
        self.next_filter_id = self.next_filter_id.saturating_add(1);

        self.filters.insert(
            id,
            RegisteredFilter {
                apply: Box::new(move |any_event| {
                    let typed = any_event.downcast_ref::<D>()?;
                    let value = filter(typed)?;
                    Some(Box::new(value))
                }),
            },
        );

        id
    }

    /// Removes a previously registered filter.
    ///
    /// # Arguments
    ///
    /// * `filter_id` - The handle returned by [`register_filter`](Self::register_filter)
    ///
    /// # Returns
    ///
    /// `true` if the filter was found and removed, `false` if no filter
    /// matched the given ID.
    pub fn unregister_filter(&mut self, filter_id: FilterId) -> bool {
        self.filters.remove(&filter_id).is_some()
    }

    /// Returns the number of currently registered filters.
    pub fn filter_count(&self) -> usize {
        self.filters.len()
    }

    /// Parses a block and applies all registered filters in a single pass.
    ///
    /// This is more efficient than calling `parse_block_filtered` multiple
    /// times because the block is parsed only once and every successfully
    /// decoded user event is tested against all registered filters.
    ///
    /// # Arguments
    ///
    /// * `block` - The closed block to parse events from
    ///
    /// # Returns
    ///
    /// A [`FilteredResults`] that can be queried by [`FilterId`] to retrieve
    /// type-safe matched values.
    pub fn parse_block_with_filters(&mut self, block: &ClosedBlock) -> FilteredResults {
        let events = self.parse_block(block);

        let mut results: HashMap<FilterId, FilterMatchList> = HashMap::new();

        for parsed in events {
            if let ParsedEvent::User { context, event } = parsed {
                for (&filter_id, filter) in &self.filters {
                    if let Some(matched) = (filter.apply)(&event.inner) {
                        results
                            .entry(filter_id)
                            .or_default()
                            .push((context.clone(), matched));
                    }
                }
            }
        }

        FilteredResults { results }
    }
}

/// A single matched event from [`FilteredResults::iter_all`].
pub struct FilterMatchRef<'a> {
    /// The filter that produced this match.
    pub filter_id: FilterId,
    /// Block-level context for the event (entity ID, activation ID, etc.).
    pub context: &'a BlockEventContext,
    /// The type-erased matched value. Use `downcast_ref::<T>()` to recover
    /// the concrete type.
    pub value: &'a (dyn Any + Send + Sync),
}

/// Results of applying registered filters via
/// [`EventParser::parse_block_with_filters`].
///
/// Each registered filter that matched at least one event will have an entry
/// keyed by its [`FilterId`]. Results are type-erased internally and can be
/// accessed with the typed [`get`](Self::get) or [`take`](Self::take) methods.
pub struct FilteredResults {
    results: HashMap<FilterId, FilterMatchList>,
}

impl FilteredResults {
    /// Returns borrowed references to matched values for the given filter.
    ///
    /// Each item is a `(&BlockEventContext, &T)` pair. Items whose inner
    /// type does not match `T` are silently skipped (this should not happen
    /// if the same `T` is used as when registering the filter).
    pub fn get<T: 'static>(&self, filter_id: FilterId) -> Vec<(&BlockEventContext, &T)> {
        self.results
            .get(&filter_id)
            .map(|entries| {
                entries
                    .iter()
                    .filter_map(|(ctx, boxed)| boxed.downcast_ref::<T>().map(|val| (ctx, val)))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Takes ownership of matched values for the given filter, removing them
    /// from the results.
    ///
    /// Items whose inner type does not match `T` are dropped.
    pub fn take<T: 'static>(&mut self, filter_id: FilterId) -> Vec<(BlockEventContext, T)> {
        self.results
            .remove(&filter_id)
            .map(|entries| {
                entries
                    .into_iter()
                    .filter_map(|(ctx, boxed)| boxed.downcast::<T>().ok().map(|val| (ctx, *val)))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Returns an iterator over all matched events across every registered
    /// filter.
    ///
    /// Each item is a [`FilterMatchRef`] containing the filter ID, event
    /// context, and a `&dyn Any` reference to the matched value.
    /// Use `downcast_ref::<T>()` on [`FilterMatchRef::value`] to recover the
    /// concrete type.
    pub fn iter_all(&self) -> impl Iterator<Item = FilterMatchRef<'_>> {
        self.results.iter().flat_map(|(&filter_id, entries)| {
            entries.iter().map(move |(ctx, boxed)| FilterMatchRef {
                filter_id,
                context: ctx,
                value: boxed.as_ref(),
            })
        })
    }

    /// Returns `true` if no filter produced any matches.
    pub fn is_empty(&self) -> bool {
        self.results.values().all(Vec::is_empty)
    }

    /// Returns the total number of matched events across all filters.
    pub fn total_matches(&self) -> usize {
        self.results
            .values()
            .fold(0usize, |acc, v| acc.saturating_add(v.len()))
    }
}

/// Type alias for backwards compatibility
#[deprecated(note = "Use `EventParser` directly")]
pub type MultiEventParser = EventParser;

/// Type alias for backwards compatibility
#[deprecated(note = "Use `ParsedEvent` directly")]
pub type MultiParsedEvent = ParsedEvent;
