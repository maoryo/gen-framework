//! Error types for the client SDK.
use gen_rpc_client::types::ActivationInfo;
use gen_rpc_client::{GenJsonRpcError, RpcErrorData, rpc_error_data_from_error_object};
use jsonrpsee::core::client::Error as JsonRpseeError;
use thiserror::Error;
use tonic::{Code as GrpcCode, Status as GrpcStatus};

use crate::activation_result::ActivationResultError;
use crate::gen_signer::{EddsaSignerOpError, SignerError};

/// Result alias for SDK operations.
pub type Result<T, E = SdkError> = core::result::Result<T, E>;

/// Errors when validating contract reference types.
///
/// These errors occur when a `GvmComponentId` doesn't match the expected
/// contract instance or implementation parameters.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ContractRefError {
    /// The component ID doesn't match the expected contract instance.
    ///
    /// This occurs when the deployer entity or component index doesn't match
    /// the expected values for the contract reference type.
    #[error(
        "Instance mismatch: expected deployer {expected_deployer:?} index {expected_component_index}, \
         got deployer {actual_deployer:?} index {actual_component_index}"
    )]
    InstanceMismatch {
        expected_deployer: [u8; 32],
        expected_component_index: u32,
        actual_deployer: [u8; 32],
        actual_component_index: u32,
    },

    /// The component ID doesn't match the expected implementation code.
    ///
    /// This occurs when the pusher entity or push index doesn't match
    /// the expected values for the implementation reference type.
    #[error(
        "Implementation mismatch: expected pusher {expected_pusher:?} index {expected_push_index}, \
         got pusher {actual_pusher:?} index {actual_push_index}"
    )]
    ImplementationMismatch {
        expected_pusher: [u8; 32],
        expected_push_index: u32,
        actual_pusher: [u8; 32],
        actual_push_index: u32,
    },

    /// The component type index doesn't match the expected value.
    ///
    /// This occurs when the component_type_index in the GvmComponentId
    /// doesn't match the expected component type for a component-level reference.
    #[error("Component type mismatch: expected index {expected}, got {actual}")]
    ComponentTypeMismatch { expected: u32, actual: u32 },
}

/// Errors when validating self-reference types.
///
/// These errors occur when a `GvmComponentId` doesn't belong to the expected
/// contract instance or has the wrong component type index.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
#[expect(variant_size_differences)] // ContractMismatch needs 72 bytes for debugging info
pub enum SelfRefError {
    /// The component ID doesn't belong to the expected contract instance.
    ///
    /// This occurs when the deployer entity or component index doesn't match
    /// the provided contract.
    #[error(
        "Contract mismatch: expected deployer {expected_deployer:?} index {expected_component_index}, \
         got deployer {actual_deployer:?} index {actual_component_index}"
    )]
    ContractMismatch {
        expected_deployer: [u8; 32],
        expected_component_index: u32,
        actual_deployer: [u8; 32],
        actual_component_index: u32,
    },

    /// The component type index doesn't match the expected value.
    ///
    /// This occurs when the component_type_index in the GvmComponentId
    /// doesn't match the expected component type for the self-reference.
    #[error("Component type mismatch: expected index {expected}, got {actual}")]
    ComponentTypeMismatch { expected: u32, actual: u32 },
}

/// Transport-layer failures (client-side I/O, invalid configuration, etc.).
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum TransportError {
    /// Invalid or unsupported URL.
    #[error("invalid url: {message}")]
    InvalidUrl { message: String },

    /// Failed to build a JSON-RPC client or other transport backend.
    #[error("failed to construct transport backend: {message}")]
    BackendInitFailed { message: String },

    /// A request could not be sent (network error, TLS error, etc.).
    #[error("request failed: {message}")]
    RequestFailed { message: String },
    /// gRPC request failed with a transport-level status.
    #[error("gRPC request failed ({code}): {message}")]
    GrpcStatus { code: GrpcCode, message: String },

    /// A response body could not be read.
    #[error("failed to read response: {message}")]
    ResponseReadFailed { message: String },

    /// A generic transport error message (fallback).
    #[error("{message}")]
    Other { message: String },
}

/// Errors surfaced by the remote server (HTTP status failures, JSON-RPC error objects, etc.).
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ServerError {
    /// Non-success HTTP response.
    #[error("http error {status}: {body}")]
    HttpStatus { status: u16, body: String },

    /// JSON-RPC error object from the node.
    #[error("json-rpc error ({code}): {message}")]
    JsonRpc {
        code: i32,
        message: String,
        data: Option<RpcErrorData>,
    },
    /// gRPC status returned by the validator.
    #[error("gRPC status ({code}): {message}")]
    Grpc { code: GrpcCode, message: String },

    /// A generic server error message (fallback).
    #[error("{message}")]
    Other { message: String },
}

/// SDK polling/timeouts when waiting for activation info.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ActivationPollingError {
    /// Polling was configured with `max_attempts=0` (no attempts will be performed).
    #[error("activation polling max_attempts=0")]
    MaxAttemptsZero,

    /// Activation info did not become available within the configured attempts.
    #[error(
        "activation info not available after {max_attempts} attempt(s) for activation id {activation_id}"
    )]
    ActivationInfoNotAvailable {
        activation_id: String,
        max_attempts: usize,
    },

    /// Activation did not reach a terminal status within the configured attempts.
    #[error(
        "activation did not become terminal after {max_attempts} attempt(s) for activation id {activation_id}"
    )]
    ActivationNotTerminal {
        activation_id: String,
        max_attempts: usize,
    },
}

/// Errors surfaced by the trace polling API.
#[derive(Debug, Error, Clone)]
pub enum TracePollingError {
    #[error(transparent)]
    ActivationPolling(#[from] ActivationPollingError),

    /// The activation graph contains a cycle, which would otherwise lead to repeated traversal.
    #[error("activation graph contains a cycle involving activation id {activation_id}")]
    ActivationCycleDetected { activation_id: String },

    /// No root activation result found.
    #[error("no root activation result found")]
    NoRootActivationResult,

    /// No push result found.
    #[error("no push result found")]
    NoPushResult,

    /// Too many activation results found.
    #[error("too many activation results: expected {expected}, got {}", activations.len())]
    TooManyActivationResults {
        expected: usize,
        activations: Vec<ActivationInfo>,
    },
}

/// Top-level error type for the client SDK.
#[derive(Debug, Error)]
pub enum SdkError {
    /// Transport-layer error (network failures, timeouts, etc).
    #[error(transparent)]
    Transport(#[from] TransportError),
    /// SDK polling/timeouts while waiting for activation info.
    #[error(transparent)]
    ActivationPolling(#[from] ActivationPollingError),
    /// Errors surfaced by the trace polling API.
    #[error(transparent)]
    TracePolling(#[from] TracePollingError),
    /// Argument serialization failed.
    #[error("encode error: {0}")]
    Encode(String),
    /// Nonce incrementation overflowed.
    #[error("nonce overflow: {0}")]
    NonceOverflow(String),
    /// Response deserialization failed.
    #[error("decode error: {0}")]
    Decode(String),
    /// Error surfaced by the remote server.
    #[error(transparent)]
    Server(#[from] ServerError),
    /// Activation signing failed.
    #[error(transparent)]
    Signer(#[from] SignerError),
    /// EdDSA signer adapter (e.g. KMS / HSM / hardware wallet) failed.
    #[error("eddsa signer error: {0}")]
    EddsaSigner(#[source] Box<dyn std::error::Error + Send + Sync + 'static>),
    /// Activation result decoding/extraction error.
    #[error(transparent)]
    ActivationResult(#[from] ActivationResultError),
    /// A faucet request exceeded the per-request amount limit enforced by
    /// the client SDK.
    #[error("faucet amount {requested} exceeds per-request limit of {limit} subunits")]
    FaucetAmountExceedsLimit { requested: u128, limit: u128 },
}

impl<E> From<EddsaSignerOpError<E>> for SdkError
where
    E: std::error::Error + Send + Sync + 'static,
{
    fn from(err: EddsaSignerOpError<E>) -> Self {
        SdkError::EddsaSigner(Box::new(err))
    }
}

impl From<JsonRpseeError> for SdkError {
    fn from(err: JsonRpseeError) -> Self {
        match err {
            JsonRpseeError::Call(obj) => Self::Server(ServerError::JsonRpc {
                code: obj.code(),
                message: obj.to_string(),
                data: rpc_error_data_from_error_object(&obj),
            }),
            JsonRpseeError::Transport(e) => Self::Transport(TransportError::RequestFailed {
                message: e.to_string(),
            }),
            JsonRpseeError::RequestTimeout => Self::Transport(TransportError::RequestFailed {
                message: "request timeout".to_owned(),
            }),
            JsonRpseeError::ParseError(e) => Self::Decode(e.to_string()),
            JsonRpseeError::RestartNeeded(inner) => Self::Transport(TransportError::Other {
                message: inner.to_string(),
            }),
            other => Self::Transport(TransportError::Other {
                message: other.to_string(),
            }),
        }
    }
}

impl From<GenJsonRpcError> for SdkError {
    fn from(err: GenJsonRpcError) -> Self {
        match err {
            GenJsonRpcError::JsonRpcHttpClient(message) => {
                Self::Transport(TransportError::BackendInitFailed { message })
            }
            GenJsonRpcError::JsonRpcWsClient(message) => {
                Self::Transport(TransportError::BackendInitFailed { message })
            }
            GenJsonRpcError::GrpcClient(message) => {
                Self::Transport(TransportError::InvalidUrl { message })
            }
        }
    }
}

impl From<GrpcStatus> for SdkError {
    fn from(err: GrpcStatus) -> Self {
        match err.code() {
            GrpcCode::Unavailable | GrpcCode::DeadlineExceeded | GrpcCode::Cancelled => {
                Self::Transport(TransportError::GrpcStatus {
                    code: err.code(),
                    message: err.to_string(),
                })
            }
            _ => Self::Server(ServerError::Grpc {
                code: err.code(),
                message: err.to_string(),
            }),
        }
    }
}

impl From<Box<GrpcStatus>> for SdkError {
    fn from(err: Box<GrpcStatus>) -> Self {
        Self::from(*err)
    }
}
