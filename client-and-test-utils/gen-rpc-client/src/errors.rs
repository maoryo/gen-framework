use thiserror::Error;

/// Error type for JSON-RPC client operations.
#[derive(Debug, Error)]
pub enum GenJsonRpcError {
    #[error("http client error: {0}")]
    HttpClient(String),
    #[error("ws client error: {0}")]
    WsClient(String),
}

pub use rpc_types::Base64ValidationError;
