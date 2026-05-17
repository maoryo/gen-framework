use jsonrpsee::core::client::Error as JsonRpseeClientError;
use jsonrpsee::types::error::CALL_EXECUTION_FAILED_CODE;
use jsonrpsee::types::{ErrorObject, ErrorObjectOwned};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// JSON-RPC server error code used when a requested resource is not found.
/// It currently shares `CALL_EXECUTION_FAILED_CODE`, but remains separate for future divergence.
pub const NOT_FOUND_CODE: i32 = CALL_EXECUTION_FAILED_CODE;

/// Structured JSON-RPC error payload for Gen-specific error classification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RpcErrorData {
    kind: RpcErrorKind,
    resource: Option<RpcErrorResource>,
}

impl RpcErrorData {
    /// Creates a new structured RPC error payload.
    pub fn new(kind: RpcErrorKind, resource: Option<RpcErrorResource>) -> Self {
        Self { kind, resource }
    }

    /// Returns a structured marker for activation lookup failures.
    pub fn activation_not_found() -> Self {
        Self::new(RpcErrorKind::NotFound, Some(RpcErrorResource::Activation))
    }

    /// Returns the error kind.
    pub fn kind(&self) -> RpcErrorKind {
        self.kind
    }

    /// Returns the optional resource category.
    pub fn resource(&self) -> Option<RpcErrorResource> {
        self.resource
    }

    /// Returns `true` when this payload identifies an activation-not-found condition.
    pub fn is_activation_not_found(&self) -> bool {
        self.kind == RpcErrorKind::NotFound && self.resource == Some(RpcErrorResource::Activation)
    }
}

/// High-level category for structured RPC errors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RpcErrorKind {
    /// The requested resource does not exist.
    NotFound,
    /// The server failed while processing the request.
    Internal,
    /// The server is temporarily overloaded.
    Busy,
    /// The method exists but the backend path is not implemented.
    NotImplemented,
}

/// Optional resource tag attached to structured RPC errors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RpcErrorResource {
    /// Activation-related error.
    Activation,
    /// Entity-related error.
    Entity,
    /// Component-related error.
    Component,
    /// Contract-related error.
    Contract,
    /// Trace-related error.
    Trace,
}

/// Parses structured Gen RPC error data from a JSON-RPC error object.
pub fn rpc_error_data_from_error_object(error: &ErrorObject<'_>) -> Option<RpcErrorData> {
    let data = error.data()?;
    serde_json::from_str(data.get()).ok()
}

/// Returns `true` when a raw `jsonrpsee` client error identifies an activation-not-found result.
pub fn is_activation_not_found_error(error: &JsonRpseeClientError) -> bool {
    matches!(
        error,
        JsonRpseeClientError::Call(call_error)
            if rpc_error_data_from_error_object(call_error)
                .is_some_and(|data| data.is_activation_not_found())
    )
}

/// Creates a JSON-RPC error object representing activation-not-found.
pub fn activation_not_found_error_object(message: impl Into<String>) -> ErrorObjectOwned {
    ErrorObjectOwned::owned(
        NOT_FOUND_CODE,
        message.into(),
        Some(RpcErrorData::activation_not_found()),
    )
}

/// Error type for JSON-RPC client operations.
#[derive(Debug, Error)]
pub enum GenJsonRpcError {
    #[error("json-rpc client (http transport): {0}")]
    JsonRpcHttpClient(String),
    #[error("json-rpc client (websocket transport): {0}")]
    JsonRpcWsClient(String),
    #[error("grpc client error: {0}")]
    GrpcClient(String),
}

/// Client-side error raised when decoding a protobuf response into domain types.
///
/// This is distinct from `tonic::Status` which represents server/transport errors.
/// `ProtoDecodeError` captures problems that occur *after* a successful gRPC call
/// when the response payload is malformed or violates expected invariants.
#[derive(Debug, Error)]
pub enum ProtoDecodeError {
    /// A required protobuf field was `None`.
    #[error("missing required field `{field}` in gRPC response")]
    MissingField {
        /// Name of the absent field.
        field: &'static str,
    },
    /// A byte array field had the wrong length.
    #[error("invalid `{field}` bytes from server: expected {expected_len} bytes")]
    InvalidFixedLenBytes {
        /// Name of the field.
        field: &'static str,
        /// Expected byte length.
        expected_len: usize,
    },
    /// Catch-all for data that cannot be decoded (JSON, Borsh, enum variants, etc.).
    #[error("{0}")]
    InvalidData(String),
}

impl From<ProtoDecodeError> for Box<tonic::Status> {
    fn from(err: ProtoDecodeError) -> Self {
        Box::new(tonic::Status::internal(err.to_string()))
    }
}

pub use rpc_types::Base64ValidationError;
