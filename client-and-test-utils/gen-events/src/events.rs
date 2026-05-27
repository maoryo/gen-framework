//! Event system with typed events internally and versioned envelopes at boundaries.
//!
//! This module provides the foundational event infrastructure for the Gen blockchain node,
//! enabling both internal typed event handling and external versioned event delivery.
//!
//! ## Core Components
//!
//! ### V1Event
//! Typed event structure used internally by the execution engines. It carries metadata
//! (timestamp, type, name) along with a strongly-typed payload.
//!
//! ### EventEnvelope
//! A versioned, serialized container used at process or network boundaries (e.g., RPC, NATS).
//! It allows consumers to handle different event versions without breaking compatibility.
//!
//! ### EventPayload
//! A trait that defines the structure of concrete event payloads. Each payload type
//! provides its own human-readable name and source subsystem type.

use borsh::{BorshDeserialize, BorshSerialize, from_slice, to_vec};
use bytes::Bytes;
use chrono::{DateTime, Utc};
use digest::Digest;
use gen_digest::HashDigest;
use std::fmt::Debug;
use std::io;
use strum::IntoDiscriminant;
use strum_macros::{Display, EnumDiscriminants, EnumString, FromRepr, IntoStaticStr};
use thiserror::Error;

use crate::time_borsh_support::{deserialize_borsh_datetime_utc, serialize_borsh_datetime_utc};
use vm_primitives::OperationIndexInExecution;

/// Schema version marker for events.
///
/// Indicates the version of the event schema, enabling backward compatibility
/// and schema evolution. Consumers can use this to decide how to decode payloads.
#[derive(Debug, Copy, Clone, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct EventVersion(pub u16);

impl EventVersion {
    /// Creates a new `EventVersion` with the given version number.
    ///
    /// # Arguments
    ///
    /// * `version` - The version number for this event schema
    ///
    /// # Returns
    ///
    /// A new `EventVersion` instance
    pub const fn new(version: u16) -> Self {
        Self(version)
    }

    /// Returns the inner version number.
    ///
    /// # Returns
    ///
    /// The u16 version number.
    pub fn inner(&self) -> u16 {
        self.0
    }
}

impl HashDigest for EventVersion {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        state.update(self.0.to_le_bytes());
    }
}

/// Categorizes events by their originating subsystem.
///
/// Enables routing and filtering based on the source of the event (e.g., EVM vs GVM).
#[derive(
    Debug,
    Display,
    Copy,
    Clone,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    EnumString,
    IntoStaticStr,
    FromRepr,
    EnumDiscriminants,
    defmt::Format,
)]
#[strum_discriminants(name(EventTypeDiscriminant))]
#[repr(u8)]
#[borsh(use_discriminant = true)]
#[strum(serialize_all = "PascalCase")]
pub enum EventType {
    /// Events originating from the Gen Virtual Machine (GVM) user code.
    Gvm = 0,
    /// Events originating from the Gen System Service (GSS).
    Gss = 1,
    /// Events originating from the Gen Virtual Machine (GVM) Kernel.
    GvmKernel = 2,
    /// Events originating from other subsystems.
    Other = 3,
}

impl HashDigest for EventType {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        state.update([self.discriminant() as u8]);
    }
}

/// Latest event version constants.
pub const V1_EVENT_VERSION: EventVersion = EventVersion::new(1);
pub const LATEST_EVENT_VERSION: EventVersion = V1_EVENT_VERSION;

/// Maximum allowed size (in bytes) of a serialized V1 event payload inside an [`EventEnvelope`].
///
/// This is a defense-in-depth cap to prevent untrusted length-prefix values from causing
/// unbounded allocations during Borsh deserialization.
///
/// Keep this aligned with transport-level message size limits (e.g. gRPC / frame limits).
pub const MAX_EVENT_ENVELOPE_V1_SIZE_BYTES: usize = 4_194_304; // 4 MiB

/// Versioned envelope that carries serialized event bytes at boundaries (RPC/NATS).
///
/// Internally we keep events typed as [`V1Event<P>`]; this envelope is only used
/// when crossing process/network boundaries. The enum is versioned to allow
/// future formats without breaking existing consumers.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, EnumDiscriminants)]
#[strum_discriminants(name(EventEnvelopeDiscriminant), derive(FromRepr), repr(u16))]
pub enum EventEnvelope {
    V1(Bytes),
}

/// Errors that can occur when converting between `V1Event<P>` and `EventEnvelope`.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum EventEnvelopeConversionError {
    /// Encountered an unknown or unsupported envelope tag.
    #[error("unsupported event envelope tag: {tag}")]
    UnsupportedVersionTag { tag: u16 },
    /// Failed to serialize a typed event into bytes.
    #[error("failed to serialize V1 event: {message}")]
    BorshSerialize { message: String },
    /// Failed to deserialize envelope bytes into a typed event.
    #[error("failed to deserialize V1 event: {message}")]
    BorshDeserialize { message: String },
}

impl BorshSerialize for EventEnvelope {
    fn serialize<W: io::Write>(&self, writer: &mut W) -> Result<(), io::Error> {
        let variant_index: u16 = self.discriminant() as u16;
        writer.write_all(&variant_index.to_le_bytes())?;
        match self {
            EventEnvelope::V1(event_bytes) => {
                if event_bytes.len() > MAX_EVENT_ENVELOPE_V1_SIZE_BYTES {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "event envelope exceeds maximum allowed size",
                    ));
                }
                let len = u32::try_from(event_bytes.len()).map_err(|_| {
                    io::Error::new(
                        io::ErrorKind::InvalidData,
                        "event bytes length exceeds u32::MAX",
                    )
                })?;
                writer.write_all(&len.to_le_bytes())?;
                writer.write_all(event_bytes)?;
            }
        }
        Ok(())
    }
}

impl BorshDeserialize for EventEnvelope {
    fn deserialize_reader<R: io::Read>(reader: &mut R) -> Result<Self, io::Error> {
        let tag = <u16 as BorshDeserialize>::deserialize_reader(reader)?;
        match EventEnvelopeDiscriminant::from_repr(tag) {
            Some(EventEnvelopeDiscriminant::V1) => {
                let len_u32 = u32::deserialize_reader(reader)?;
                let len = usize::try_from(len_u32).map_err(|_| {
                    io::Error::new(io::ErrorKind::InvalidData, "event envelope length overflow")
                })?;
                if len > MAX_EVENT_ENVELOPE_V1_SIZE_BYTES {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "event envelope exceeds maximum allowed size",
                    ));
                }
                let mut buffer = vec![0u8; len];
                reader.read_exact(&mut buffer)?;
                Ok(EventEnvelope::V1(Bytes::from(buffer)))
            }
            _ => Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("Unexpected variant tag: {tag:?}"),
            )),
        }
    }
}

impl HashDigest for EventEnvelope {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        state.update((self.discriminant() as u16).to_le_bytes());
        match self {
            EventEnvelope::V1(bytes) => {
                //Adding length for extra security - if more fields are digested after this the boundary can be corrupted.
                let len_u128 = bytes.len() as u128;
                state.update(len_u128.to_le_bytes());
                state.update(bytes);
            }
        }
    }
}

impl<P: EventPayload> TryFrom<&V1Event<P>> for EventEnvelope {
    type Error = EventEnvelopeConversionError;

    fn try_from(event: &V1Event<P>) -> Result<Self, Self::Error> {
        let bytes = to_vec(event).map_err(|err| EventEnvelopeConversionError::BorshSerialize {
            message: err.to_string(),
        })?;

        if bytes.len() > MAX_EVENT_ENVELOPE_V1_SIZE_BYTES {
            return Err(EventEnvelopeConversionError::BorshSerialize {
                message: format!(
                    "serialized V1 event exceeds MAX_EVENT_ENVELOPE_V1_SIZE_BYTES ({} bytes > {} bytes)",
                    bytes.len(),
                    MAX_EVENT_ENVELOPE_V1_SIZE_BYTES
                ),
            });
        }

        Ok(EventEnvelope::V1(Bytes::from(bytes)))
    }
}

impl<P: EventPayload> TryFrom<EventEnvelope> for V1Event<P> {
    type Error = EventEnvelopeConversionError;

    fn try_from(value: EventEnvelope) -> Result<Self, Self::Error> {
        match value {
            EventEnvelope::V1(bytes) => {
                let event: V1Event<P> = from_slice(bytes.as_ref()).map_err(|err| {
                    EventEnvelopeConversionError::BorshDeserialize {
                        message: err.to_string(),
                    }
                })?;

                if event.event_type != event.payload.event_type() {
                    return Err(EventEnvelopeConversionError::BorshDeserialize {
                        message: format!(
                            "event_type mismatch: metadata says {:?}, but payload says {:?}",
                            event.event_type,
                            event.payload.event_type()
                        ),
                    });
                }

                if event.event_name != event.payload.name() {
                    return Err(EventEnvelopeConversionError::BorshDeserialize {
                        message: format!(
                            "event_name mismatch: metadata says {:?}, but payload says {:?}",
                            event.event_name,
                            event.payload.name()
                        ),
                    });
                }

                Ok(event)
            }
        }
    }
}

/// Typed V1 event (metadata + strongly typed payload).
///
/// Carries event metadata plus a payload that implements [`EventPayload`]. This
/// type is used internally; serialization to [`EventEnvelope`] happens only at
/// the boundary.
///
/// # Example
/// ```ignore
/// use gen_events::{EventPayload, EventType, V1Event};
/// use vm_primitives::OperationIndexInExecution;
/// use chrono::Utc;
///
/// #[derive(Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
/// struct MyPayload(String);
///
/// impl EventPayload for MyPayload {
///     fn name(&self) -> String { "MyPayload".to_string() }
///     fn event_type(&self) -> EventType { EventType::Gvm }
/// }
///
/// let typed: V1Event<MyPayload> =
///     MyPayload("data".into()).into_event(Utc::now(), OperationIndexInExecution::new(0));
/// // Later at the boundary: EventEnvelope::try_from(&typed_with_vpu_union)
/// ```
#[derive(Debug, Clone, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct V1Event<P: EventPayload> {
    event_type: EventType,
    #[borsh(
        serialize_with = "serialize_borsh_datetime_utc",
        deserialize_with = "deserialize_borsh_datetime_utc"
    )]
    timestamp: DateTime<Utc>,
    event_name: String,
    operation_index: OperationIndexInExecution,
    payload: P,
}

impl<P: EventPayload> V1Event<P> {
    pub fn event_type(&self) -> EventType {
        self.event_type
    }

    pub fn timestamp(&self) -> DateTime<Utc> {
        self.timestamp
    }

    pub fn event_name(&self) -> &str {
        &self.event_name
    }

    pub fn operation_index(&self) -> OperationIndexInExecution {
        self.operation_index
    }

    pub fn payload(&self) -> &P {
        &self.payload
    }

    /// Transforms the payload using the `Into` trait while preserving metadata.
    ///
    /// # Invariant
    ///
    /// The target payload type `Q` **must** report the same `event_type` and `name` as
    /// the original payload `P`. That is, `Q::event_type()` must equal `self.event_type`
    /// and `Q::name()` must equal `self.event_name`. Violating this invariant will cause
    /// validation failures during [`EventEnvelope`] conversion because the preserved
    /// metadata will not match what the new payload type reports.
    ///
    /// # Intended Use Case
    ///
    /// This method is designed for union wrapper types (e.g., `GenPayloadEnvelope`) that
    /// delegate their [`EventPayload::event_type`] and [`EventPayload::name`] implementations
    /// to the inner payload. In such cases, the `Into<Q>` conversion wraps the original
    /// payload without changing its logical identity, so the metadata remains valid.
    ///
    /// # Returns
    ///
    /// A new [`V1Event<Q>`] with the same metadata but a transformed payload.
    pub fn into_mapped_payload<Q: EventPayload>(self) -> V1Event<Q>
    where
        P: Into<Q>,
    {
        let V1Event {
            event_type,
            timestamp,
            event_name,
            operation_index,
            payload,
        } = self;

        V1Event {
            event_type,
            timestamp,
            event_name,
            operation_index,
            payload: payload.into(),
        }
    }

    /// Consumes this event and returns the payload.
    ///
    /// # Returns
    ///
    /// The owned payload of type `P`.
    pub fn into_payload(self) -> P {
        self.payload
    }
}

/// Minimal trait every event payload must implement.
///
/// Implementors provide the human-readable name and VM/subsystem event type,
/// enabling routing and hashing. The provided `into_event` helper attaches the
/// metadata to the payload to form a [`V1Event`].
///
/// # Type Parameters
///
/// * `Self` - The concrete payload type.
///
/// # Panics
///
/// Implementors must not panic; methods should be pure getters.
///
/// # Example
///
/// See [`V1Event`] docs for an end-to-end construction example.
pub trait EventPayload: BorshDeserialize + BorshSerialize + Debug + PartialEq + Eq {
    /// Returns the human-readable payload name.
    ///
    /// # Returns
    ///
    /// A `String` containing the name of the payload type.
    fn name(&self) -> String;

    /// Returns the VM/subsystem event type.
    ///
    /// # Returns
    ///
    /// An [`EventType`] indicating the source subsystem.
    fn event_type(&self) -> EventType;

    /// Wraps the payload with metadata into a [`V1Event`].
    ///
    /// # Arguments
    ///
    /// * `timestamp` - UTC time at emission.
    /// * `operation_index` - Operation index within activation.
    ///
    /// # Returns
    ///
    /// A fully-typed [`V1Event<Self>`] ready for internal use.
    fn into_event(
        self,
        timestamp: DateTime<Utc>,
        operation_index: OperationIndexInExecution,
    ) -> V1Event<Self>
    where
        Self: Sized,
    {
        V1Event {
            event_type: self.event_type(),
            timestamp,
            event_name: self.name(),
            operation_index,
            payload: self,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use borsh::{BorshDeserialize, BorshSerialize};
    use rstest::rstest;
    use sha2::Sha256;
    use std::io::Cursor;
    use std::str::FromStr;

    #[rstest]
    #[case(EventType::Gvm)]
    #[case(EventType::Gss)]
    #[case(EventType::GvmKernel)]
    fn event_type_label_round_trip(#[case] event_type: EventType) {
        let label: &'static str = event_type.into();
        let parsed = EventType::from_str(label).expect("label should parse");
        assert_eq!(parsed, event_type);
    }

    #[test]
    fn event_type_from_str_unknown() {
        let label = "UnknownVm";
        EventType::from_str(label).expect_err("label should be invalid");
    }

    #[derive(Debug, BorshSerialize, BorshDeserialize, PartialEq, Eq, Clone)]
    struct BasicEventPayload {
        value: String,
    }

    impl EventPayload for BasicEventPayload {
        fn name(&self) -> String {
            "BasicEvent".to_string()
        }

        fn event_type(&self) -> EventType {
            EventType::GvmKernel
        }
    }

    #[derive(Debug, BorshSerialize, BorshDeserialize, PartialEq, Eq, Clone)]
    struct AnotherEventPayload {
        flag: bool,
    }

    impl EventPayload for AnotherEventPayload {
        fn name(&self) -> String {
            "AnotherEvent".to_string()
        }

        fn event_type(&self) -> EventType {
            EventType::Gvm
        }
    }

    #[test]
    fn envelope_roundtrip() {
        let payload = BasicEventPayload {
            value: "roundtrip".to_string(),
        };
        let v1_event = payload.into_event(Utc::now(), OperationIndexInExecution::default());

        let envelope = EventEnvelope::try_from(&v1_event).expect("typed event should encode");

        let bytes: Vec<u8> = to_vec(&envelope).expect("serialize envelope");
        let decoded: EventEnvelope = from_slice(bytes.as_ref()).expect("deserialize envelope");

        let decoded_event: V1Event<BasicEventPayload> =
            V1Event::try_from(decoded).expect("typed event should decode");
        assert_eq!(v1_event, decoded_event);
    }

    #[test]
    fn envelope_try_from_roundtrip_generic() {
        let payload = BasicEventPayload {
            value: "generic-rt".to_string(),
        };
        let v1_event = payload.into_event(Utc::now(), OperationIndexInExecution::default());

        let envelope = EventEnvelope::try_from(&v1_event).expect("typed event should encode");
        let decoded = V1Event::<BasicEventPayload>::try_from(envelope)
            .expect("typed event should decode generically");

        assert_eq!(v1_event, decoded);
    }

    #[test]
    fn envelope_decode_with_wrong_payload_type_fails() {
        let payload = BasicEventPayload {
            value: "mismatch".to_string(),
        };
        let v1_event = payload.into_event(Utc::now(), OperationIndexInExecution::default());

        let envelope = EventEnvelope::try_from(&v1_event)
            .expect("typed event should encode for mismatch test");

        let err = V1Event::<AnotherEventPayload>::try_from(envelope).unwrap_err();
        match err {
            EventEnvelopeConversionError::BorshDeserialize { .. } => {}
            other => panic!("expected BorshDeserialize error, got {other:?}"),
        }
    }

    #[test]
    fn envelope_decode_with_mismatched_metadata_fails() {
        let payload = BasicEventPayload {
            value: "mismatch".to_string(),
        };

        // Create a valid event first
        let v1_event = payload.into_event(Utc::now(), OperationIndexInExecution::default());

        // Manually corrupt the metadata in the serialized bytes
        let mut bytes = to_vec(&v1_event).expect("serialize v1 event");

        // V1Event layout (Borsh):
        // event_type: u8 (offset 0)
        // timestamp: i64 (offset 1)
        // event_name: string (u32 len + bytes) (offset 9)

        // Change event_type from Evm (0) to Gvm (1)
        bytes[0] = EventType::Gvm as u8;

        let envelope = EventEnvelope::V1(Bytes::from(bytes));

        // This should fail now
        let err = V1Event::<BasicEventPayload>::try_from(envelope).unwrap_err();

        match err {
            EventEnvelopeConversionError::BorshDeserialize { message } => {
                assert!(message.contains("event_type mismatch"));
            }
            other => panic!("expected BorshDeserialize error with mismatch message, got {other:?}"),
        }
    }

    #[test]
    fn envelope_deserialize_rejects_oversized_payload() {
        let oversized_len =
            u32::try_from(MAX_EVENT_ENVELOPE_V1_SIZE_BYTES.saturating_add(1)).expect("fits u32");

        let mut bytes = Vec::new();
        bytes.extend_from_slice(&(EventEnvelopeDiscriminant::V1 as u16).to_le_bytes());
        bytes.extend_from_slice(&oversized_len.to_le_bytes());

        let mut cursor = Cursor::new(bytes);
        let err = EventEnvelope::deserialize_reader(&mut cursor).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
    }

    fn digest_bytes(value: &impl HashDigest) -> [u8; 32] {
        let mut hasher = Sha256::new();
        value.hash_digest(&mut hasher);
        hasher.finalize().into()
    }

    #[test]
    fn event_envelope_hash_digest_is_deterministic() {
        // Setup
        let timestamp =
            DateTime::from_timestamp(1735689600, 0).expect("Fixed timestamp should be valid");
        let payload = BasicEventPayload {
            value: "x".to_string(),
        };
        let event = payload.into_event(timestamp, OperationIndexInExecution::default());
        let envelope = EventEnvelope::V1(Bytes::from(to_vec(&event).expect("serialize v1 event")));

        let hash_1 = digest_bytes(&envelope);
        let hash_2 = digest_bytes(&envelope);

        // Verification
        assert_eq!(hash_1, hash_2, "HashDigest must be deterministic");
    }

    #[test]
    fn event_envelope_hash_digest_changes_when_payload_changes() {
        // Setup
        let timestamp =
            DateTime::from_timestamp(1735689600, 0).expect("Fixed timestamp should be valid");
        let event_1 = BasicEventPayload {
            value: "a".to_string(),
        }
        .into_event(timestamp, OperationIndexInExecution::default());
        let event_2 = BasicEventPayload {
            value: "b".to_string(),
        }
        .into_event(timestamp, OperationIndexInExecution::default());

        let env_1 = EventEnvelope::V1(Bytes::from(to_vec(&event_1).expect("serialize event_1")));
        let env_2 = EventEnvelope::V1(Bytes::from(to_vec(&event_2).expect("serialize event_2")));

        assert_ne!(digest_bytes(&env_1), digest_bytes(&env_2));
    }
}
