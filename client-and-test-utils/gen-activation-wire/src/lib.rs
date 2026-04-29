//! Shared canonical `operations_payload` wire types and framing codecs.
//!
//! This crate stays execution-backend-free on purpose. It owns only the
//! client-buildable wire operation structs plus the canonical payload framing
//! bytes used by canonical activations.

mod codec;
mod wire;

pub use codec::{
    GvmWirePayloadError, WireOperationsPayloadCodecError, decode_external_operations_payload,
    decode_gvm_external_operations_payload, decode_gvm_read_only_operations_payload,
    decode_read_only_operations_payload, encode_gvm_external_operations_payload,
    encode_gvm_read_only_operations_payload, encode_operations_payload,
};
pub use wire::{
    GenWireExternalOperation, GenWireReadOnlyOperation, GvmExternal, GvmWireExternalOperation,
    GvmWireReadOnlyOperation, SerializedOperation,
};
