use super::*;
use gen_activation_wire::decode_gvm_external_operations_payload;
use gen_rpc_wire::GvmWireExternalOperation;
use vm_primitives::BlockIndex;
use vm_primitives::external_activation::ActivationTag;

#[test]
fn build_view_payload_produces_correct_wire_format() {
    let client = test_client();
    let view = test_view_payload(test_component_id(), test_entity_id(10));

    let wire_bytes = client
        .build_view_payload(&view)
        .expect("build view payload");
    let decoded: GenReadOnlyActivation =
        borsh::from_slice(&wire_bytes.into_bytes()).expect("decode GenReadOnlyActivation");

    assert_read_only_activation_matches(&decoded, &view);
}

#[test]
fn build_signable_activation_produces_component_call_wire_format() {
    let client = test_client();
    let tx = test_activation_payload(test_component_id());
    let signer = test_signer(20);

    let activation = client
        .build_signable_activation(signer.public_key(), &tx)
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
}

#[test]
fn build_signable_activation_uses_provided_tag() {
    let client = test_client();
    let tx = test_activation_payload(test_component_id());
    let signer = test_signer(21);
    let options = ActivationOptions::builder()
        .tag(ActivationTag::new(7))
        .build();

    let activation = client
        .build_signable_activation_with_options(signer.public_key(), &tx, &options)
        .expect("build signable activation");

    assert_eq!(activation.tag(), ActivationTag::new(7));
}

#[test]
fn build_signable_activation_uses_provided_valid_until_block() {
    let client = test_client();
    let tx = test_activation_payload(test_component_id());
    let signer = test_signer(22);
    let options = ActivationOptions::builder()
        .valid_until_block(BlockIndex::new(123))
        .build();

    let activation = client
        .build_signable_activation_with_options(signer.public_key(), &tx, &options)
        .expect("build signable activation");

    assert_eq!(
        activation.header().valid_until_block(),
        BlockIndex::new(123)
    );
}
