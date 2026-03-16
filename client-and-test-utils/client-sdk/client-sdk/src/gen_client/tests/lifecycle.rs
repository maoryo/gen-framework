use super::*;

const STATUS_PENDING: &str = "pending";
const STATUS_RUNNING: &str = "running";

fn activation_info_with_continuations(
    status: &str,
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
        .push_response(Ok(Some(activation_info(STATUS_PENDING, Vec::new()))))
        .await;
    mock.service
        .get_activation
        .push_response(Ok(Some(activation_info(STATUS_RUNNING, Vec::new()))))
        .await;
    mock.service
        .get_activation
        .push_response(Ok(Some(terminal_activation_info_with_ok_bytes(ok_bytes))))
        .await;

    let outcome: TraceOutcome<u32> = mock
        .client
        .wait(test_activation_id(1))
        .await
        .expect("should decode");

    assert_eq!(*outcome.result(), TEST_VIEW_VALUE);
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
async fn submit_activation_and_wait_submits_then_decodes_result() {
    let mock =
        start_mock_with_poll_config(ActivationInfoPollConfig::new(ZERO_POLL_INTERVAL, 3)).await;
    let payload = test_activation_payload(test_component_id(), test_entity_id(13));
    let activation_id = test_activation_id(30);
    let ok_bytes = borsh::to_vec(&TEST_VIEW_VALUE).expect("borsh result");
    mock.service
        .submit_activation
        .push_response(Ok(activation_id))
        .await;
    mock.service
        .get_activation
        .push_response(Ok(Some(activation_info(STATUS_PENDING, Vec::new()))))
        .await;
    mock.service
        .get_activation
        .push_response(Ok(Some(activation_info(STATUS_RUNNING, Vec::new()))))
        .await;
    mock.service
        .get_activation
        .push_response(Ok(Some(terminal_activation_info_with_ok_bytes(ok_bytes))))
        .await;

    let outcome: TraceOutcome<u32> = mock
        .client
        .submit_activation_and_wait(&payload)
        .await
        .expect("should decode result");
    assert_eq!(*outcome.result(), TEST_VIEW_VALUE);

    let submit_request = mock.service.submit_activation.take_request().await;
    let decoded = decode_submit_request(submit_request);
    assert_external_activation_matches(&decoded, &payload, mock.client.config());

    let activation_requests = mock.service.get_activation.take_all_requests().await;
    assert_eq!(activation_requests.len(), 3);
    assert!(
        activation_requests
            .iter()
            .all(|request| request.activation_id() == activation_id)
    );
}

#[tokio::test]
async fn wait_errors_when_activation_info_never_appears() {
    let mock =
        start_mock_with_poll_config(ActivationInfoPollConfig::new(ZERO_POLL_INTERVAL, 2)).await;
    mock.service.get_activation.push_response(Ok(None)).await;
    mock.service.get_activation.push_response(Ok(None)).await;

    let err = mock
        .client
        .wait::<u32>(test_activation_id(1))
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
        .push_response(Ok(Some(activation_info(STATUS_PENDING, Vec::new()))))
        .await;
    mock.service
        .get_activation
        .push_response(Ok(Some(activation_info(STATUS_RUNNING, Vec::new()))))
        .await;

    let err = mock
        .client
        .wait::<u32>(test_activation_id(1))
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
        .push_response(Ok(Some(root_info)))
        .await;
    mock.service
        .get_activation
        .push_response(Ok(Some(child_info)))
        .await;

    let err = mock
        .client
        .wait::<u32>(root_activation_id)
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
        .push_response(Ok(Some(activation_info(STATUS_SUCCESS, Vec::new()))))
        .await;

    let err = mock
        .client
        .wait::<u32>(test_activation_id(1))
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
        .push_response(Ok(Some(root_info)))
        .await;
    mock.service
        .get_activation
        .push_response(Ok(Some(terminal_activation_info_with_ok_bytes(
            left_ok_bytes,
        ))))
        .await;
    mock.service
        .get_activation
        .push_response(Ok(Some(terminal_activation_info_with_ok_bytes(
            right_ok_bytes,
        ))))
        .await;

    let err = mock
        .client
        .wait::<u32>(root_activation_id)
        .await
        .expect_err("should fail with multiple terminal results");

    assert!(matches!(
        err,
        SdkError::TracePolling(TracePollingError::TooManyActivationResults { expected: 1, .. })
    ));
}
