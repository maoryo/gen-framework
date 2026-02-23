use super::*;
use borsh::to_vec;
use ecalls::types::{
    ENTITY_MANAGER_DEPLOY_FUNC, ENTITY_MANAGER_INSTALL_FUNC, ENTITY_MANAGER_PUSH_FUNC,
};
use gen_riscv_artifact::RiscvCodeArtifact;
use gen_rpc_client::conversions as rpc_conversions;
use gen_rpc_client::types::ACTIVATION_TYPE_GVM;
use gen_rpc_client::types::{ActivationId as RpcActivationId, BlockIndex, ConsumedGas};
use gen_rpc_client::types::{ActivationInfo, EntityId as RpcEntityId, Event};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use crate::MockTransport;
use crate::NoWaitStrategy;
use crate::SdkError;
use crate::activation_info_polling::ActivationInfoPollConfig;
use crate::errors::TracePollingError;
use crate::test_utils::{activation_result_event_ok_bytes, test_component_id};
use crate::transports::RecordedCall;
use vm_primitives::gvm::{
    ComponentTypeIndex, ContractVersion, DefaultGvmOrigin, GvmComponentCodeId, GvmComponentIndex,
    GvmContract, GvmContractCodeId, GvmPushIndex,
};
use vm_primitives::{ActivationId, EntityId as VmEntityId, H256, VmComponentIndex};

fn artifact(name: &str, bytes: &[u8]) -> RiscvCodeArtifact {
    // Let `RiscvCodeArtifact::from_bytes`'s signature infer the entry point map type.
    RiscvCodeArtifact::from_bytes(name.to_string(), bytes.to_vec(), HashMap::new())
}

fn assert_single_call(calls: Vec<RecordedCall>, expected: RecordedCall) {
    assert_eq!(
        calls.len(),
        1,
        "expected exactly one recorded call, got {}",
        calls.len()
    );
    assert_eq!(calls[0], expected, "recorded call mismatch");
}

fn activation_info(continuations: Vec<RpcActivationId>, events: Vec<Event>) -> ActivationInfo {
    ActivationInfo {
        from: RpcEntityId("0x".to_string()),
        to: RpcEntityId("0x".to_string()),
        gas_payer: RpcEntityId("0x".to_string()),
        gas_used: ConsumedGas::default(),
        parent_activation: None,
        continuations,
        start_block: BlockIndex::from(0u64),
        end_block: BlockIndex::from(0u64),
        status: "success".to_string(),
        activation: serde_json::json!({}),
        activation_type: ACTIVATION_TYPE_GVM.to_string(),
        events,
    }
}

fn activation_info_with_status(
    status: &str,
    continuations: Vec<RpcActivationId>,
    events: Vec<Event>,
) -> ActivationInfo {
    ActivationInfo {
        status: status.to_string(),
        ..activation_info(continuations, events)
    }
}

#[tokio::test]
async fn push_sends_entity_manager_push_with_expected_bytes() {
    let transport = MockTransport::new();
    let expected_activation_id =
        ActivationId::new(H256::from_bytes([9; 32]), VmEntityId::from_bytes([10; 32]));
    transport.push_call_response(Ok(expected_activation_id));

    let artifacts = vec![artifact("a", &[1, 2, 3])];
    let expected_args = to_vec(&artifacts).expect("borsh encode args");

    let client = crate::Client::builder()
        .transport(transport.clone())
        .wait_strategy(Arc::new(NoWaitStrategy))
        .build();
    let em = EntityManagerClient::new_with_client(test_component_id(), client);
    let receipt = em.push(artifacts).await.expect("push");
    assert_eq!(
        receipt.activation_id(),
        &rpc_conversions::activation_id_to_rpc(expected_activation_id)
    );

    assert_single_call(
        transport.drain_calls(),
        RecordedCall {
            contract: test_component_id(),
            func: ENTITY_MANAGER_PUSH_FUNC.to_string(),
            args: expected_args,
            metadata: None,
        },
    );
}

#[tokio::test]
async fn deploy_sends_entity_manager_deploy_with_expected_bytes() {
    let transport = MockTransport::new();
    let expected_activation_id =
        ActivationId::new(H256::from_bytes([11; 32]), VmEntityId::from_bytes([12; 32]));
    transport.push_call_response(Ok(expected_activation_id));

    let contract_code_id =
        GvmContractCodeId::new(VmEntityId::from_bytes([1; 32]), GvmPushIndex::new(7));
    let owner = None::<DefaultGvmOrigin>;
    let deploy_input = vec![9u8, 8, 7];
    let requested_version = ContractVersion::Latest;
    let expected_args = to_vec(&(
        contract_code_id,
        owner,
        deploy_input.clone(),
        requested_version,
    ))
    .expect("borsh encode args");

    let client = crate::Client::builder()
        .transport(transport.clone())
        .wait_strategy(Arc::new(NoWaitStrategy))
        .build();
    let em = EntityManagerClient::new_with_client(test_component_id(), client);
    let receipt = em
        .deploy(
            contract_code_id,
            None,
            deploy_input,
            ContractVersion::Latest,
        )
        .await
        .expect("deploy");
    assert_eq!(
        receipt.activation_id(),
        &rpc_conversions::activation_id_to_rpc(expected_activation_id)
    );

    assert_single_call(
        transport.drain_calls(),
        RecordedCall {
            contract: test_component_id(),
            func: ENTITY_MANAGER_DEPLOY_FUNC.to_string(),
            args: expected_args,
            metadata: None,
        },
    );
}

#[tokio::test]
async fn install_sends_entity_manager_install_with_expected_bytes() {
    let transport = MockTransport::new();
    let expected_activation_id =
        ActivationId::new(H256::from_bytes([13; 32]), VmEntityId::from_bytes([14; 32]));
    transport.push_call_response(Ok(expected_activation_id));

    let gvm_root = GvmContract::new(
        VmEntityId::from_bytes([2; 32]),
        GvmComponentIndex::Unspecified,
    );
    let component_type_index = ComponentTypeIndex::new(3);
    let owner = None::<DefaultGvmOrigin>;
    let extra_install_params = vec![1u8, 2, 3, 4];
    let expected_args = to_vec(&(
        gvm_root,
        component_type_index,
        owner,
        extra_install_params.clone(),
    ))
    .expect("borsh encode args");

    let client = crate::Client::builder()
        .transport(transport.clone())
        .wait_strategy(Arc::new(NoWaitStrategy))
        .build();
    let em = EntityManagerClient::new_with_client(test_component_id(), client);
    let receipt = em
        .install(gvm_root, component_type_index, None, extra_install_params)
        .await
        .expect("install");
    assert_eq!(
        receipt.activation_id(),
        &rpc_conversions::activation_id_to_rpc(expected_activation_id)
    );

    assert_single_call(
        transport.drain_calls(),
        RecordedCall {
            contract: test_component_id(),
            func: ENTITY_MANAGER_INSTALL_FUNC.to_string(),
            args: expected_args,
            metadata: None,
        },
    );
}

#[tokio::test]
async fn push_receipt_wait_for_outcome_decodes_code_ids() {
    let transport = MockTransport::new();
    transport.push_call_response(Ok(expected_activation_id(1)));

    let client = crate::Client::builder()
        .transport(transport.clone())
        .wait_strategy(Arc::new(NoWaitStrategy))
        .poll_config(ActivationInfoPollConfig::new(Duration::from_millis(0), 5))
        .build();
    let em = EntityManagerClient::new_with_client(test_component_id(), client);
    let receipt = em
        .push(vec![artifact("a", &[1, 2, 3])])
        .await
        .expect("push");

    let expected = vec![GvmComponentCodeId::new(
        VmEntityId::from_bytes([7; 32]),
        GvmPushIndex::new(9),
        ComponentTypeIndex::new(2),
    )];
    let ok_bytes = to_vec(&expected).expect("borsh ok bytes");
    let event = activation_result_event_ok_bytes(ok_bytes);
    // `push` uses `follow_linear_chain_with_config(expected_len=1)` (polls terminal once),
    // then `ActivationReceipt::wait_for_outcome()` polls again until the activation-result event is present.
    transport
        .push_activation_info_response(Ok(Some(activation_info(Vec::new(), vec![event.clone()]))));
    transport.push_activation_info_response(Ok(Some(activation_info(Vec::new(), vec![event]))));

    let got = receipt
        .wait_for_outcome()
        .await
        .expect("wait_for_outcome")
        .into_result();
    assert_eq!(got, expected);
}

#[tokio::test]
async fn push_receipt_wait_for_outcome_errors_when_continuations_present() {
    let transport = MockTransport::new();
    transport.push_call_response(Ok(expected_activation_id(4)));

    let client = crate::Client::builder()
        .transport(transport.clone())
        .wait_strategy(Arc::new(NoWaitStrategy))
        .poll_config(ActivationInfoPollConfig::new(Duration::from_millis(0), 2))
        .build();
    let em = EntityManagerClient::new_with_client(test_component_id(), client);
    let receipt = em
        .push(vec![artifact("a", &[1, 2, 3])])
        .await
        .expect("push");

    let expected = vec![GvmComponentCodeId::new(
        VmEntityId::from_bytes([7; 32]),
        GvmPushIndex::new(9),
        ComponentTypeIndex::new(2),
    )];
    let ok_bytes = to_vec(&expected).expect("borsh ok bytes");
    let event = activation_result_event_ok_bytes(ok_bytes);

    transport.push_activation_info_response(Ok(Some(activation_info(
        vec![
            RpcActivationId("a".to_string()),
            RpcActivationId("b".to_string()),
        ],
        Vec::new(),
    ))));
    transport
        .push_activation_info_response(Ok(Some(activation_info(Vec::new(), vec![event.clone()]))));
    transport.push_activation_info_response(Ok(Some(activation_info(Vec::new(), vec![event]))));

    let err = receipt.wait_for_outcome().await.expect_err("should error");
    assert!(matches!(
        err,
        SdkError::TracePolling(TracePollingError::TooManyActivationResults { .. })
    ));
}

#[tokio::test]
async fn push_receipt_wait_for_outcome_uses_client_poll_config() {
    let transport = MockTransport::new();
    transport.push_call_response(Ok(expected_activation_id(5)));

    // Client default: 1 attempt (will fail on the race).
    let client = crate::Client::builder()
        .transport(transport.clone())
        .wait_strategy(Arc::new(NoWaitStrategy))
        .poll_config(ActivationInfoPollConfig::new(Duration::from_millis(0), 1))
        .build();
    let em = EntityManagerClient::new_with_client(test_component_id(), client);
    let receipt = em
        .push(vec![artifact("a", &[1, 2, 3])])
        .await
        .expect("push");

    // Call 1: receipt.wait_for_outcome() (max_attempts=1) fails if the activation doesn't become terminal
    // within a single fetch. `push` follows a strict chain of length 1 first, so we only need
    // to make that terminal poll fail.
    transport.push_activation_info_response(Ok(Some(activation_info_with_status(
        "running",
        Vec::new(),
        Vec::new(),
    ))));
    let err = receipt
        .clone()
        .wait_for_outcome()
        .await
        .expect_err("wait_for_outcome should time out");
    assert!(
        matches!(err, SdkError::ActivationPolling(_)),
        "unexpected error: {err:?}"
    );
}

#[tokio::test]
async fn deploy_receipt_wait_for_outcome_follows_chain_and_decodes_new_component() {
    let transport = MockTransport::new();
    transport.push_call_response(Ok(expected_activation_id(2)));

    let client = crate::Client::builder()
        .transport(transport.clone())
        .wait_strategy(Arc::new(NoWaitStrategy))
        .poll_config(ActivationInfoPollConfig::new(Duration::from_millis(0), 10))
        .build();
    let em = EntityManagerClient::new_with_client(test_component_id(), client);
    let contract_code_id =
        GvmContractCodeId::new(VmEntityId::from_bytes([3; 32]), GvmPushIndex::new(4));
    let receipt = em
        .deploy(
            contract_code_id,
            None::<DefaultGvmOrigin>,
            vec![9, 8, 7],
            ContractVersion::Latest,
        )
        .await
        .expect("deploy");

    // follow_linear_chain consumes one activation-info fetch per step; receipt.wait_for_outcome() will fetch the final step again.
    transport.push_activation_info_response(Ok(Some(activation_info(
        vec![RpcActivationId("a".to_string())],
        Vec::new(),
    ))));
    transport.push_activation_info_response(Ok(Some(activation_info(
        vec![RpcActivationId("b".to_string())],
        Vec::new(),
    ))));

    let expected_owner = DefaultGvmOrigin::from(VmEntityId::from_bytes([9; 32]));
    let expected = NewComponent {
        new_component_index: GvmComponentIndex::Specified(VmComponentIndex::new(7)),
        owner: expected_owner,
        install_result: vec![1, 2, 3],
        component_code_id: GvmComponentCodeId::new(
            VmEntityId::from_bytes([8; 32]),
            GvmPushIndex::new(6),
            ComponentTypeIndex::new(1),
        ),
    };
    let ok_bytes = to_vec(&expected).expect("borsh ok bytes");
    let event = activation_result_event_ok_bytes(ok_bytes);
    transport
        .push_activation_info_response(Ok(Some(activation_info(Vec::new(), vec![event.clone()]))));
    transport.push_activation_info_response(Ok(Some(activation_info(Vec::new(), vec![event]))));

    let got = receipt
        .wait_for_outcome()
        .await
        .expect("wait_for_outcome deploy")
        .into_result();
    assert_eq!(got.new_component_index, expected.new_component_index);
    assert_eq!(got.owner, expected.owner);
    assert_eq!(got.install_result, expected.install_result);
    assert_eq!(got.component_code_id, expected.component_code_id);
}

#[tokio::test]
async fn install_receipt_wait_for_outcome_follows_chain_and_decodes_new_component() {
    let transport = MockTransport::new();
    transport.push_call_response(Ok(expected_activation_id(3)));

    let client = crate::Client::builder()
        .transport(transport.clone())
        .wait_strategy(Arc::new(NoWaitStrategy))
        .poll_config(ActivationInfoPollConfig::new(Duration::from_millis(0), 20))
        .build();
    let em = EntityManagerClient::new_with_client(test_component_id(), client);
    let gvm_root = GvmContract::new(
        VmEntityId::from_bytes([1; 32]),
        GvmComponentIndex::Specified(VmComponentIndex::new(2)),
    );
    let receipt = em
        .install(
            gvm_root,
            ComponentTypeIndex::new(5),
            None::<DefaultGvmOrigin>,
            Vec::new(),
        )
        .await
        .expect("install");

    transport.push_activation_info_response(Ok(Some(activation_info(
        vec![RpcActivationId("1".to_string())],
        Vec::new(),
    ))));
    transport.push_activation_info_response(Ok(Some(activation_info(
        vec![RpcActivationId("2".to_string())],
        Vec::new(),
    ))));
    transport.push_activation_info_response(Ok(Some(activation_info(
        vec![RpcActivationId("3".to_string())],
        Vec::new(),
    ))));
    transport.push_activation_info_response(Ok(Some(activation_info(
        vec![RpcActivationId("4".to_string())],
        Vec::new(),
    ))));

    let expected_owner = DefaultGvmOrigin::from(VmEntityId::from_bytes([7; 32]));
    let expected = NewComponent {
        new_component_index: GvmComponentIndex::Specified(VmComponentIndex::new(99)),
        owner: expected_owner,
        install_result: vec![4, 5, 6],
        component_code_id: GvmComponentCodeId::new(
            VmEntityId::from_bytes([6; 32]),
            GvmPushIndex::new(3),
            ComponentTypeIndex::new(2),
        ),
    };
    let ok_bytes = to_vec(&expected).expect("borsh ok bytes");
    let event = activation_result_event_ok_bytes(ok_bytes);
    transport
        .push_activation_info_response(Ok(Some(activation_info(Vec::new(), vec![event.clone()]))));
    transport.push_activation_info_response(Ok(Some(activation_info(Vec::new(), vec![event]))));

    let got = receipt
        .wait_for_outcome()
        .await
        .expect("wait_for_outcome install")
        .into_result();
    assert_eq!(got.new_component_index, expected.new_component_index);
    assert_eq!(got.owner, expected.owner);
    assert_eq!(got.install_result, expected.install_result);
    assert_eq!(got.component_code_id, expected.component_code_id);
}

fn expected_activation_id(seed: u8) -> ActivationId {
    ActivationId::new(
        H256::from_bytes([seed; 32]),
        VmEntityId::from_bytes([seed.wrapping_add(1); 32]),
    )
}
