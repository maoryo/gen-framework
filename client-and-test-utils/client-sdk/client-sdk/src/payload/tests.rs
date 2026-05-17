use borsh::BorshSerialize;
use gen_rpc_client::types::{ActivationInfo, ActivationStatus};
use vm_primitives::VmComponentIndex;
use vm_primitives::gvm::{
    ComponentOwner, ComponentTypeIndex, ContractVersion, GvmAccount, GvmComponentCodeId,
    GvmComponentHeader, GvmComponentId, GvmComponentIndex, GvmContract, GvmPushIndex, VmBytes,
};
use vm_primitives::{ComponentCall, EntityId};

use super::{
    ActivationPayload, FromComponentId, InstallPayload, PushPayload, TypedActivationPayload,
    TypedViewPayload, ViewPayload,
};
use crate::activation_result::TraceOutcome;
use crate::errors::{SdkError, TracePollingError};
use crate::types::NewComponent;

const FUNC_GET_BALANCE: &str = "get_balance";
const FUNC_MINT: &str = "mint";

#[derive(Clone, Debug)]
struct DummyClient {
    component_id: GvmComponentId,
}

impl FromComponentId for DummyClient {
    fn at(component_id: GvmComponentId) -> Self {
        Self { component_id }
    }

    fn component_id(&self) -> &GvmComponentId {
        &self.component_id
    }
}

fn test_entity_id(seed: u8) -> EntityId {
    EntityId::from_bytes([seed; 32])
}

fn test_contract(entity: EntityId) -> GvmContract {
    GvmContract::new(
        entity,
        GvmComponentIndex::specified(VmComponentIndex::new(7)),
    )
}

fn test_component(entity: EntityId) -> GvmComponentId {
    GvmComponentId::new(
        entity,
        GvmComponentHeader::builder()
            .version(ContractVersion::LATEST)
            .index(GvmComponentIndex::specified(VmComponentIndex::new(1)))
            .contract(test_contract(entity))
            .component_code_id(GvmComponentCodeId::new(
                entity,
                GvmPushIndex::new(0),
                ComponentTypeIndex::ROOT,
            ))
            .build(),
    )
}

fn outcome_with_result<T: BorshSerialize>(result: T) -> TraceOutcome {
    let result_bytes = borsh::to_vec(&result).expect("encode");
    let zero = EntityId::from_bytes([0; 32]);
    let terminal = ActivationInfo::builder()
        .from(zero)
        .to(zero)
        .gas_used(Default::default())
        .continuations(Vec::new())
        .start_block(0u64.into())
        .end_block(0u64.into())
        .status(ActivationStatus::Success)
        .activation(serde_json::json!({}))
        .activation_type(gen_rpc_client::types::ACTIVATION_TYPE_GVM.to_owned())
        .events(vec![crate::test_utils::activation_result_event_ok_bytes(
            result_bytes.clone(),
        )])
        .build();
    TraceOutcome::new(result_bytes, vec![terminal.clone()], terminal)
}

#[test]
fn payload_fields_are_readable() {
    let component_id = crate::test_utils::test_component_id();
    let sender = GvmAccount::from(test_entity_id(5));
    let args = vec![1, 2, 3];

    let tx = ActivationPayload::builder()
        .component_id(component_id)
        .function(FUNC_MINT)
        .args_bytes(args.clone())
        .build();

    assert_eq!(tx.component(), &component_id);
    assert_eq!(tx.func(), FUNC_MINT);
    assert_eq!(tx.args_bytes(), &[1, 2, 3]);
    assert_eq!(tx.target_entity_id(), *component_id.component_entity_id());
    assert!(tx.metadata().is_none());

    let view = ViewPayload::builder()
        .component_id(component_id)
        .function(FUNC_GET_BALANCE)
        .args_bytes(args)
        .sender_account(sender)
        .build();

    assert_eq!(view.component(), &component_id);
    assert_eq!(view.func(), FUNC_GET_BALANCE);
    assert_eq!(view.args_bytes(), &[1, 2, 3]);
    assert_eq!(view.sender_account(), sender);
}

#[test]
fn activation_payload_from_component_call() {
    let component_call = ComponentCall::new(
        crate::test_utils::test_component_id(),
        FUNC_MINT,
        vec![4, 5, 6],
    );

    let payload = ActivationPayload::from_component_call(component_call.clone());

    assert_eq!(payload.component_call(), &component_call);
    assert_eq!(
        payload.target_entity_id(),
        *component_call.target.component_entity_id()
    );
}

#[test]
fn view_payload_from_component_call() {
    let component_call = ComponentCall::new(
        crate::test_utils::test_component_id(),
        FUNC_GET_BALANCE,
        vec![7, 8, 9],
    );
    let sender = GvmAccount::from(test_entity_id(9));

    let payload = ViewPayload::from_component_call(component_call.clone(), sender);

    assert_eq!(payload.component_call(), &component_call);
    assert_eq!(payload.sender_account(), sender);
}

#[test]
fn typed_activation_payload_decodes_outcome() {
    let payload = TypedActivationPayload::<u64>::new(
        ActivationPayload::builder()
            .component_id(test_component(test_entity_id(1)))
            .function("set")
            .args_bytes(vec![1, 2, 3])
            .build(),
    );

    let outcome = outcome_with_result(42u64);
    let decoded = payload.decode(&outcome).expect("decode");
    assert_eq!(decoded, 42);
}

#[test]
fn typed_view_payload_decodes_view_bytes() {
    let payload = TypedViewPayload::<u64>::new(
        ViewPayload::builder()
            .component_id(test_component(test_entity_id(2)))
            .function("get")
            .args_bytes(borsh::to_vec(&()).expect("encode"))
            .sender_account(GvmAccount::from(test_entity_id(9)))
            .build(),
    );

    let decoded = payload
        .decode(&borsh::to_vec(&7u64).expect("encode"))
        .expect("decode");
    assert_eq!(decoded, 7);
}

#[test]
fn push_payload_empty_result_reports_no_push_result() {
    let payload = PushPayload::new(
        ActivationPayload::builder()
            .component_id(test_component(test_entity_id(4)))
            .function("push")
            .args_bytes(vec![])
            .build(),
        test_entity_id(4),
        1,
    );

    let err = payload
        .decode(&outcome_with_result(Vec::<GvmComponentCodeId>::new()))
        .expect_err("empty push results should fail");
    assert!(matches!(
        err,
        crate::push::PushError::SdkError(SdkError::TracePolling(TracePollingError::NoPushResult,))
    ));
}

#[test]
fn push_payload_rejects_empty_artifact_bundle() {
    let err = PushPayload::from_code_artifacts(test_entity_id(5), Vec::new())
        .expect_err("empty artifact bundle should fail");
    assert!(matches!(err, crate::push::PushError::EmptyArtifacts));
}

#[test]
fn install_payload_decodes_component_handle() {
    let entity = test_entity_id(3);
    let root = test_contract(entity);
    let new_component = NewComponent {
        new_component_index: GvmComponentIndex::specified(VmComponentIndex::new(4)),
        owner: ComponentOwner::Canonical,
        install_result: VmBytes::from(Vec::new()),
        component_code_id: GvmComponentCodeId::new(
            entity,
            GvmPushIndex::new(1),
            ComponentTypeIndex::new(2),
        ),
    };
    let payload = InstallPayload::<DummyClient>::new(
        ActivationPayload::builder()
            .component_id(test_component(entity))
            .function("install")
            .args_bytes(vec![])
            .build(),
        entity,
        root,
    );

    let decoded = payload
        .decode(&outcome_with_result(new_component))
        .expect("decode");
    let expected = crate::account::component_id_from_new_component_entity_id(
        entity,
        root,
        &NewComponent {
            new_component_index: GvmComponentIndex::specified(VmComponentIndex::new(4)),
            owner: ComponentOwner::Canonical,
            install_result: VmBytes::from(Vec::new()),
            component_code_id: GvmComponentCodeId::new(
                entity,
                GvmPushIndex::new(1),
                ComponentTypeIndex::new(2),
            ),
        },
    );
    assert_eq!(decoded.component_id(), &expected);
}
