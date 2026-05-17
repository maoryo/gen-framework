use thiserror::Error;

use borsh::{BorshDeserialize, from_slice};
use gen_events::EventType;
use gen_events::KernelEventKind;
use gen_events::{GvmEventPayload, KernelEvent};
use gen_rpc_client::types::{ActivationInfo, Event};

use crate::types::GvmError;

/// Errors for activation-result extraction and decoding.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ActivationResultError {
    /// ActivationResult event wasn't present in the activation's event list.
    #[error("activation result event is missing")]
    ActivationResultMissing,

    /// ActivationResult event payload could not be decoded into a call result.
    #[error("failed to decode activation result event: {message}")]
    ActivationResultDecodeFailed { message: String },

    /// The activation finished with an execution error.
    #[error("activation execution failed: {error}")]
    ExecutionFailed { error: GvmError },

    /// Borsh decoding of the Ok bytes into the requested type failed.
    #[error("failed to decode ok bytes: {message}")]
    DecodeFailed { message: String },
}

/// Extracts the kernel activation result as raw Ok bytes from activation events.
///
/// This is the SDK equivalent of `get_activation_result` in
/// `gvm-integration-tests/src/blockchain.rs` (at repo root), but returns only
/// Ok bytes (errors are surfaced as [`ActivationResultError`]).
/// RPC events carry Borsh-serialized bytes in `payload`.
/// For GVM/GVM-kernel events this is `GvmEventPayload`.
pub fn extract_activation_ok_bytes(
    activation_info: &ActivationInfo,
) -> Result<Vec<u8>, ActivationResultError> {
    let event = find_activation_result_event(&activation_info.events)
        .ok_or(ActivationResultError::ActivationResultMissing)?;
    let payload_bytes: &[u8] = event.payload.as_ref();

    let gvm_payload = from_slice::<GvmEventPayload>(payload_bytes).map_err(|err| {
        ActivationResultError::ActivationResultDecodeFailed {
            message: format!(
                "failed to deserialize GvmEventPayload (expected event_type={}, event_name={}): {}",
                <&'static str>::from(EventType::GvmKernel),
                KernelEventKind::AsyncEntrypointCallResult.as_ref(),
                err
            ),
        }
    })?;

    let event_type_str: &'static str = gvm_payload.event_type().into();
    let event_name = gvm_payload.event_name().to_owned();

    match gvm_payload {
        GvmEventPayload::KernelEvent(KernelEvent::AsyncEntrypointCallResult(data)) => {
            let (_, call_result) = data.into_parts();
            match call_result {
                Ok(bytes) => Ok(bytes.to_vec()),
                Err(err) => Err(ActivationResultError::ExecutionFailed { error: err }),
            }
        }
        other => Err(ActivationResultError::ActivationResultDecodeFailed {
            message: format!(
                "unexpected GvmEventPayload variant (event_type={event_type_str}, event_name={event_name}): {other:?}",
            ),
        }),
    }
}

/// Convenience helper that extracts and decodes the activation result into a typed `R`.
pub fn decode_activation_result<R: BorshDeserialize>(
    activation_info: &ActivationInfo,
) -> Result<R, ActivationResultError> {
    let ok_bytes = extract_activation_ok_bytes(activation_info)?;
    decode_ok_bytes::<R>(&ok_bytes)
}

/// Decodes activation **Ok bytes** into a typed `R` using Borsh.
///
/// In the kernel `AsyncEntrypointCallResult` event, the payload contains a `ComponentCallResult`.
/// When the call succeeds, the result is `Ok(Vec<u8>)` where those bytes are the raw
/// return bytes from the component call (typically a Borsh-serialized value).
pub fn decode_ok_bytes<R: BorshDeserialize>(ok_bytes: &[u8]) -> Result<R, ActivationResultError> {
    R::try_from_slice(ok_bytes).map_err(|err| ActivationResultError::DecodeFailed {
        message: err.to_string(),
    })
}

pub fn find_activation_result_event(events: &[Event]) -> Option<&Event> {
    // Activation result events are kernel events with name "AsyncEntrypointCallResult".
    let gvm_kernel_event_type: &'static str = EventType::GvmKernel.into();
    let event_name = KernelEventKind::AsyncEntrypointCallResult.as_ref();

    events
        .iter()
        .find(|event| event.event_type == gvm_kernel_event_type && event.event_name == event_name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytes::Bytes;
    use chrono::Utc;
    use gen_errors::gvm_error::GvmErrorDetails;
    use gen_rpc_client::types::{
        ACTIVATION_TYPE_GVM, ActivationStatus, Base64Bytes, BlockIndex, ConsumedGas,
    };
    use vm_primitives::UniqueExecutionId;

    fn activation_info_with_event(event: Event) -> ActivationInfo {
        let zero = vm_primitives::EntityId::from_bytes([0; 32]);
        ActivationInfo::builder()
            .from(zero)
            .to(zero)
            .gas_used(ConsumedGas::default())
            .continuations(Vec::new())
            .start_block(BlockIndex::from(0u64))
            .end_block(BlockIndex::from(0u64))
            .status(ActivationStatus::Success)
            .activation(serde_json::json!({}))
            .activation_type(ACTIVATION_TYPE_GVM.to_string())
            .events(vec![event])
            .build()
    }

    fn activation_result_event(payload_bytes: Vec<u8>) -> Event {
        let event_type: &'static str = EventType::GvmKernel.into();
        Event {
            version: 1,
            event_type: event_type.to_string(),
            timestamp: Utc::now().to_rfc3339(),
            event_name: KernelEventKind::AsyncEntrypointCallResult
                .as_ref()
                .to_string(),
            operation_index: 0,
            payload: Base64Bytes::new(Bytes::from(payload_bytes)),
        }
    }

    #[test]
    fn extract_component_call_result_errors_when_event_missing() {
        let info = activation_info_with_event(activation_result_event(Vec::new()));
        let err = extract_activation_ok_bytes(
            &ActivationInfo::builder()
                .from(info.from)
                .to(info.to)
                .gas_used(info.gas_used)
                .maybe_parent_activation(info.parent_activation)
                .continuations(info.continuations)
                .start_block(info.start_block)
                .end_block(info.end_block)
                .status(info.status)
                .activation(info.activation)
                .activation_type(info.activation_type)
                .events(Vec::new())
                .build(),
        )
        .expect_err("should fail");
        assert_eq!(err, ActivationResultError::ActivationResultMissing);
    }

    #[test]
    fn extract_component_call_result_errors_when_payload_is_invalid() {
        let info = activation_info_with_event(activation_result_event(vec![1, 2, 3]));
        let err = extract_activation_ok_bytes(&info).expect_err("should fail");
        assert!(matches!(
            err,
            ActivationResultError::ActivationResultDecodeFailed { .. }
        ));
    }

    #[test]
    fn decode_ok_bytes_decodes_typed_value() {
        let ok_bytes = borsh::to_vec(&42u64).expect("borsh encode");
        let value: u64 = decode_ok_bytes::<u64>(&ok_bytes).expect("decode ok");
        assert_eq!(value, 42);
    }

    #[test]
    fn activation_result_err_is_execution_failed_for_extract_and_decode() {
        let err = GvmError::EcallError(GvmErrorDetails::new("EcallError", "boom"));
        let payload = GvmEventPayload::KernelEvent(KernelEvent::async_entrypoint_call_result(
            UniqueExecutionId::default(),
            Err(err.clone()),
        ));
        let payload_bytes = borsh::to_vec(&payload).expect("borsh encode payload envelope");

        let info = activation_info_with_event(activation_result_event(payload_bytes));
        let got_extract = extract_activation_ok_bytes(&info).expect_err("should fail");
        assert_eq!(
            got_extract,
            ActivationResultError::ExecutionFailed { error: err.clone() }
        );

        let got_decode = decode_activation_result::<u32>(&info).expect_err("should fail");
        assert_eq!(
            got_decode,
            ActivationResultError::ExecutionFailed { error: err }
        );
    }

    #[test]
    fn decode_activation_result_decodes_from_event() {
        let ok_bytes = borsh::to_vec(&7u32).expect("borsh encode ok bytes");
        let payload = GvmEventPayload::KernelEvent(KernelEvent::async_entrypoint_call_result(
            UniqueExecutionId::default(),
            Ok(ok_bytes.into()),
        ));
        let payload_bytes = borsh::to_vec(&payload).expect("borsh encode payload envelope");
        let info = activation_info_with_event(activation_result_event(payload_bytes));

        let got: u32 = decode_activation_result(&info).expect("decode activation result");
        assert_eq!(got, 7);
    }

    // No `has_activation_result` helper: callers should either decode or explicitly scan events.
}
