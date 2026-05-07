//! Event system and time Borsh support for the Gen blockchain.
//!
//! This crate provides:
//! - Typed events and versioned envelopes (`events` module)
//! - Borsh serialization helpers for time types (`time_borsh_support` module)

pub mod account_events;
pub mod events;
pub mod gvm_events;
pub mod kernel_events;
pub mod time_borsh_support;

pub use account_events::{AccountEvent, PushedArtifact};
pub use events::{
    EventEnvelope, EventEnvelopeConversionError, EventEnvelopeDiscriminant, EventPayload,
    EventType, EventTypeDiscriminant, EventVersion, LATEST_EVENT_VERSION,
    MAX_EVENT_ENVELOPE_V1_SIZE_BYTES, V1_EVENT_VERSION, V1Event,
};
pub use gvm_events::GvmEventPayload;
pub use kernel_events::{
    CallRoutedData, EntrypointCallData, EntrypointCallResultData, ExecutionYieldData, KernelEvent,
    KernelEventKind,
};
