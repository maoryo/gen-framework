//! Types for the View RPC.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::Base64Bytes;

/// Request for the View RPC.
///
/// Contains the read-only activation payload encoded as base64.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ViewRequest {
    payload: Base64Bytes,
}

impl ViewRequest {
    /// Creates a new View request.
    pub fn new(payload: Base64Bytes) -> Self {
        Self { payload }
    }

    pub fn payload(&self) -> &Base64Bytes {
        &self.payload
    }

    pub fn into_payload(self) -> Base64Bytes {
        self.payload
    }
}
