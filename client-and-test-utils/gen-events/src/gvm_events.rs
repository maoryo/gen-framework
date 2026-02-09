//! GVM event payload type.
//!
//! Contains either a user contract event or a kernel event, used in
//! `EventType::Gvm` / `EventType::GvmKernel` events.

use borsh::{BorshDeserialize, BorshSerialize};
use digest::Digest;
use gen_digest::HashDigest;
use std::io::Write;
use vm_primitives::gvm::UserEvent;

use crate::kernel_events::KernelEvent;
use crate::{EventPayload, EventType};

/// A writer that forwards all writes to a Digest's update method.
/// This enables zero-allocation serialization directly into a hash.
struct DigestWriter<'a, D: Digest>(&'a mut D);

impl<D: Digest> Write for DigestWriter<'_, D> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.update(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// GVM event payload, containing either a user event or a kernel event.
///
/// - `UserEvent`: User contract events (`EventType::Gvm`, name from inner UserEvent)
/// - `KernelEvent`: Kernel events (`EventType::GvmKernel`, name from KernelEvent variant)
#[derive(Debug, BorshSerialize, BorshDeserialize, PartialEq, Eq, Clone)]
pub enum GvmEventPayload {
    /// User contract event containing structured event data.
    /// This variant produces `EventType::Gvm`.
    UserEvent(UserEvent),
    /// Kernel event containing execution results.
    /// This variant produces `EventType::GvmKernel`.
    KernelEvent(KernelEvent),
}

impl GvmEventPayload {
    /// Returns the event type for this data.
    pub fn event_type(&self) -> EventType {
        match self {
            Self::UserEvent(_) => EventType::Gvm,
            Self::KernelEvent(_) => EventType::GvmKernel,
        }
    }

    /// Returns the event name for this data.
    ///
    /// For `UserEvent`, returns the inner event's name prefixed with `"UserEvent::"`.
    /// For `KernelEvent`, returns the inner enum's variant name (e.g., `"AsyncEntrypointCallResult"`).
    pub fn event_name(&self) -> String {
        match self {
            Self::UserEvent(user_event) => format!("UserEvent::{}", user_event.name()),
            Self::KernelEvent(kernel_event) => kernel_event.event_name().to_string(),
        }
    }
}

impl EventPayload for GvmEventPayload {
    fn event_type(&self) -> EventType {
        self.event_type()
    }

    fn name(&self) -> String {
        self.event_name()
    }
}

impl HashDigest for GvmEventPayload {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        // Serialize directly into the digest without allocation
        drop(borsh::to_writer(DigestWriter(state), self));
    }
}
