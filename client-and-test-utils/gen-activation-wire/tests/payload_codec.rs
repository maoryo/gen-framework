use borsh::BorshSerialize;
use ecalls::types::{ComponentCall, FunctionCall};
use gen_activation_wire::{
    GenWireExternalOperation, GenWireReadOnlyOperation, GvmExternal, GvmWireExternalOperation,
    GvmWirePayloadError, GvmWireReadOnlyOperation, SerializedOperation,
    WireOperationsPayloadCodecError, decode_external_operations_payload,
    decode_gvm_external_operations_payload, decode_gvm_read_only_operations_payload,
    decode_read_only_operations_payload, encode_gvm_external_operations_payload,
    encode_gvm_read_only_operations_payload, encode_operations_payload,
};
use vm_primitives::{
    EntityId, UserOperationMetadata, VmId,
    gvm::{
        ComponentTypeIndex, ContractVersion, GvmComponentCodeId, GvmComponentHeader,
        GvmComponentId, GvmComponentIndex, GvmContract, GvmPushIndex,
    },
};

const OPERATION_COUNT_LEN_IN_BYTES: usize = 1;
const OPERATION_LENGTH_LEN_IN_BYTES: usize = 4;

#[test]
fn gvm_wire_operations_from_component_call_omit_empty_metadata() {
    let target = sample_component_id(42);
    let target_header = *target.header();
    let function_call = FunctionCall::new("entry", vec![9, 8, 7]);
    let component_call = ComponentCall::new(target, "entry", vec![9, 8, 7])
        .with_options(UserOperationMetadata::default().into());

    let external_operation = GvmWireExternalOperation::from_component_call(component_call.clone());
    assert_eq!(external_operation.target_header(), target_header);
    assert_eq!(external_operation.payload().function_call(), &function_call);
    assert_eq!(external_operation.payload().metadata(), None);

    let read_only_operation = GvmWireReadOnlyOperation::from_component_call(component_call);
    assert_eq!(read_only_operation.target_header(), target_header);
    assert_eq!(
        read_only_operation.payload().function_call(),
        &function_call
    );
    assert_eq!(read_only_operation.payload().metadata(), None);
}

#[test]
fn encode_operations_payload_matches_canonical_wire_layout_for_external_operations() {
    let wire_operation = GenWireExternalOperation::GvmOperation(Box::new(
        GvmWireExternalOperation::from_component_call(ComponentCall::new(
            sample_component_id(1),
            "entry",
            vec![1, 2, 3],
        )),
    ));
    let operation = SerializedOperation::new(
        VmId::Gvm,
        borsh::to_vec(&wire_operation).expect("wire operation should serialize"),
    );

    let actual_payload = encode_operations_payload(core::slice::from_ref(&operation))
        .expect("external operations payload should encode");

    let expected_operation_bytes =
        borsh::to_vec(&operation).expect("serialized operation should serialize");

    let mut expected_payload = Vec::new();
    1u8.serialize(&mut expected_payload)
        .expect("operation count should serialize");
    let expected_operation_len = u32::try_from(expected_operation_bytes.len())
        .expect("test external operation length should fit in u32");
    expected_operation_len
        .serialize(&mut expected_payload)
        .expect("operation length should serialize");
    expected_payload.extend_from_slice(&expected_operation_bytes);

    assert_eq!(actual_payload, expected_payload);
}

#[test]
fn encode_operations_payload_matches_canonical_wire_layout_for_read_only_operations() {
    let metadata = UserOperationMetadata::default();
    let component_call = ComponentCall::new(sample_component_id(2), "view_entry", vec![7, 8])
        .with_options(metadata.into());
    let wire_operation = GenWireReadOnlyOperation::GvmOperation(Box::new(
        GvmWireReadOnlyOperation::from_component_call(component_call),
    ));
    let operation = SerializedOperation::new(
        VmId::Gvm,
        borsh::to_vec(&wire_operation).expect("wire operation should serialize"),
    );

    let actual_payload = encode_operations_payload(core::slice::from_ref(&operation))
        .expect("read-only operations payload should encode");

    let expected_operation_bytes =
        borsh::to_vec(&operation).expect("serialized operation should serialize");

    let mut expected_payload = Vec::new();
    1u8.serialize(&mut expected_payload)
        .expect("operation count should serialize");
    let expected_operation_len = u32::try_from(expected_operation_bytes.len())
        .expect("test read-only operation length should fit in u32");
    expected_operation_len
        .serialize(&mut expected_payload)
        .expect("operation length should serialize");
    expected_payload.extend_from_slice(&expected_operation_bytes);

    assert_eq!(actual_payload, expected_payload);
}

#[test]
fn decode_external_operations_payload_rejects_empty_payload() {
    let decode_error = decode_external_operations_payload(&[])
        .expect_err("empty payload should fail external payload decode");

    assert_eq!(
        decode_error,
        WireOperationsPayloadCodecError::UnexpectedEnd {
            context: "operation count",
            needed_in_bytes: OPERATION_COUNT_LEN_IN_BYTES,
            remaining_in_bytes: 0,
        }
    );
}

#[test]
fn decode_external_operations_payload_rejects_trailing_bytes() {
    let wire_operation = GenWireExternalOperation::GvmOperation(Box::new(
        GvmWireExternalOperation::from_component_call(ComponentCall::new(
            sample_component_id(3),
            "entry",
            vec![9],
        )),
    ));
    let operation = SerializedOperation::new(
        VmId::Gvm,
        borsh::to_vec(&wire_operation).expect("wire operation should serialize"),
    );
    let mut encoded_payload =
        encode_operations_payload(&[operation]).expect("external operations payload should encode");
    encoded_payload.push(0xFF);

    let decode_error = decode_external_operations_payload(&encoded_payload)
        .expect_err("trailing bytes should fail external payload decode");

    assert_eq!(
        decode_error,
        WireOperationsPayloadCodecError::TrailingBytes {
            trailing_byte_count: 1,
        }
    );
}

#[test]
fn decode_external_operations_payload_rejects_invalid_operation_bytes() {
    let encoded_payload = vec![1, 1, 0, 0, 0, 0xFF];

    let decode_error = decode_external_operations_payload(&encoded_payload)
        .expect_err("invalid operation bytes should fail external payload decode");

    match decode_error {
        WireOperationsPayloadCodecError::OperationDecodeFailed {
            scope,
            operation_index,
            error,
        } => {
            assert_eq!(scope, "external");
            assert_eq!(operation_index, 0);
            assert!(!error.is_empty());
        }
        other => panic!("unexpected decode error: {other:?}"),
    }
}

#[test]
fn decode_read_only_operations_payload_rejects_truncated_operation_bytes() {
    let wire_operation = GenWireReadOnlyOperation::GvmOperation(Box::new(
        GvmWireReadOnlyOperation::from_component_call(ComponentCall::new(
            sample_component_id(4),
            "view_entry",
            vec![4, 5, 6],
        )),
    ));
    let operation = SerializedOperation::new(
        VmId::Gvm,
        borsh::to_vec(&wire_operation).expect("wire operation should serialize"),
    );
    let mut encoded_payload = encode_operations_payload(&[operation])
        .expect("read-only operations payload should encode");
    let _ = encoded_payload.pop();

    let decode_error = decode_read_only_operations_payload(&encoded_payload)
        .expect_err("truncated operation bytes should fail read-only payload decode");

    assert_eq!(
        decode_error,
        WireOperationsPayloadCodecError::UnexpectedEnd {
            context: "operation bytes",
            needed_in_bytes: encoded_payload
                .len()
                .checked_sub(OPERATION_COUNT_LEN_IN_BYTES + OPERATION_LENGTH_LEN_IN_BYTES)
                .and_then(|remaining_len_in_bytes| remaining_len_in_bytes.checked_add(1))
                .expect("test payload math should not overflow"),
            remaining_in_bytes: encoded_payload
                .len()
                .checked_sub(OPERATION_COUNT_LEN_IN_BYTES + OPERATION_LENGTH_LEN_IN_BYTES)
                .expect("test payload math should not overflow"),
        }
    );
}

#[test]
fn external_operations_payload_round_trips_multiple_operations() {
    let original_operations = vec![
        SerializedOperation::new(
            VmId::Gvm,
            borsh::to_vec(&GenWireExternalOperation::GvmOperation(Box::new(
                GvmWireExternalOperation::from_component_call(ComponentCall::new(
                    sample_component_id(7),
                    "entry_one",
                    vec![1, 3, 5],
                )),
            )))
            .expect("wire operation should serialize"),
        ),
        SerializedOperation::new(
            VmId::Gvm,
            borsh::to_vec(&GenWireExternalOperation::GvmOperation(Box::new(
                GvmWireExternalOperation::from_component_call(
                    ComponentCall::new(sample_component_id(8), "entry_two", vec![2, 4, 6])
                        .with_options(UserOperationMetadata::default().into()),
                ),
            )))
            .expect("wire operation should serialize"),
        ),
    ];
    let encoded_payload = encode_operations_payload(&original_operations)
        .expect("external operations payload should encode");
    let decoded_operations = decode_external_operations_payload(&encoded_payload)
        .expect("external operations payload should decode");

    assert_eq!(decoded_operations, original_operations);
}

#[test]
fn gvm_external_payload_helpers_round_trip_canonical_operations() {
    let operation = GvmWireExternalOperation::new(
        *sample_component_id(9).header(),
        GvmExternal::new(FunctionCall::new("entry", vec![1, 2, 3])),
    );

    let payload = encode_gvm_external_operations_payload(core::slice::from_ref(&operation))
        .expect("canonical external operations should encode");
    let decoded = decode_gvm_external_operations_payload(&payload)
        .expect("canonical external operations should decode");

    assert_eq!(decoded, vec![operation]);
}

#[test]
fn gvm_read_only_payload_helpers_round_trip_canonical_operations() {
    let operation = GvmWireReadOnlyOperation::new(
        *sample_component_id(10).header(),
        GvmExternal::new(FunctionCall::new("view", vec![4, 5, 6])),
    );

    let payload = encode_gvm_read_only_operations_payload(core::slice::from_ref(&operation))
        .expect("canonical read-only operations should encode");
    let decoded = decode_gvm_read_only_operations_payload(&payload)
        .expect("canonical read-only operations should decode");

    assert_eq!(decoded, vec![operation]);
}

#[test]
fn gvm_external_payload_helpers_reject_non_gvm_vm_ids() {
    let payload = encode_operations_payload(&[SerializedOperation::new(VmId::Gci, vec![1, 2, 3])])
        .expect("payload should encode");

    let error = decode_gvm_external_operations_payload(&payload)
        .expect_err("non-GVM payload should be rejected");

    assert!(matches!(
        error,
        GvmWirePayloadError::UnsupportedVmId {
            scope,
            operation_index,
            vm_id,
        } if scope == "external" && operation_index == 0 && vm_id == VmId::Gci
    ));
}

fn sample_component_id(discriminant: u8) -> GvmComponentId {
    let component_entity_id = EntityId::from_u64(u64::from(discriminant));
    let contract_deployer = EntityId::from_u64(u64::from(discriminant) + 10);
    let contract = GvmContract::new(contract_deployer, GvmComponentIndex::ACCOUNT);
    let component_header = GvmComponentHeader::builder()
        .version(ContractVersion::LATEST)
        .index(GvmComponentIndex::ACCOUNT)
        .contract(contract)
        .component_code_id(GvmComponentCodeId::new(
            contract_deployer,
            GvmPushIndex::new(u32::from(discriminant)),
            ComponentTypeIndex::ROOT,
        ))
        .build();
    GvmComponentId::new(component_entity_id, component_header)
}
