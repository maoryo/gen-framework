//! Test utilities for client-sdk and CLI tests.
//!
//! This module provides a unified mock RPC infrastructure that can be used by both
//! GenClient tests (request/response verification) and CLI command tests (state-based
//! convenience methods).
//!
//! # Mock RPC Server
//!
//! The [`MockRpcService`] implements `GenRpcApiServer` and provides:
//! - Per-method response queues for flexible test scenarios
//! - Request recording for verification
//! - Convenience methods for common test setups (entity, trace, activation data)
//!
//! # Usage
//!
//! For GenClient tests (queue-based):
//! ```ignore
//! let mock = start_mock().await;
//! mock.service.get_entity.push_response(Ok(response)).await;
//! let result = mock.client.get_entity(entity_id).await;
//! let request = mock.service.get_entity.take_request().await;
//! ```
//!
//! For CLI-style tests (state-based convenience):
//! ```ignore
//! let mock = create_test_client().await;
//! mock.service.add_entity_rpc(&entity_id, response).await;
//! // Now get_entity calls will return the added entity
//! ```

mod fixtures;
#[cfg(test)]
mod mock_eddsa_signer;
mod mock_rpc;

#[cfg(test)]
pub use mock_eddsa_signer::MockEddsaSigner;

// Re-export fixtures (excluding ZERO_POLL_INTERVAL which is also in mock_rpc)
pub use fixtures::{
    FUNC_GET_BALANCE, FUNC_SIMULATE, FUNC_TRANSFER, STATUS_PENDING, STATUS_RUNNING, STATUS_SUCCESS,
    TEST_CURRENT_BLOCK_INDEX, TEST_FUND_AMOUNT, TEST_JSON_RPC_URL, TEST_SIMULATION_BLOCK_INDEX,
    TEST_STORAGE_VALUE_BYTES, TEST_TRANSFER_VALUE, TEST_VIEW_RESULT_BYTES, TEST_VIEW_VALUE,
    UNREACHABLE_RPC_URL, activation_info, create_activation_id, create_activation_id_str,
    create_activation_info, create_entity_id, create_entity_id_str, create_entity_info,
    create_gvm_component_id_str, create_trace_id, create_trace_id_str, create_trace_info,
    pending_activation_info, running_activation_info, terminal_activation_info_with_ok_bytes,
    test_abi, test_activation_id, test_component_id, test_component_response, test_contract,
    test_contract_code_id, test_contract_response, test_entity_id, test_owner, test_storage_key,
    test_storage_value, test_trace_id, test_trace_info, test_view_result,
};
pub use mock_rpc::*;

pub mod test_data {
    pub use super::{
        create_activation_id, create_activation_id_str, create_activation_info, create_entity_id,
        create_entity_id_str, create_entity_info, create_gvm_component_id_str, create_trace_id,
        create_trace_id_str, create_trace_info,
    };
}

/// Builds an RPC `Event` that represents a GVM kernel async entrypoint call result (Ok bytes).
///
/// Uses only gen-framework and client-sdk types (no `VpuPayloadEnvelope`). For use in tests.
pub fn activation_result_event_ok_bytes(ok_bytes: Vec<u8>) -> gen_rpc_client::types::Event {
    use borsh::to_vec;
    use gen_events::{GvmEventPayload, KernelEvent, V1_EVENT_VERSION};
    use gen_rpc_client::types::{Base64Bytes, Event};
    use vm_primitives::UniqueExecutionId;

    let gvm_payload = GvmEventPayload::KernelEvent(KernelEvent::async_entrypoint_call_result(
        UniqueExecutionId::default(),
        Ok(ok_bytes.into()),
    ));

    let payload_bytes = to_vec(&gvm_payload).expect("borsh encode");

    // Use a fixed timestamp for deterministic tests
    let timestamp = "2024-01-01T00:00:00Z".to_string();

    Event {
        version: V1_EVENT_VERSION.inner(),
        event_type: gvm_payload.event_type().to_string(),
        timestamp,
        event_name: gvm_payload.event_name(),
        operation_index: 0,
        payload: Base64Bytes::from(payload_bytes),
    }
}
