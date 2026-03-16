use super::*;

#[tokio::test]
async fn view_returns_bytes_and_records_request() {
    let mock = start_mock().await;
    let payload = test_view_payload(test_component_id(), test_entity_id(10));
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
    let payload = test_simulation_payload(test_component_id(), test_entity_id(11));
    let expected = test_simulate_response();
    mock.service
        .simulate_activation
        .push_response(Ok(expected.clone()))
        .await;

    let result = mock
        .client
        .simulate_activation(&payload, Some(TEST_SIMULATION_BLOCK_INDEX.into()))
        .await
        .expect("should succeed");
    assert_eq!(result, expected);

    let request = mock.service.simulate_activation.take_request().await;
    let (decoded, block_index) = decode_simulate_request(request);
    assert_external_activation_matches(&decoded, &payload, mock.client.config());
    assert_eq!(block_index, Some(TEST_SIMULATION_BLOCK_INDEX.into()));
}

#[tokio::test]
async fn submit_activation_returns_id_and_records_request() {
    let mock = start_mock().await;
    let payload = test_activation_payload(test_component_id(), test_entity_id(12));
    let expected = test_activation_id(20);
    mock.service
        .submit_activation
        .push_response(Ok(expected))
        .await;

    let result = mock
        .client
        .submit_activation(&payload)
        .await
        .expect("should succeed");
    assert_eq!(result, expected);

    let request = mock.service.submit_activation.take_request().await;
    let decoded = decode_submit_request(request);
    assert_external_activation_matches(&decoded, &payload, mock.client.config());
}

#[tokio::test]
async fn get_activation_returns_some_and_records_request() {
    let mock = start_mock().await;
    let activation_id = test_activation_id(31);
    let info = activation_info(STATUS_SUCCESS, Vec::new());
    mock.service
        .get_activation
        .push_response(Ok(Some(info)))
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
    mock.service.get_activation.push_response(Ok(None)).await;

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
async fn get_entity_returns_response_and_records_request() {
    let mock = start_mock().await;
    let entity_id = test_entity_id(40);
    let expected = GetEntityResponse::new(test_owner(), vec![test_component_id()]);
    mock.service
        .get_entity
        .push_response(Ok(expected.clone()))
        .await;

    let result = mock
        .client
        .get_entity(entity_id)
        .await
        .expect("should succeed");
    assert_eq!(result.components, expected.components);
    assert_eq!(result.owner, expected.owner);

    let request = mock.service.get_entity.take_request().await;
    assert_eq!(request.entity_id(), entity_id);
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
async fn get_block_returns_response_and_records_request() {
    let mock = start_mock().await;
    let expected = test_closed_block(TEST_CURRENT_BLOCK_INDEX);
    mock.service
        .get_block
        .push_response(Ok(expected.clone()))
        .await;

    let result = mock
        .client
        .get_block(TEST_CURRENT_BLOCK_INDEX.into())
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
        .push_response(Ok(expected.clone()))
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

#[tokio::test]
async fn entity_faucet_returns_activation_id_and_records_request() {
    let mock = start_mock().await;
    let entity_id = test_entity_id(60);
    let expected = test_activation_id(61);
    mock.service.entity_faucet.push_response(Ok(expected)).await;

    let result = mock
        .client
        .entity_faucet(entity_id)
        .await
        .expect("should succeed");
    assert_eq!(result, expected);

    let request = mock.service.entity_faucet.take_request().await;
    assert_eq!(request.entity_id(), entity_id);
}

#[tokio::test]
async fn fund_account_returns_bool_and_records_request() {
    let mock = start_mock().await;
    let entity_id = test_entity_id(62);
    let amount: Amount = TEST_FUND_AMOUNT.into();
    mock.service.fund_account.push_response(Ok(true)).await;

    let result = mock
        .client
        .fund_account(entity_id, amount)
        .await
        .expect("should succeed");
    assert!(result);

    let request = mock.service.fund_account.take_request().await;
    assert_eq!(request.entity_id(), entity_id);
    assert_eq!(request.amount(), amount);
}

#[tokio::test]
async fn reset_state_returns_bool_and_records_call() {
    let mock = start_mock().await;
    mock.service.reset_state.push_response(Ok(true)).await;

    let result = mock.client.reset_state().await.expect("should succeed");
    assert!(result);

    mock.service.reset_state.take_request().await;
}
