use super::*;

#[test]
fn build_view_payload_produces_correct_wire_format() {
    let client = test_client();
    let view = test_view_payload(test_component_id(), test_entity_id(10));

    let wire_bytes = client
        .build_view_payload(&view)
        .expect("build view payload");
    let decoded: ReadOnlyActivation =
        borsh::from_slice(&wire_bytes.into_bytes()).expect("decode ReadOnlyActivation");

    assert_read_only_activation_matches(&decoded, &view);
}

#[test]
fn build_tx_wire_produces_correct_wire_format() {
    let client = test_client();
    let tx = test_activation_payload(test_component_id(), test_entity_id(20));

    let wire_bytes = client.build_tx_wire(&tx).expect("build tx wire");
    let decoded: ExternalActivation =
        borsh::from_slice(&wire_bytes.into_bytes()).expect("decode ExternalActivation");

    assert_external_activation_matches(&decoded, &tx, client.config());
}
