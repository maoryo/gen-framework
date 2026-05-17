use gen_rpc_client::types::ActivationStatus;
use gen_rpc_wire::DEFAULT_CLIENT_AUTO_VALID_UNTIL_BLOCK_BUFFER_IN_BLOCKS;

use super::*;
use crate::errors::TracePollingError;
use rstest::rstest;
use vm_primitives::EntityId;

const STATUS_PENDING: ActivationStatus = ActivationStatus::Pending;
const STATUS_RUNNING: ActivationStatus = ActivationStatus::Running;

fn activation_info_with_continuations(
    status: ActivationStatus,
    continuations: Vec<ActivationId>,
    events: Vec<gen_rpc_client::types::Event>,
) -> ActivationInfo {
    let mut info = activation_info(status, events);
    info.continuations = continuations;
    info
}

#[tokio::test]
async fn wait_polls_until_terminal_after_pending_and_running() {
    let mock =
        start_mock_with_poll_config(ActivationInfoPollConfig::new(ZERO_POLL_INTERVAL, 3)).await;
    let ok_bytes = borsh::to_vec(&TEST_VIEW_VALUE).expect("borsh result");
    mock.service
        .get_activation
        .push_response(Ok(activation_info(STATUS_PENDING, Vec::new()).into()))
        .await;
    mock.service
        .get_activation
        .push_response(Ok(activation_info(STATUS_RUNNING, Vec::new()).into()))
        .await;
    mock.service
        .get_activation
        .push_response(Ok(terminal_activation_info_with_ok_bytes(ok_bytes).into()))
        .await;

    let outcome = mock
        .client
        .wait(test_activation_id(1))
        .await
        .expect("should wait");

    assert_eq!(
        outcome.result::<u32>().expect("result should decode"),
        TEST_VIEW_VALUE
    );
    assert_eq!(outcome.terminal_info().status, STATUS_SUCCESS);
    assert_eq!(outcome.trace().len(), 1);

    let activation_requests = mock.service.get_activation.take_all_requests().await;
    assert_eq!(activation_requests.len(), 3);
    assert!(
        activation_requests
            .iter()
            .all(|request| request.activation_id() == test_activation_id(1))
    );
}

#[tokio::test]
async fn submit_activation_and_wait_submits_then_returns_raw_result_bytes() {
    let mock =
        start_mock_with_poll_config(ActivationInfoPollConfig::new(ZERO_POLL_INTERVAL, 3)).await;
    let payload = test_activation_payload(test_component_id());
    let signer = test_signer(13);
    let options = ActivationOptions::builder()
        .valid_until_block(BlockIndex::new(456))
        .build();
    let signable_activation = mock
        .client
        .build_signable_activation_with_options(signer.public_key(), &payload, &options)
        .await
        .expect("build signable activation");
    let activation = signer.sign(&signable_activation).expect("sign activation");
    let activation_id = test_activation_id(30);
    let ok_bytes = borsh::to_vec(&TEST_VIEW_VALUE).expect("borsh result");
    mock.service
        .submit_activation
        .push_response(Ok(activation_id))
        .await;
    mock.service
        .get_activation
        .push_response(Ok(activation_info(STATUS_PENDING, Vec::new()).into()))
        .await;
    mock.service
        .get_activation
        .push_response(Ok(activation_info(STATUS_RUNNING, Vec::new()).into()))
        .await;
    mock.service
        .get_activation
        .push_response(Ok(terminal_activation_info_with_ok_bytes(ok_bytes).into()))
        .await;

    let outcome = mock
        .client
        .submit_activation_and_wait(&activation)
        .await
        .expect("should wait for result");
    assert_eq!(
        outcome.result::<u32>().expect("result should decode"),
        TEST_VIEW_VALUE
    );

    let submit_request = mock.service.submit_activation.take_request().await;
    let decoded = decode_submit_request(submit_request);
    assert_gen_external_activation_matches(
        &decoded,
        &payload,
        &signer,
        mock.client.config(),
        &options,
    );

    let activation_requests = mock.service.get_activation.take_all_requests().await;
    assert_eq!(activation_requests.len(), 3);
    assert!(
        activation_requests
            .iter()
            .all(|request| request.activation_id() == activation_id)
    );
}

#[rstest]
#[case::all_defaults(ActivationOptions::default())]
#[case::custom_tag(
    ActivationOptions::builder()
        .tag(ActivationTag::new(77))
        .build()
)]
#[case::custom_valid_until_block(
    ActivationOptions::builder()
        .valid_until_block(BlockIndex::new(9999))
        .build()
)]
#[case::custom_both(
    ActivationOptions::builder()
        .tag(ActivationTag::new(3))
        .valid_until_block(BlockIndex::new(500))
        .build()
)]
#[tokio::test]
async fn sign_and_submit_and_wait_activation_with_options_forwards_options_and_returns_result(
    #[case] options: ActivationOptions,
) {
    let mock =
        start_mock_with_poll_config(ActivationInfoPollConfig::new(ZERO_POLL_INTERVAL, 3)).await;
    let payload = test_activation_payload(test_component_id());
    let signer = test_signer(14);
    let activation_id = test_activation_id(31);
    let ok_bytes = borsh::to_vec(&TEST_VIEW_VALUE).expect("borsh result");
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
        .push_response(Ok(activation_id))
        .await;
    mock.service
        .get_activation
        .push_response(Ok(terminal_activation_info_with_ok_bytes(ok_bytes).into()))
        .await;

    let outcome = mock
        .client
        .sign_and_submit_and_wait_activation_with_options(&signer, &payload, &options)
        .await
        .expect("should submit and wait");
    assert_eq!(
        outcome.result::<u32>().expect("result should decode"),
        TEST_VIEW_VALUE
    );

    let submit_request = mock.service.submit_activation.take_request().await;
    let decoded = decode_submit_request(submit_request);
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
        assert_eq!(
            mock.service.get_current_block_index.request_count().await,
            1
        );
        let _request = mock.service.get_current_block_index.take_request().await;
    } else {
        assert_eq!(
            mock.service.get_current_block_index.request_count().await,
            0
        );
    }
}

#[tokio::test]
async fn wait_errors_when_activation_info_never_appears() {
    let mock =
        start_mock_with_poll_config(ActivationInfoPollConfig::new(ZERO_POLL_INTERVAL, 2)).await;
    mock.service
        .get_activation
        .push_response(Err(gen_rpc_client::activation_not_found_error_object(
            "activation not found",
        )))
        .await;
    mock.service
        .get_activation
        .push_response(Err(gen_rpc_client::activation_not_found_error_object(
            "activation not found",
        )))
        .await;

    let err = mock
        .client
        .wait(test_activation_id(1))
        .await
        .expect_err("should time out");

    assert!(matches!(
        err,
        SdkError::ActivationPolling(ActivationPollingError::ActivationInfoNotAvailable {
            max_attempts: 2,
            ..
        })
    ));
}

#[tokio::test]
async fn wait_errors_when_activation_never_becomes_terminal() {
    let mock =
        start_mock_with_poll_config(ActivationInfoPollConfig::new(ZERO_POLL_INTERVAL, 2)).await;
    mock.service
        .get_activation
        .push_response(Ok(activation_info(STATUS_PENDING, Vec::new()).into()))
        .await;
    mock.service
        .get_activation
        .push_response(Ok(activation_info(STATUS_RUNNING, Vec::new()).into()))
        .await;

    let err = mock
        .client
        .wait(test_activation_id(1))
        .await
        .expect_err("should fail when activation never becomes terminal");

    assert!(matches!(
        err,
        SdkError::ActivationPolling(ActivationPollingError::ActivationNotTerminal {
            max_attempts: 2,
            ..
        })
    ));
}

#[tokio::test]
async fn wait_errors_when_activation_trace_contains_cycle() {
    let mock = start_mock().await;
    let root_activation_id = test_activation_id(1);
    let child_activation_id = test_activation_id(2);
    let root_info =
        activation_info_with_continuations(STATUS_SUCCESS, vec![child_activation_id], Vec::new());
    let child_info =
        activation_info_with_continuations(STATUS_SUCCESS, vec![root_activation_id], Vec::new());
    mock.service
        .get_activation
        .push_response(Ok(root_info.into()))
        .await;
    mock.service
        .get_activation
        .push_response(Ok(child_info.into()))
        .await;

    let err = mock
        .client
        .wait(root_activation_id)
        .await
        .expect_err("should detect cycle");

    assert!(matches!(
        err,
        SdkError::TracePolling(TracePollingError::ActivationCycleDetected { .. })
    ));
}

#[tokio::test]
async fn wait_errors_when_no_terminal_result_event_exists() {
    let mock = start_mock().await;
    mock.service
        .get_activation
        .push_response(Ok(activation_info(STATUS_SUCCESS, Vec::new()).into()))
        .await;

    let err = mock
        .client
        .wait(test_activation_id(1))
        .await
        .expect_err("should fail without result event");

    assert!(matches!(
        err,
        SdkError::TracePolling(TracePollingError::NoRootActivationResult)
    ));
}

#[tokio::test]
async fn wait_errors_when_multiple_terminal_result_events_exist() {
    let mock = start_mock().await;
    let root_activation_id = test_activation_id(1);
    let left_child_activation_id = test_activation_id(2);
    let right_child_activation_id = test_activation_id(3);
    let root_info = activation_info_with_continuations(
        STATUS_SUCCESS,
        vec![left_child_activation_id, right_child_activation_id],
        Vec::new(),
    );
    let left_ok_bytes = borsh::to_vec(&TEST_VIEW_VALUE).expect("borsh result");
    let right_ok_bytes = borsh::to_vec(&TEST_VIEW_VALUE).expect("borsh result");
    mock.service
        .get_activation
        .push_response(Ok(root_info.into()))
        .await;
    mock.service
        .get_activation
        .push_response(Ok(
            terminal_activation_info_with_ok_bytes(left_ok_bytes).into()
        ))
        .await;
    mock.service
        .get_activation
        .push_response(Ok(
            terminal_activation_info_with_ok_bytes(right_ok_bytes).into()
        ))
        .await;

    let err = mock
        .client
        .wait(root_activation_id)
        .await
        .expect_err("should fail with multiple terminal results");

    assert!(matches!(
        err,
        SdkError::TracePolling(TracePollingError::TooManyActivationResults { expected: 1, .. })
    ));
}

#[tokio::test]
async fn wait_prefers_unique_terminal_result_on_root_target() {
    let mock = start_mock().await;
    let root_activation_id = test_activation_id(1);
    let external_activation_id = test_activation_id(2);
    let resumed_root_activation_id = test_activation_id(3);
    let root_target = EntityId::from_bytes([7; 32]);
    let external_target = EntityId::from_bytes([9; 32]);

    let mut root_info = activation_info_with_continuations(
        STATUS_SUCCESS,
        vec![external_activation_id, resumed_root_activation_id],
        Vec::new(),
    );
    root_info.to = root_target;

    let external_ok_bytes = borsh::to_vec(&TEST_VIEW_VALUE).expect("borsh result");
    let mut external_info = terminal_activation_info_with_ok_bytes(external_ok_bytes);
    external_info.to = external_target;

    let resumed_ok_bytes = borsh::to_vec(&(TEST_VIEW_VALUE + 1)).expect("borsh result");
    let mut resumed_root_info = terminal_activation_info_with_ok_bytes(resumed_ok_bytes);
    resumed_root_info.to = root_target;

    mock.service
        .get_activation
        .push_response(Ok(root_info.into()))
        .await;
    mock.service
        .get_activation
        .push_response(Ok(external_info.into()))
        .await;
    mock.service
        .get_activation
        .push_response(Ok(resumed_root_info.into()))
        .await;

    let outcome = mock
        .client
        .wait(root_activation_id)
        .await
        .expect("should prefer the resumed root-side result");

    assert_eq!(
        outcome.result::<u32>().expect("result should decode"),
        TEST_VIEW_VALUE + 1
    );
}
