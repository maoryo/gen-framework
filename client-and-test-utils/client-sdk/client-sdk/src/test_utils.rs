use crate::types::{EntityId, GvmComponentId};
use vm_primitives::VmComponentIndex;
use vm_primitives::gvm::{
    ContractVersion, GvmComponentCodeId, GvmComponentHeader, GvmComponentIndex, GvmContract,
    GvmContractCodeId, GvmPushIndex,
};

/// Builds an RPC `Event` that represents a GVM kernel async entrypoint call result (Ok bytes).
///
/// Uses only gen-framework and client-sdk types (no `VpuPayloadEnvelope`). For use in tests.
#[cfg(test)]
pub fn activation_result_event_ok_bytes(ok_bytes: Vec<u8>) -> gen_rpc_client::types::Event {
    use borsh::to_vec;
    use chrono::Utc;
    use gen_events::{GvmEventPayload, KernelEvent, V1_EVENT_VERSION};
    use gen_rpc_client::types::{Base64Bytes, Event};
    use vm_primitives::UniqueExecutionId;

    let gvm_payload = GvmEventPayload::KernelEvent(KernelEvent::async_entrypoint_call_result(
        UniqueExecutionId::default(),
        Ok(ok_bytes.into()),
    ));

    let payload_bytes = to_vec(&gvm_payload).expect("borsh encode");
    Event {
        version: V1_EVENT_VERSION.inner(),
        event_type: gvm_payload.event_type().to_string(),
        timestamp: Utc::now().to_rfc3339(),
        event_name: gvm_payload.event_name(),
        operation_index: 0,
        payload: Base64Bytes::from(payload_bytes),
    }
}

/// Test-only helpers shared across examples and internal tests.
pub fn test_component_id() -> GvmComponentId {
    let entity = EntityId::from_u64(123);
    let push_id = GvmContractCodeId::new(EntityId::from_u64(789), GvmPushIndex::new(1));
    let component_code_id = GvmComponentCodeId::new_root(push_id);
    let gvm_root = GvmContract::new(
        entity,
        GvmComponentIndex::specified(VmComponentIndex::new(1)),
    );
    let header = GvmComponentHeader::builder()
        .version(ContractVersion::LATEST)
        .index(GvmComponentIndex::specified(VmComponentIndex::new(1)))
        .contract(gvm_root)
        .component_code_id(component_code_id)
        .build();
    GvmComponentId::new(entity, header)
}
