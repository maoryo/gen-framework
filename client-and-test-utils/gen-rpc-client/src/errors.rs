use thiserror::Error;

/// Error type for JSON-RPC client operations.
#[derive(Debug, Error)]
pub enum GenJsonRpcError {
    #[error("http client error: {0}")]
    HttpClient(String),
    #[error("ws client error: {0}")]
    WsClient(String),
}

/// Error type for hex ID validation.
#[derive(Debug, Error, Clone, PartialEq, Eq, defmt::Format)]
pub enum HexValidationError {
    #[error("must start with 0x and contain hex digits")]
    MustStartWith0x,
    #[error("length mismatch: expected {expected}, got {actual}")]
    LengthMismatch { expected: usize, actual: usize },
    #[error("hex length must be even")]
    HexLengthMustBeEven,
    #[error("must contain only hex digits after 0x")]
    MustContainOnlyHexDigits,
}

/// Error type for base64 validation.
#[derive(Debug, Error, Clone, PartialEq, Eq, defmt::Format)]
pub enum Base64ValidationError {
    #[error("base64 value cannot be empty")]
    Empty,
    #[error("invalid base64 value: {0}")]
    InvalidFormat(String),
}
