use thiserror::Error;

/// Errors produced by the Borsh codec implementation.
#[derive(Debug, Error)]
pub enum BorshError {
    /// Encoding failed while serializing values to Borsh bytes.
    #[error("encode error: {0}")]
    Encode(String),

    /// Decoding failed while parsing Borsh bytes into dynamic values.
    #[error("decode error: {0}")]
    Decode(String),
}
