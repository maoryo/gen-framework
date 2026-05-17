use gen_contract_metadata::abi::abi_v1::{AbiContract, AbiEncoding};
use serde_json::Value as JsonValue;

use crate::config::{DecodeConfig, EncodeConfig};
use crate::error::Result;
use crate::value::DynamicValue;

/// A codec for encoding method arguments and decoding method results based on contract ABI metadata.
///
/// Implementors handle a specific [`AbiEncoding`] (e.g., Borsh) and provide the serialization
/// logic to convert between JSON values and binary wire format.
pub trait Codec {
    /// Returns the ABI encoding this codec handles.
    ///
    /// # Returns
    ///
    /// The [`AbiEncoding`] variant (e.g., `AbiEncoding::Borsh`) supported by this codec.
    ///
    /// # Panics
    ///
    /// This method never panics.
    fn encoding(&self) -> AbiEncoding;

    /// Encodes method arguments into the codec's binary format.
    ///
    /// Looks up the method in the ABI, validates argument count and types, then serializes
    /// each JSON argument according to the method's parameter types.
    ///
    /// # Arguments
    ///
    /// * `abi` - The contract ABI containing method and type definitions.
    /// * `method_name` - Name of the method whose arguments are being encoded.
    /// * `args` - JSON values representing the method arguments in order.
    /// * `config` - Encoding configuration (e.g., recursion limits).
    ///
    /// # Returns
    ///
    /// The encoded arguments as a byte vector suitable for contract invocation.
    ///
    /// # Errors
    ///
    /// * [`DynamicCodecError::MethodNotFound`] - Method does not exist in the ABI.
    /// * [`DynamicCodecError::ArgumentCountMismatch`] - Wrong number of arguments provided.
    /// * [`DynamicCodecError::TypeNotFound`] - A referenced type is missing from the ABI.
    /// * [`DynamicCodecError::TypeMismatch`] - JSON value type doesn't match expected ABI type.
    /// * [`DynamicCodecError::JsonError`] - JSON parsing or conversion failure.
    /// * [`DynamicCodecError::IntegerOverflow`] - Numeric value exceeds target type bounds.
    /// * [`DynamicCodecError::InvalidEnumVariant`] - Unknown enum variant name.
    /// * [`DynamicCodecError::ArrayLengthMismatch`] - Fixed-size array has wrong length.
    /// * [`DynamicCodecError::RecursionDepthExceeded`] - Nested types exceed configured depth.
    /// * [`DynamicCodecError::Codec`] - Underlying codec serialization error.
    ///
    /// # Panics
    ///
    /// This method never panics.
    fn encode_args(
        &self,
        abi: &AbiContract,
        method_name: &str,
        args: &[JsonValue],
        config: &EncodeConfig,
    ) -> Result<Vec<u8>>;

    /// Decodes method arguments from the codec's binary format.
    ///
    /// Looks up the method in the ABI, then deserializes the bytes according to the
    /// method's parameter types into a [`DynamicValue`].
    ///
    /// # Arguments
    ///
    /// * `abi` - The contract ABI containing method and type definitions.
    /// * `method_name` - Name of the method whose arguments are being decoded.
    /// * `bytes` - The binary-encoded method arguments.
    /// * `config` - Decoding configuration (e.g., size and recursion limits).
    ///
    /// # Returns
    ///
    /// A [`DynamicValue`] representing the decoded arguments, preserving the structure
    /// defined by the method's parameters in the ABI.
    ///
    /// # Errors
    ///
    /// * [`DynamicCodecError::MethodNotFound`] - Method does not exist in the ABI.
    /// * [`DynamicCodecError::TypeNotFound`] - A referenced type is missing from the ABI.
    /// * [`DynamicCodecError::UnexpectedEndOfInput`] - Bytes ended before decoding completed.
    /// * [`DynamicCodecError::TrailingBytes`] - Extra bytes remain after decoding.
    /// * [`DynamicCodecError::EnumVariantIndexOutOfRange`] - Decoded variant index is invalid.
    /// * [`DynamicCodecError::VectorTooLarge`] - Decoded vector exceeds configured limit.
    /// * [`DynamicCodecError::StringTooLong`] - Decoded string exceeds configured limit.
    /// * [`DynamicCodecError::RecursionDepthExceeded`] - Nested types exceed configured depth.
    /// * [`DynamicCodecError::Codec`] - Underlying codec deserialization error.
    ///
    /// # Panics
    ///
    /// This method never panics.
    fn decode_args(
        &self,
        abi: &AbiContract,
        method_name: &str,
        bytes: &[u8],
        config: &DecodeConfig,
    ) -> Result<DynamicValue>;

    /// Decodes method result from the codec's binary format.
    ///
    /// Looks up the method in the ABI, then deserializes the bytes according to the
    /// method's return type into a [`DynamicValue`].
    ///
    /// # Arguments
    ///
    /// * `abi` - The contract ABI containing method and type definitions.
    /// * `method_name` - Name of the method whose result is being decoded.
    /// * `bytes` - The binary data returned from contract execution.
    /// * `config` - Decoding configuration (e.g., size and recursion limits).
    ///
    /// # Returns
    ///
    /// A [`DynamicValue`] representing the decoded result, preserving the structure
    /// defined by the method's return type in the ABI.
    ///
    /// # Errors
    ///
    /// * [`DynamicCodecError::MethodNotFound`] - Method does not exist in the ABI.
    /// * [`DynamicCodecError::TypeNotFound`] - A referenced type is missing from the ABI.
    /// * [`DynamicCodecError::UnexpectedEndOfInput`] - Bytes ended before decoding completed.
    /// * [`DynamicCodecError::TrailingBytes`] - Extra bytes remain after decoding.
    /// * [`DynamicCodecError::EnumVariantIndexOutOfRange`] - Decoded variant index is invalid.
    /// * [`DynamicCodecError::VectorTooLarge`] - Decoded vector exceeds configured limit.
    /// * [`DynamicCodecError::StringTooLong`] - Decoded string exceeds configured limit.
    /// * [`DynamicCodecError::RecursionDepthExceeded`] - Nested types exceed configured depth.
    /// * [`DynamicCodecError::Codec`] - Underlying codec deserialization error.
    ///
    /// # Panics
    ///
    /// This method never panics.
    fn decode_result(
        &self,
        abi: &AbiContract,
        method_name: &str,
        bytes: &[u8],
        config: &DecodeConfig,
    ) -> Result<DynamicValue>;

    /// Decodes event payload from the codec's binary format.
    ///
    /// Looks up the event type in the ABI's `events` field, then deserializes the bytes
    /// according to the event's type definition into a [`DynamicValue`].
    ///
    /// # Arguments
    ///
    /// * `abi` - The contract ABI containing event type definitions in the `events` field.
    /// * `event_name` - Name of the event type being decoded.
    /// * `bytes` - The binary data from the event payload.
    /// * `config` - Decoding configuration (e.g., size and recursion limits).
    ///
    /// # Returns
    ///
    /// A [`DynamicValue`] representing the decoded event data, preserving the structure
    /// defined by the event type in the ABI.
    ///
    /// # Errors
    ///
    /// * [`DynamicCodecError::EventNotFound`] - Event type does not exist in the ABI.
    /// * [`DynamicCodecError::TypeNotFound`] - A referenced type is missing from the ABI.
    /// * [`DynamicCodecError::UnexpectedEndOfInput`] - Bytes ended before decoding completed.
    /// * [`DynamicCodecError::TrailingBytes`] - Extra bytes remain after decoding.
    /// * [`DynamicCodecError::VectorTooLarge`] - Decoded vector exceeds configured limit.
    /// * [`DynamicCodecError::StringTooLong`] - Decoded string exceeds configured limit.
    /// * [`DynamicCodecError::RecursionDepthExceeded`] - Nested types exceed configured depth.
    /// * [`DynamicCodecError::Codec`] - Underlying codec deserialization error.
    ///
    /// # Panics
    ///
    /// This method never panics.
    fn decode_event(
        &self,
        abi: &AbiContract,
        event_name: &str,
        bytes: &[u8],
        config: &DecodeConfig,
    ) -> Result<DynamicValue>;
}
