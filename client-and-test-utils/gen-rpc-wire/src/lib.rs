//! RPC wire types for send_activation and view.
//!
//! Shared payload types used by the client (client-sdk) to build requests and
//! by the server (gen-rpc-common) to deserialize and convert to backend activations.
//! Single source of truth for the wire format; no dependency on execution backend types.

use bon::Builder;
use borsh::{BorshDeserialize, BorshSerialize};
use ecalls::types::ComponentCall;
use vm_primitives::{BlockIndex, EddsaSignature, EntityId, EntityIdSigner};

pub const EXTERNAL_ACTIVATION_VERSION: u8 = 1;
pub const EXTERNAL_ACTIVATION_CHAIN_ID_FOR_TESTS: u32 = 1;
pub const EXTERNAL_ACTIVATION_PAYLOAD_ENCODING_VERSION: u8 = 1;

/// Payload for `send_activation`: canonical external activation payload fields.
///
/// Borsh layout is the wire format for the RPC; the server deserializes this
/// and converts to a backend activation.
#[derive(Clone, Debug, BorshSerialize, BorshDeserialize, Builder)]
pub struct ExternalActivation {
    /// The component call (target, call_data, optional metadata).
    pub component_call: ComponentCall,
    /// Optional activation target. If absent, signer is used as target.
    pub to: Option<EntityId>,
    /// Entity ID of the signer.
    pub signer: EntityIdSigner,
    /// Signature over the canonical external activation payload.
    pub signature: EddsaSignature,
    /// Activation format version.
    pub version: u8,
    /// Network chain id.
    pub chain_id: u32,
    /// Maximum block index at which this activation is valid.
    pub valid_until_block: BlockIndex,
    /// Payload list encoding version for canonical hashing.
    pub payload_encoding_version: u8,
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
