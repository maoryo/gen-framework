use thiserror::Error;

use crate::SerializedOperation;

pub(crate) const OPERATION_COUNT_LEN_IN_BYTES: usize = size_of::<u8>();
pub(crate) const OPERATION_LENGTH_LEN_IN_BYTES: usize = size_of::<u32>();

/// Errors returned while encoding or decoding canonical `operations_payload`
/// bytes.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Error)]
pub enum WireOperationsPayloadCodecError {
    /// The caller tried to encode more operations than the canonical `u8`
    /// framing supports.
    #[error("operation count {operation_count} exceeds canonical u8 framing limit")]
    OperationCountTooLarge {
        /// Number of operations the caller attempted to encode.
        operation_count: usize,
    },
    /// A single encoded operation exceeded the canonical `u32` length prefix.
    #[error(
        "operation at index {operation_index} has encoded length {length_in_bytes} that exceeds canonical u32 framing limit"
    )]
    OperationLengthTooLarge {
        /// Zero-based index of the failing operation in the payload.
        operation_index: usize,
        /// Encoded operation length in bytes.
        length_in_bytes: usize,
    },
    /// The current platform cannot represent a decoded `u32` length as `usize`.
    #[error(
        "operation at index {operation_index} has encoded length {length_in_bytes} that does not fit in usize"
    )]
    OperationLengthTooLargeForUsize {
        /// Zero-based index of the failing operation in the payload.
        operation_index: usize,
        /// Encoded operation length as read from the canonical `u32` prefix.
        length_in_bytes: u32,
    },
    /// Serialization of one opaque operation failed during payload encoding.
    #[error("failed to serialize operation at index {operation_index}: {error}")]
    OperationSerializationFailed {
        /// Zero-based index of the failing operation in the payload.
        operation_index: usize,
        /// Serialization error message.
        error: String,
    },
    /// The payload ended before the codec could read the requested framed data.
    #[error(
        "payload ended early while reading {context}: needed {needed_in_bytes} bytes but only {remaining_in_bytes} remain"
    )]
    UnexpectedEnd {
        /// Logical payload section that could not be fully read.
        context: &'static str,
        /// Byte count the codec needed to continue reading.
        needed_in_bytes: usize,
        /// Remaining bytes available at the failure point.
        remaining_in_bytes: usize,
    },
    /// Deserialization of one opaque operation failed during payload decoding.
    #[error("failed to decode {scope} operation at index {operation_index}: {error}")]
    OperationDecodeFailed {
        /// Human-readable scope label for the failing operation family.
        scope: &'static str,
        /// Zero-based index of the failing operation in the payload.
        operation_index: usize,
        /// Deserialization error message.
        error: String,
    },
    /// The payload contained extra bytes after the framed operation list.
    #[error("payload contains {trailing_byte_count} trailing bytes after framed operations")]
    TrailingBytes {
        /// Number of extra bytes left over after decoding the framed payload.
        trailing_byte_count: usize,
    },
}

/// Encodes opaque external-scope operations into canonical `operations_payload`
/// bytes.
///
/// The canonical framing is:
/// - `u8` operation count
/// - for each operation: `u32` little-endian operation length
/// - for each operation: Borsh-encoded operation bytes
///
/// # Arguments
///
/// * `operations` - Opaque operations to encode
///
/// # Returns
///
/// Returns canonical framed payload bytes.
///
/// # Errors
///
/// Returns [`WireOperationsPayloadCodecError`] if the operation count exceeds
/// the canonical `u8` limit, an encoded operation exceeds the canonical `u32`
/// length prefix, or an operation fails to serialize.
pub fn encode_external_operations_payload(
    operations: &[SerializedOperation],
) -> Result<Vec<u8>, WireOperationsPayloadCodecError> {
    encode_operations_payload(operations)
}

/// Decodes canonical `operations_payload` bytes into opaque external-scope
/// operations.
///
/// # Arguments
///
/// * `operations_payload` - Canonical framed payload bytes
///
/// # Returns
///
/// Returns decoded opaque operations.
///
/// # Errors
///
/// Returns [`WireOperationsPayloadCodecError`] if framing is malformed,
/// operation bytes are truncated, trailing bytes remain after decoding, or an
/// operation fails to deserialize.
pub fn decode_external_operations_payload(
    operations_payload: &[u8],
) -> Result<Vec<SerializedOperation>, WireOperationsPayloadCodecError> {
    decode_operations_payload(operations_payload, "external")
}

/// Encodes opaque read-only-scope operations into canonical
/// `operations_payload` bytes.
///
/// The framing matches [`encode_external_operations_payload`].
///
/// # Arguments
///
/// * `operations` - Opaque operations to encode
///
/// # Returns
///
/// Returns canonical framed payload bytes.
///
/// # Errors
///
/// Returns [`WireOperationsPayloadCodecError`] if the operation count exceeds
/// the canonical `u8` limit, an encoded operation exceeds the canonical `u32`
/// length prefix, or an operation fails to serialize.
pub fn encode_read_only_operations_payload(
    operations: &[SerializedOperation],
) -> Result<Vec<u8>, WireOperationsPayloadCodecError> {
    encode_operations_payload(operations)
}

/// Decodes canonical `operations_payload` bytes into opaque read-only-scope
/// operations.
///
/// # Arguments
///
/// * `operations_payload` - Canonical framed payload bytes
///
/// # Returns
///
/// Returns decoded opaque operations.
///
/// # Errors
///
/// Returns [`WireOperationsPayloadCodecError`] if framing is malformed,
/// operation bytes are truncated, trailing bytes remain after decoding, or an
/// operation fails to deserialize.
pub fn decode_read_only_operations_payload(
    operations_payload: &[u8],
) -> Result<Vec<SerializedOperation>, WireOperationsPayloadCodecError> {
    decode_operations_payload(operations_payload, "read-only")
}

fn encode_operations_payload(
    operations: &[SerializedOperation],
) -> Result<Vec<u8>, WireOperationsPayloadCodecError> {
    let operation_count = u8::try_from(operations.len()).map_err(|_| {
        WireOperationsPayloadCodecError::OperationCountTooLarge {
            operation_count: operations.len(),
        }
    })?;
    let mut payload = vec![operation_count];
    for (operation_index, operation) in operations.iter().enumerate() {
        let encoded = borsh::to_vec(operation).map_err(|error| {
            WireOperationsPayloadCodecError::OperationSerializationFailed {
                operation_index,
                error: error.to_string(),
            }
        })?;
        let len_in_bytes = u32::try_from(encoded.len()).map_err(|_| {
            WireOperationsPayloadCodecError::OperationLengthTooLarge {
                operation_index,
                length_in_bytes: encoded.len(),
            }
        })?;
        payload.extend_from_slice(&len_in_bytes.to_le_bytes());
        payload.extend_from_slice(&encoded);
    }
    Ok(payload)
}

fn decode_operations_payload(
    operations_payload: &[u8],
    scope: &'static str,
) -> Result<Vec<SerializedOperation>, WireOperationsPayloadCodecError> {
    let mut remaining = operations_payload;

    let count_bytes = take_bytes(
        &mut remaining,
        OPERATION_COUNT_LEN_IN_BYTES,
        "operation count",
    )?;
    let operation_count = usize::from(count_bytes[0]);
    let mut operations = Vec::with_capacity(operation_count);

    for operation_index in 0..operation_count {
        let len_bytes = take_bytes(
            &mut remaining,
            OPERATION_LENGTH_LEN_IN_BYTES,
            "operation length",
        )?;
        let operation_len_in_bytes =
            u32::from_le_bytes([len_bytes[0], len_bytes[1], len_bytes[2], len_bytes[3]]);
        let operation_len_in_bytes = usize::try_from(operation_len_in_bytes).map_err(|_| {
            WireOperationsPayloadCodecError::OperationLengthTooLargeForUsize {
                operation_index,
                length_in_bytes: operation_len_in_bytes,
            }
        })?;

        let encoded = take_bytes(&mut remaining, operation_len_in_bytes, "operation bytes")?;
        let operation = borsh::from_slice::<SerializedOperation>(encoded).map_err(|error| {
            WireOperationsPayloadCodecError::OperationDecodeFailed {
                scope,
                operation_index,
                error: error.to_string(),
            }
        })?;
        operations.push(operation);
    }

    if !remaining.is_empty() {
        return Err(WireOperationsPayloadCodecError::TrailingBytes {
            trailing_byte_count: remaining.len(),
        });
    }
    Ok(operations)
}

fn take_bytes<'a>(
    remaining: &mut &'a [u8],
    len_in_bytes: usize,
    context: &'static str,
) -> Result<&'a [u8], WireOperationsPayloadCodecError> {
    if remaining.len() < len_in_bytes {
        return Err(WireOperationsPayloadCodecError::UnexpectedEnd {
            context,
            needed_in_bytes: len_in_bytes,
            remaining_in_bytes: remaining.len(),
        });
    }
    let (taken, rest) = remaining.split_at(len_in_bytes);
    *remaining = rest;
    Ok(taken)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn take_bytes_reports_remaining_bytes_for_truncated_slice() {
        let mut remaining: &[u8] = &[1, 2];
        let decode_error = take_bytes(&mut remaining, 4, "operation bytes")
            .expect_err("truncated slice should fail");

        assert_eq!(
            decode_error,
            WireOperationsPayloadCodecError::UnexpectedEnd {
                context: "operation bytes",
                needed_in_bytes: 4,
                remaining_in_bytes: 2,
            }
        );
    }
}
