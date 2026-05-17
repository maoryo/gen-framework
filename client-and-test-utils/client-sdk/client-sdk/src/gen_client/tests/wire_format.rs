use super::*;
use crate::test_utils::create_test_client;
use gen_activation_wire::decode_gvm_external_operations_payload;
use gen_rpc_wire::{
    DEFAULT_CLIENT_AUTO_VALID_UNTIL_BLOCK_BUFFER_IN_BLOCKS, GvmWireExternalOperation,
};

#[test]
fn build_view_payload_produces_correct_wire_format() {
    let client = test_client();
    let view = test_view_payload(test_component_id(), GvmAccount::from(test_entity_id(10)));

    let wire_bytes = client
        .build_view_payload(&view)
        .expect("build view payload");
    let decoded: GenReadOnlyActivation =
        borsh::from_slice(&wire_bytes.into_bytes()).expect("decode GenReadOnlyActivation");

    assert_read_only_activation_matches(&decoded, &view);
}

#[tokio::test]
async fn build_signable_activation_fetches_valid_until_block_when_missing() {
    let mock = create_test_client().await;
    let client = mock.client.clone();
    let tx = test_activation_payload(test_component_id());
    let signer = test_signer(20);
    mock.service
        .get_current_block_index
        .push_response(Ok(GetCurrentBlockIndexResponse::new(
            rpc_types::BlockIndex::from(123),
        )))
        .await;

    let activation = client
        .build_signable_activation(signer.public_key(), &tx)
        .await
        .expect("missing valid_until_block should fetch from chain");

    assert_eq!(
        activation.header().valid_until_block(),
        BlockIndex::new(123).saturating_add(DEFAULT_CLIENT_AUTO_VALID_UNTIL_BLOCK_BUFFER_IN_BLOCKS)
    );
}

#[tokio::test]
async fn build_signable_activation_with_options_produces_component_call_wire_format() {
    let client = test_client();
    let tx = test_activation_payload(test_component_id());
    let signer = test_signer(20);
    let options = ActivationOptions::builder()
        .valid_until_block(BlockIndex::new(123))
        .build();

    let activation = client
        .build_signable_activation_with_options(signer.public_key(), &tx, &options)
        .await
        .expect("build signable activation");
    let decoded = decode_gvm_external_operations_payload(activation.operations_payload())
        .expect("decode canonical external operations");

    assert_eq!(
        decoded,
        vec![GvmWireExternalOperation::from_component_call(
            tx.component_call().clone()
        )]
    );
    assert_eq!(activation.to(), tx.target_entity_id());
    assert_eq!(
        activation.signer(),
        signer.public_key().to_wire_public_key()
    );
    assert_eq!(activation.tag(), ActivationTag::ZERO);
    assert_eq!(
        activation.header().valid_until_block(),
        BlockIndex::new(123)
    );
}

#[tokio::test]
async fn build_signable_activation_uses_provided_tag() {
    let client = test_client();
    let tx = test_activation_payload(test_component_id());
    let signer = test_signer(21);
    let options = ActivationOptions::builder()
        .tag(ActivationTag::new(7))
        .valid_until_block(BlockIndex::new(124))
        .build();

    let activation = client
        .build_signable_activation_with_options(signer.public_key(), &tx, &options)
        .await
        .expect("build signable activation");

    assert_eq!(activation.tag(), ActivationTag::new(7));
}

#[tokio::test]
async fn build_signable_activation_uses_provided_valid_until_block() {
    let client = test_client();
    let tx = test_activation_payload(test_component_id());
    let signer = test_signer(22);
    let options = ActivationOptions::builder()
        .valid_until_block(BlockIndex::new(123))
        .build();

    let activation = client
        .build_signable_activation_with_options(signer.public_key(), &tx, &options)
        .await
        .expect("build signable activation");

    assert_eq!(
        activation.header().valid_until_block(),
        BlockIndex::new(123)
    );
}
