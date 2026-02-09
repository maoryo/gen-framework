//! RPC wire types for send_activation and view.
//!
//! Shared payload types used by the client (client-sdk) to build requests and
//! by the server (gen-rpc-common) to deserialize and convert to backend activations.
//! Single source of truth for the wire format; no dependency on execution backend types.

use bon::Builder;
use borsh::{BorshDeserialize, BorshSerialize};
use ecalls::types::ComponentCall;
use vm_primitives::{BlockIndex, EntityId, EntityNonce};

/// Payload for `send_activation`: component call plus sender, nonce, and max block.
///
/// Borsh layout is the wire format for the RPC; the server deserializes this
/// and converts to a backend activation.
#[derive(Clone, Debug, BorshSerialize, BorshDeserialize, Builder)]
pub struct ExternalActivation {
    /// The component call (target, call_data, optional metadata).
    pub component_call: ComponentCall,
    /// Entity ID of the sender (used as gas payer and signer).
    pub sender_entity_id: EntityId,
    /// Sender's nonce for this activation.
    pub nonce: EntityNonce,
    /// Maximum block index at which this activation is valid.
    pub max_block: BlockIndex,
}

/// Payload for `view`: component call plus sender (gas payer).
///
/// Borsh layout is the wire format for the RPC; the server deserializes this
/// and converts to a read-only activation.
#[derive(Clone, Debug, BorshSerialize, BorshDeserialize)]
pub struct ReadOnlyActivation {
    /// The component call (target, call_data, optional metadata).
    pub component_call: ComponentCall,
    /// Entity ID of the caller (used as gas payer).
    pub sender_entity_id: EntityId,
}

impl ReadOnlyActivation {
    /// Creates a view payload from a component call and sender entity ID.
    pub fn new(component_call: ComponentCall, sender_entity_id: EntityId) -> Self {
        Self {
            component_call,
            sender_entity_id,
        }
    }
}
