//! Types for the SubmitActivation RPC.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::Base64Bytes;

/// Request for the SubmitActivation RPC.
///
/// Contains the signed activation payload encoded as base64.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SubmitActivationRequest {
    payload: Base64Bytes,
}

impl SubmitActivationRequest {
    /// Creates a new SubmitActivation request.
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
