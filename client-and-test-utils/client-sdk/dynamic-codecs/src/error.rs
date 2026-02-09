use gen_contract_metadata::abi::abi_v1::AbiEncoding;
use thiserror::Error;

use crate::codecs::borsh::BorshError;

/// Errors that can occur during dynamic encoding/decoding.
#[derive(Debug, Error)]
pub enum DynamicCodecError {
    /// Method not found in ABI
    #[error("Method '{0}' not found in ABI")]
    MethodNotFound(String),

    /// Event type not found in ABI events array
    #[error("Event type '{0}' not found in ABI events")]
    EventNotFound(String),

    /// Type not found in ABI types array
    #[error("Type '{0}' not found in ABI types")]
    TypeNotFound(String),

    /// Wrong number of arguments provided
    #[error("Method '{method}' expects {expected} arguments, got {actual}")]
    ArgumentCountMismatch {
        method: String,
        expected: usize,
        actual: usize,
    },

    /// JSON value doesn't match expected ABI type
    #[error("Type mismatch for '{context}': expected {expected}, got {actual}")]
    TypeMismatch {
        context: String,
        expected: String,
        actual: String,
    },

    /// JSON parsing/conversion error
    #[error("JSON error for '{context}': {message}")]
    JsonError { context: String, message: String },

    /// Error surfaced from a specific codec implementation.
    #[error("{encoding:?} codec error: {source}")]
    Codec {
        encoding: AbiEncoding,
        #[source]
        source: Box<dyn std::error::Error + Send + Sync>,
    },

    /// Array length mismatch
    #[error("Array length mismatch for '{context}': expected {expected}, got {actual}")]
    ArrayLengthMismatch {
        context: String,
        expected: u32,
        actual: usize,
    },

    /// Invalid enum variant
    #[error("Invalid enum variant '{variant}' for type '{type_name}'. Valid variants: {valid:?}")]
    InvalidEnumVariant {
        type_name: String,
        variant: String,
        valid: Vec<String>,
    },

    /// Enum variant index out of range
    #[error("Enum variant index {index} out of range for type '{type_name}' (max: {max})")]
    EnumVariantIndexOutOfRange {
        type_name: String,
        index: usize,
        max: usize,
    },

    /// Integer overflow during conversion
    #[error("Integer overflow converting '{value}' to {target_type}")]
    IntegerOverflow { value: String, target_type: String },

    /// Unexpected end of input during decoding
    #[error("Unexpected end of input while decoding {context}")]
    UnexpectedEndOfInput { context: String },

    /// Unknown system/imported type
    #[error("Unknown imported type: {path}")]
    UnknownImportedType { path: String },

    /// Unresolved embedded type (Named or Imported type where an embedded type was expected)
    #[error(
        "Unresolved type '{type_ref}' at '{context}'. Named and Imported types must be resolved by TypeResolver before processing embedded types."
    )]
    UnresolvedEmbeddedType { type_ref: String, context: String },

    /// Trailing bytes after decoding
    #[error(
        "Trailing bytes after decoding: expected to consume all {total} bytes, but {remaining} bytes remain unconsumed"
    )]
    TrailingBytes { total: usize, remaining: usize },

    /// Vector length exceeds maximum allowed
    #[error("Vector length {requested} exceeds maximum {max} at '{context}'")]
    VectorTooLarge {
        context: String,
        requested: u32,
        max: u32,
    },

    /// Recursion depth exceeds maximum allowed
    #[error("Recursion depth {depth} exceeds maximum {max} at '{context}'")]
    RecursionDepthExceeded {
        context: String,
        depth: u32,
        max: u32,
    },

    /// String length exceeds maximum allowed
    #[error("String length {length} exceeds maximum {max} at '{context}'")]
    StringTooLong {
        context: String,
        length: u32,
        max: u32,
    },

    /// ABI encoding is not supported by this crate
    #[error("Unsupported ABI encoding: {encoding:?}")]
    UnsupportedEncoding { encoding: AbiEncoding },
}

/// Result type alias for dynamic codec operations
pub type Result<T> = std::result::Result<T, DynamicCodecError>;

impl From<BorshError> for DynamicCodecError {
    fn from(err: BorshError) -> Self {
        DynamicCodecError::Codec {
            encoding: AbiEncoding::Borsh,
            source: Box::new(err),
        }
    }
}
