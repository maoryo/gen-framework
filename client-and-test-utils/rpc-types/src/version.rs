//! Shared version constants and request/response types for the JSON-RPC API.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Developer-owned version of the Gen JSON-RPC protocol.
///
/// Bump this when the externally visible RPC contract changes in a way that
/// clients should explicitly recognize.
pub const RPC_PROTOCOL_VERSION: &str = "0.1.0";

/// HTTP header used by RPC clients to advertise the protocol version they speak.
pub const RPC_PROTOCOL_VERSION_HEADER_NAME: &str = "x-gen-protocol-version";

/// Request for the GetVersion RPC.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GetVersionRequest {}

impl GetVersionRequest {
    /// Creates a new GetVersion request.
    pub fn new() -> Self {
        Self::default()
    }
}

/// Response payload returned by the GetVersion RPC.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GetVersionResponse {
    release_version: String,
    rpc_protocol_version: String,
}

impl GetVersionResponse {
    /// Creates a new version response.
    pub fn new(release_version: String, rpc_protocol_version: String) -> Self {
        Self {
            release_version,
            rpc_protocol_version,
        }
    }

    /// Returns the release version baked into the running artifact.
    pub fn release_version(&self) -> &str {
        &self.release_version
    }

    /// Returns the developer-owned RPC protocol version.
    pub fn rpc_protocol_version(&self) -> &str {
        &self.rpc_protocol_version
    }
}
