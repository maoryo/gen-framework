use super::*;
use crate::test_utils::MockEddsaSigner;
use ecalls::types::ACCOUNT_CREATE_ENTITY_WITH_ID_FUNC;
use gen_activation_wire::decode_gvm_external_operations_payload;
use gen_rpc_wire::DEFAULT_CLIENT_AUTO_VALID_UNTIL_BLOCK_BUFFER_IN_BLOCKS;
use rpc_types::RPC_PROTOCOL_VERSION;
use rstest::rstest;
use vm_primitives::external_activation::ActivationTag;
use vm_primitives::{BlockIndex, EntityId};

/// FT holder fire-and-forget transfer method name.
const TRANSFER_METHOD: &str = "transfer";
/// FT holder transfer-with-confirmation method name.
const TRANSFER_WITH_CONFIRMATION_METHOD: &str = "transfer_with_confirmation";

#[test]
fn client_config_builder_defaults_include_protocol_version_header() {
    let config = ClientConfig::builder().build();

    assert_eq!(
        config
            .headers()
            .get(rpc_types::RPC_PROTOCOL_VERSION_HEADER_NAME),
        Some(&RPC_PROTOCOL_VERSION.to_string())
    );
}

#[test]
fn caller_provided_rpc_config_can_override_protocol_version_header() {
    let config = ClientConfig::builder()
        .build()
        .with_header(rpc_types::RPC_PROTOCOL_VERSION_HEADER_NAME, "99.0.0");

    assert_eq!(
        config
            .headers()
            .get(rpc_types::RPC_PROTOCOL_VERSION_HEADER_NAME),
        Some(&"99.0.0".to_string())
    );
}

#[test]
fn json_rpc_client_config_without_default_headers_uses_header_less_rpc_config() {
    let config = json_rpc_client_config_without_default_headers("https://devnet.example");

    assert_eq!(config.server_url(), "https://devnet.example");
    assert!(config.headers().is_empty());
}

#[tokio::test]
async fn get_version_returns_response_and_records_request() {
    let mock = start_mock().await;
    let expected = GetVersionResponse::new("0.9.0".to_owned(), RPC_PROTOCOL_VERSION.to_owned());
    mock.service
        .get_version
        .push_response(Ok(expected.clone()))
        .await;

    let result = mock.client.get_version().await.expect("should succeed");
    assert_eq!(result, expected);

    let _request = mock.service.get_version.take_request().await;
}

#[tokio::test]
async fn view_returns_bytes_and_records_request() {
    let mock = start_mock().await;
    let payload = test_view_payload(test_component_id(), GvmAccount::from(test_entity_id(10)));
    mock.service
        .view
        .push_response(Ok(test_view_result()))
        .await;

    let result = mock.client.view(&payload).await.expect("should succeed");
    assert_eq!(result, TEST_VIEW_RESULT_BYTES);

    let request = mock.service.view.take_request().await;
    let decoded = decode_view_request(request);
    assert_read_only_activation_matches(&decoded, &payload);
}

#[tokio::test]
async fn simulate_activation_returns_response_and_records_request() {
    let mock = start_mock().await;
    let payload = test_simulation_payload(test_component_id());
    let signer = test_signer(11);
    let expected = test_simulate_response();
    mock.service
        .get_current_block_index
        .push_response(Ok(GetCurrentBlockIndexResponse::new(
            TEST_CURRENT_BLOCK_INDEX.into(),
        )))
        .await;
    mock.service
        .simulate_activation
        .push_response(Ok(expected.clone()))
        .await;

    let options = ActivationOptions::default();
    let result = mock
        .client
        .simulate_activation_with_options(
            &payload,
            signer.public_key(),
            Some(TEST_SIMULATION_BLOCK_INDEX.into()),
            &options,
        )
        .await
        .expect("should succeed");
    assert_eq!(result, expected);

    let request = mock.service.simulate_activation.take_request().await;
    let (decoded, block_index) = decode_simulate_request(request);
    assert_external_activation_matches_with_valid_until_block(
        &decoded,
        &payload,
        signer.public_key(),
        mock.client.config(),
        &options,
        BlockIndex::new(TEST_CURRENT_BLOCK_INDEX)
            .saturating_add(DEFAULT_CLIENT_AUTO_VALID_UNTIL_BLOCK_BUFFER_IN_BLOCKS),
    );
    assert_eq!(block_index, Some(TEST_SIMULATION_BLOCK_INDEX.into()));
    let _request = mock.service.get_current_block_index.take_request().await;
}

#[rstest]
#[case::all_defaults(ActivationOptions::default())]
#[case::custom_tag(ActivationOptions::builder().tag(ActivationTag::new(42)).build())]
#[case::custom_valid_until_block(
    ActivationOptions::builder()
        .valid_until_block(BlockIndex::new(4242))
        .build()
)]
#[case::custom_both(
    ActivationOptions::builder()
        .tag(ActivationTag::new(7))
        .valid_until_block(BlockIndex::new(999))
        .build()
)]
#[tokio::test]
async fn sign_and_submit_activation_with_options_forwards_all_fields(
    #[case] options: ActivationOptions,
) {
    let mock = start_mock().await;
    let payload = test_activation_payload(test_component_id());
    let signer = test_signer(19);
    let expected_id = test_activation_id(25);
    if options.valid_until_block().is_none() {
        mock.service
            .get_current_block_index
            .push_response(Ok(GetCurrentBlockIndexResponse::new(
                TEST_CURRENT_BLOCK_INDEX.into(),
            )))
            .await;
    }
    mock.service
        .submit_activation
        .push_response(Ok(expected_id))
        .await;

    let result = mock
        .client
        .sign_and_submit_activation_with_options(&signer, &payload, &options)
        .await
        .expect("should succeed");
    assert_eq!(result, expected_id);

    let request = mock.service.submit_activation.take_request().await;
    let decoded = decode_submit_request(request);
    let expected_valid_until_block = options.valid_until_block().unwrap_or_else(|| {
        BlockIndex::new(TEST_CURRENT_BLOCK_INDEX)
            .saturating_add(DEFAULT_CLIENT_AUTO_VALID_UNTIL_BLOCK_BUFFER_IN_BLOCKS)
    });
    assert_gen_external_activation_matches_with_valid_until_block(
        &decoded,
        &payload,
        &signer,
        mock.client.config(),
        &options,
        expected_valid_until_block,
    );
    if options.valid_until_block().is_none() {
        let _request = mock.service.get_current_block_index.take_request().await;
    } else {
        assert_eq!(
            mock.service.get_current_block_index.request_count().await,
            0
        );
    }
}

#[tokio::test]
async fn submit_activation_returns_id_and_records_request() {
    let mock = start_mock().await;
    let payload = test_activation_payload(test_component_id());
    let signer = test_signer(12);
    let options = ActivationOptions::builder()
        .valid_until_block(BlockIndex::new(888))
        .build();
    let signable_activation = mock
        .client
        .build_signable_activation_with_options(signer.public_key(), &payload, &options)
        .await
        .expect("build signable activation");
    let activation = signer.sign(&signable_activation).expect("sign activation");
    let expected = test_activation_id(20);
    mock.service
        .submit_activation
        .push_response(Ok(expected))
        .await;

    let result = mock
        .client
        .submit_activation(&activation)
        .await
        .expect("should succeed");
    assert_eq!(result, expected);

    let request = mock.service.submit_activation.take_request().await;
    let decoded = decode_submit_request(request);
    assert_gen_external_activation_matches(
        &decoded,
        &payload,
        &signer,
        mock.client.config(),
        &options,
    );
}

#[tokio::test]
async fn byo_external_signer_flow_submits_correctly_signed_activation() {
    let mock = start_mock().await;
    let payload = test_activation_payload(test_component_id());
    let options = ActivationOptions::builder()
        .valid_until_block(BlockIndex::new(777))
        .build();
    let expected_id = test_activation_id(33);
    mock.service
        .submit_activation
        .push_response(Ok(expected_id))
        .await;

    // External oracle holds the private key; the SDK only sees its 32-byte pubkey.
    let oracle = MockEddsaSigner::from_secret_bytes(&[46u8; 32]);
    let kms_pubkey_bytes: [u8; GenPublicKey::KEY_LEN_IN_BYTES] = oracle.public_key().to_bytes();

    // Step 1: derive a pubkey-only handle from raw bytes.
    let pubkey = GenPublicKey::from_bytes(&kms_pubkey_bytes).expect("public key from bytes");
    assert_eq!(&pubkey, oracle.public_key());

    // Step 2: build the unsigned activation from pubkey alone.
    let signable = mock
        .client
        .build_signable_activation_with_options(&pubkey, &payload, &options)
        .await
        .expect("build signable activation");

    // Step 3: extract the canonical 82-byte pre-image.
    let preimage = signable.signable_buffer();
    assert_eq!(preimage.as_ref().len(), 82);

    // Step 4: hand the pre-image to the oracle (async; mirrors a real KMS call).
    let signature = oracle
        .sign_bytes(preimage.as_ref())
        .await
        .expect("oracle sign");

    // Step 5: attach the externally-produced signature.
    let signed = signable.into_signed(signature).expect("attach signature");

    // Step 6: submit through the SDK.
    let activation_id = mock
        .client
        .submit_activation(&signed)
        .await
        .expect("submit activation");
    assert_eq!(activation_id, expected_id);

    // The wire bytes the SDK submitted must verify against the externally-
    // produced signature using the SDK's verification path.
    let request = mock.service.submit_activation.take_request().await;
    let decoded = decode_submit_request(request);
    GenSigner::verify(
        &pubkey,
        decoded.signable_buffer().as_ref(),
        decoded.signature(),
    )
    .expect("submitted signature must verify against the BYO pubkey");
}

#[tokio::test]
async fn create_account_returns_id_and_records_request() {
    let mock = start_mock().await;
    let entity_id = test_entity_id(90);
    let expected = test_activation_id(91);
    mock.service
        .get_current_block_index
        .push_response(Ok(GetCurrentBlockIndexResponse::new(
            TEST_CURRENT_BLOCK_INDEX.into(),
        )))
        .await;
    mock.service
        .submit_activation
        .push_response(Ok(expected))
        .await;

    let result = mock
        .client
        .create_account(entity_id.into())
        .await
        .expect("should succeed");
    assert_eq!(result, expected);

    let request = mock.service.submit_activation.take_request().await;
    let decoded = decode_submit_request(request);
    let faucet_entity = gen_reserved_entities::faucet::entity_id();
    let faucet_signer = GenSigner::from_private_key_bytes(&faucet::private_key().to_bytes())
        .expect("valid faucet signer");

    assert_eq!(decoded.to(), faucet_entity);
    assert_eq!(
        decoded.signer(),
        faucet_signer.public_key().to_wire_public_key()
    );
    GenSigner::verify(
        faucet_signer.public_key(),
        decoded.signable_buffer().as_ref(),
        decoded.signature(),
    )
    .expect("faucet activation should be signed by faucet signer");
    let config = mock.client.config();
    assert_eq!(decoded.header().version().as_u8(), config.version());
    assert_eq!(decoded.header().chain_id().as_u32(), config.chain_id());
    assert_eq!(
        decoded.header().valid_until_block(),
        BlockIndex::new(TEST_CURRENT_BLOCK_INDEX)
            .saturating_add(DEFAULT_CLIENT_AUTO_VALID_UNTIL_BLOCK_BUFFER_IN_BLOCKS)
    );
    assert_eq!(
        decoded.header().payload_encoding_version().as_u8(),
        config.payload_encoding_version()
    );

    let operations = decode_gvm_external_operations_payload(decoded.operations_payload())
        .expect("decode faucet operations");
    assert_eq!(operations.len(), 1);
    let operation = &operations[0];
    assert_eq!(
        operation.target_header(),
        *GvmComponentId::account_for(faucet_entity).header()
    );
    assert_eq!(
        operation.payload().function_call().entry_point,
        ACCOUNT_CREATE_ENTITY_WITH_ID_FUNC
    );
    let created_entity: EntityId =
        borsh::from_slice(operation.payload().function_call().input.as_ref())
            .expect("decode created entity id");
    assert_eq!(created_entity, entity_id);
    let _request = mock.service.get_current_block_index.take_request().await;
}

#[tokio::test]
async fn faucet_transfer_default_signs_with_faucet_key_and_targets_fire_and_forget_transfer() {
    let mock = start_mock().await;
    let recipient = test_entity_id(101);
    let expected = test_activation_id(102);
    mock.service
        .get_current_block_index
        .push_response(Ok(GetCurrentBlockIndexResponse::new(
            TEST_CURRENT_BLOCK_INDEX.into(),
        )))
        .await;
    mock.service
        .submit_activation
        .push_response(Ok(expected))
        .await;

    let faucet_entity = gen_reserved_entities::faucet::entity_id();
    let amount = AmountInSubunits::new(1_000);
    let options = TransferOptions::builder().build();
    let result = mock
        .client
        .faucet(recipient.into(), amount, options)
        .await
        .expect("should succeed");
    assert_eq!(result, expected);

    let request = mock.service.submit_activation.take_request().await;
    let decoded = decode_submit_request(request);
    let faucet_signer = GenSigner::from_private_key_bytes(&faucet::private_key().to_bytes())
        .expect("valid faucet signer");

    assert_eq!(
        decoded.to(),
        faucet_entity,
        "transfer activation must be addressed to the faucet (sender)"
    );
    assert_eq!(
        decoded.signer(),
        faucet_signer.public_key().to_wire_public_key()
    );
    GenSigner::verify(
        faucet_signer.public_key(),
        decoded.signable_buffer().as_ref(),
        decoded.signature(),
    )
    .expect("faucet transfer activation should be signed by the faucet signer");

    let operations = decode_gvm_external_operations_payload(decoded.operations_payload())
        .expect("decode faucet operations");
    assert_eq!(operations.len(), 1);
    let operation = &operations[0];
    assert_eq!(
        operation.payload().function_call().entry_point,
        TRANSFER_METHOD,
    );
    let (encoded_amount, _recipient_holder): (AmountInSubunits, GvmComponentId) =
        borsh::from_slice(operation.payload().function_call().input.as_ref())
            .expect("decode transfer args");
    assert_eq!(
        encoded_amount, amount,
        "encoded amount must match the explicit `amount` argument"
    );
    let _request = mock.service.get_current_block_index.take_request().await;
}

#[tokio::test]
async fn faucet_rejects_amount_above_per_request_limit_without_calling_rpc() {
    let mock = start_mock().await;
    let recipient = test_entity_id(105);
    let amount = AmountInSubunits::new(faucet::FAUCET_MAX_REQUEST_SUBUNITS + 1);
    let options = TransferOptions::builder().build();

    let err = mock
        .client
        .faucet(recipient.into(), amount, options)
        .await
        .expect_err("faucet must reject amounts above the per-request limit");

    match err {
        SdkError::FaucetAmountExceedsLimit { requested, limit } => {
            assert_eq!(requested, faucet::FAUCET_MAX_REQUEST_SUBUNITS + 1);
            assert_eq!(limit, faucet::FAUCET_MAX_REQUEST_SUBUNITS);
        }
        other => panic!("expected FaucetAmountExceedsLimit, got {other:?}"),
    }

    assert_eq!(
        mock.service.submit_activation.request_count().await,
        0,
        "client must reject the faucet request before sending any RPC"
    );
}

#[tokio::test]
async fn faucet_transfer_with_confirmation_targets_confirmation_method() {
    let mock = start_mock().await;
    let recipient = test_entity_id(103);
    let expected = test_activation_id(104);
    mock.service
        .get_current_block_index
        .push_response(Ok(GetCurrentBlockIndexResponse::new(
            TEST_CURRENT_BLOCK_INDEX.into(),
        )))
        .await;
    mock.service
        .submit_activation
        .push_response(Ok(expected))
        .await;

    let amount = AmountInSubunits::new(1_000);
    let options = TransferOptions::builder().with_confirmation(true).build();
    let activation_id = mock
        .client
        .faucet(recipient.into(), amount, options)
        .await
        .expect("should succeed");
    assert_eq!(
        activation_id, expected,
        "faucet should return the queued activation id from the RPC response"
    );

    let request = mock.service.submit_activation.take_request().await;
    let decoded = decode_submit_request(request);
    let operations = decode_gvm_external_operations_payload(decoded.operations_payload())
        .expect("decode faucet operations");
    assert_eq!(operations.len(), 1);
    assert_eq!(
        operations[0].payload().function_call().entry_point,
        TRANSFER_WITH_CONFIRMATION_METHOD,
    );
    let (encoded_amount, _recipient_holder): (AmountInSubunits, GvmComponentId) =
        borsh::from_slice(operations[0].payload().function_call().input.as_ref())
            .expect("decode transfer args");
    assert_eq!(
        encoded_amount, amount,
        "encoded amount must match the explicit `amount` argument"
    );
    let _request = mock.service.get_current_block_index.take_request().await;
}

#[tokio::test]
async fn get_activation_returns_some_and_records_request() {
    let mock = start_mock().await;
    let activation_id = test_activation_id(31);
    let info = activation_info(STATUS_SUCCESS, Vec::new());
    mock.service
        .get_activation
        .push_response(Ok(info.into()))
        .await;

    let result = mock
        .client
        .get_activation(activation_id)
        .await
        .expect("should succeed");
    assert_eq!(
        result.expect("activation should exist").status,
        STATUS_SUCCESS
    );

    let request = mock.service.get_activation.take_request().await;
    assert_eq!(request.activation_id(), activation_id);
}

#[tokio::test]
async fn get_activation_returns_none_and_records_request() {
    let mock = start_mock().await;
    let activation_id = test_activation_id(32);
    mock.service
        .get_activation
        .push_response(Err(gen_rpc_client::activation_not_found_error_object(
            "activation not found",
        )))
        .await;

    let result = mock
        .client
        .get_activation(activation_id)
        .await
        .expect("should succeed");
    assert!(result.is_none());

    let request = mock.service.get_activation.take_request().await;
    assert_eq!(request.activation_id(), activation_id);
}

#[tokio::test]
async fn get_account_returns_response_and_records_request() {
    let mock = start_mock().await;
    let entity_id = test_entity_id(40);
    let expected = GetAccountResponse::new(test_owner(), vec![test_component_id()]);
    mock.service
        .get_account
        .push_response(Ok(expected.clone()))
        .await;

    let result = mock
        .client
        .get_account(entity_id.into())
        .await
        .expect("should succeed");
    assert_eq!(result.components, expected.components);
    assert_eq!(result.owner, expected.owner);

    let request = mock.service.get_account.take_request().await;
    assert_eq!(request.account().entity_id(), entity_id);
}

#[tokio::test]
async fn get_balance_returns_amount_and_records_request() {
    let mock = start_mock().await;
    let entity_id = test_entity_id(41);
    mock.service
        .get_balance
        .push_response(Ok(123_u64.into()))
        .await;

    let result = mock
        .client
        .get_balance(entity_id.into())
        .await
        .expect("should succeed");
    assert_eq!(u128::from(result), 123);

    let request = mock.service.get_balance.take_request().await;
    assert_eq!(request.account().entity_id(), entity_id);
}

#[tokio::test]
async fn get_balances_returns_response_and_records_request() {
    let mock = start_mock().await;
    let entity_id = test_entity_id(42);
    let contract = test_contract();
    let expected =
        GetBalancesResponse::new(BTreeMap::from_iter([(contract, Amount::from(77_u64))]));
    mock.service
        .get_balances
        .push_response(Ok(expected.clone()))
        .await;

    let result = mock
        .client
        .get_balances(entity_id.into())
        .await
        .expect("should succeed");
    assert_eq!(result.balances, expected.balances);

    let request = mock.service.get_balances.take_request().await;
    assert_eq!(request.account().entity_id(), entity_id);
}

#[tokio::test]
async fn get_current_block_index_returns_response_and_records_request() {
    let mock = start_mock().await;
    let expected = GetCurrentBlockIndexResponse::new(TEST_CURRENT_BLOCK_INDEX.into());
    mock.service
        .get_current_block_index
        .push_response(Ok(expected.clone()))
        .await;

    let result = mock
        .client
        .get_current_block_index()
        .await
        .expect("should succeed");
    assert_eq!(result.block_index(), expected.block_index());

    let _request = mock.service.get_current_block_index.take_request().await;
}

#[tokio::test]
async fn get_fresh_valid_until_block_retries_when_finalized_block_cache_is_not_ready() {
    let mock = start_mock().await;
    mock.service
        .get_current_block_index
        .push_response(Err(jsonrpsee::types::ErrorObjectOwned::owned(
            -32_000,
            "latest finalized block index is not cached yet",
            None::<()>,
        )))
        .await;
    mock.service
        .get_current_block_index
        .push_response(Ok(GetCurrentBlockIndexResponse::new(
            TEST_CURRENT_BLOCK_INDEX.into(),
        )))
        .await;

    let result = mock
        .client
        .get_fresh_valid_until_block()
        .await
        .expect("should succeed after retry");

    assert_eq!(
        result,
        BlockIndex::new(TEST_CURRENT_BLOCK_INDEX)
            .saturating_add(DEFAULT_CLIENT_AUTO_VALID_UNTIL_BLOCK_BUFFER_IN_BLOCKS)
    );
    let requests = mock
        .service
        .get_current_block_index
        .take_all_requests()
        .await;
    assert_eq!(requests.len(), 2);
}

#[tokio::test]
async fn get_block_returns_response_and_records_request() {
    let mock = start_mock().await;
    let expected = test_closed_block(TEST_CURRENT_BLOCK_INDEX);
    mock.service
        .get_block
        .push_response(Ok(gen_rpc_client::types::GetBlockResponse::from(
            expected.clone(),
        )))
        .await;

    let result = mock
        .client
        .get_block(TEST_CURRENT_BLOCK_INDEX)
        .await
        .expect("should succeed");
    assert_eq!(result, expected);

    let request = mock.service.get_block.take_request().await;
    assert_eq!(request.block_index(), &TEST_CURRENT_BLOCK_INDEX.into());
}

#[tokio::test]
async fn get_component_returns_response_and_records_request() {
    let mock = start_mock().await;
    let component_id = test_component_id();
    let expected = test_component_response(component_id);
    mock.service
        .get_component
        .push_response(Ok(expected.clone()))
        .await;

    let result = mock
        .client
        .get_component(component_id)
        .await
        .expect("should succeed");
    assert_eq!(result.component_id, expected.component_id);
    assert_eq!(result.owner, expected.owner);

    let request = mock.service.get_component.take_request().await;
    assert_eq!(request.component_id(), &component_id);
}

#[tokio::test]
async fn get_storage_at_returns_response_and_records_request() {
    let mock = start_mock().await;
    let component_id = test_component_id_as_component_id();
    let key = test_storage_key(5);
    let expected = Some(test_storage_value());
    mock.service
        .get_storage_at
        .push_response(Ok(expected.clone()))
        .await;

    let result = mock
        .client
        .get_storage_at(component_id.clone(), key)
        .await
        .expect("should succeed");
    assert_eq!(result, expected);

    let request = mock.service.get_storage_at.take_request().await;
    assert_eq!(request.component_id(), &component_id);
    assert_eq!(request.key(), &key);
}

#[tokio::test]
async fn get_contract_returns_response_and_records_request() {
    let mock = start_mock().await;
    let contract = test_contract();
    let expected = test_contract_response();
    mock.service
        .get_contract
        .push_response(Ok(expected.clone()))
        .await;

    let result = mock
        .client
        .get_contract(contract)
        .await
        .expect("should succeed");
    assert_eq!(result.abis, expected.abis);
    assert_eq!(result.details.owner, expected.details.owner);
    assert_eq!(
        result.details.contract_code_id,
        expected.details.contract_code_id,
    );

    let request = mock.service.get_contract.take_request().await;
    assert_eq!(request.contract(), &contract);
}

#[tokio::test]
async fn get_abi_by_contract_id_returns_response_and_records_request() {
    let mock = start_mock().await;
    let contract = test_contract();
    let expected = GetAbiByContractIdResponse::new(vec![test_abi()]);
    mock.service
        .get_abi_by_contract_id
        .push_response(Ok(expected.clone()))
        .await;

    let result = mock
        .client
        .get_abi_by_contract_id(contract)
        .await
        .expect("should succeed");
    assert_eq!(result.abis, expected.abis);

    let request = mock.service.get_abi_by_contract_id.take_request().await;
    assert_eq!(request.contract(), &contract);
}

#[tokio::test]
async fn get_abi_by_contract_code_id_returns_response_and_records_request() {
    let mock = start_mock().await;
    let contract_code_id = test_contract_code_id();
    let expected = GetAbiByContractCodeIdResponse::new(vec![test_abi()]);
    mock.service
        .get_abi_by_contract_code_id
        .push_response(Ok(expected.clone()))
        .await;

    let result = mock
        .client
        .get_abi_by_contract_code_id(contract_code_id)
        .await
        .expect("should succeed");
    assert_eq!(result.abis, expected.abis);

    let request = mock
        .service
        .get_abi_by_contract_code_id
        .take_request()
        .await;
    assert_eq!(request.contract_code_id(), &contract_code_id);
}

#[tokio::test]
async fn get_trace_returns_response_and_records_request() {
    let mock = start_mock().await;
    let trace_id = test_trace_id(50);
    let expected = test_trace_info();
    mock.service
        .get_trace
        .push_response(Ok(gen_rpc_client::types::GetTraceResponse::from(
            expected.clone(),
        )))
        .await;

    let result = mock
        .client
        .get_trace(trace_id)
        .await
        .expect("should succeed");
    assert_eq!(result, expected);

    let request = mock.service.get_trace.take_request().await;
    assert_eq!(request.trace_id(), trace_id);
}
