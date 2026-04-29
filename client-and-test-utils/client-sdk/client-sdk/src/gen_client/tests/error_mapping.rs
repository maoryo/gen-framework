use jsonrpsee::RpcModule;
use jsonrpsee::server::Server;
use jsonrpsee::types::ErrorObjectOwned;
use jsonrpsee::types::error::CALL_EXECUTION_FAILED_CODE;
use serde_json::json;

use super::*;
use crate::errors::ServerError;
use crate::test_utils::MOCK_SERVER_ADDRESS;
use gen_rpc_client::activation_not_found_error_object;

#[tokio::test]
async fn rpc_call_error_maps_to_sdk_server_error() {
    let mock = start_mock().await;
    mock.service
        .get_activation
        .push_response(Err(ErrorObjectOwned::owned(
            CALL_EXECUTION_FAILED_CODE,
            "permission denied",
            None::<()>,
        )))
        .await;

    let err = mock
        .client
        .get_activation(test_activation_id(1))
        .await
        .expect_err("should fail");

    assert!(
        matches!(err, SdkError::Server(ServerError::JsonRpc { .. })),
        "expected SdkError::Server, got {err:?}"
    );
}

#[tokio::test]
async fn activation_not_found_maps_to_none() {
    let mock = start_mock().await;
    mock.service
        .get_activation
        .push_response(Err(activation_not_found_error_object(format!(
            "Activation not found: {}",
            test_activation_id(1)
        ))))
        .await;

    let result = mock
        .client
        .get_activation(test_activation_id(1))
        .await
        .expect("not found should map to None");

    assert!(result.is_none());
}

#[tokio::test]
async fn unqueued_method_maps_to_sdk_server_error() {
    let mock = start_mock().await;

    let err = mock
        .client
        .get_block(TEST_CURRENT_BLOCK_INDEX)
        .await
        .expect_err("should fail");

    assert!(
        matches!(err, SdkError::Server(ServerError::JsonRpc { .. })),
        "expected SdkError::Server for unqueued method, got {err:?}"
    );
}

#[tokio::test]
async fn server_error_contains_message() {
    let mock = start_mock().await;
    mock.service
        .get_activation
        .push_response(Err(ErrorObjectOwned::owned(
            CALL_EXECUTION_FAILED_CODE,
            "custom error detail",
            None::<()>,
        )))
        .await;

    let err = mock
        .client
        .get_activation(test_activation_id(1))
        .await
        .expect_err("should fail");

    let msg = format!("{err}");
    assert!(
        msg.contains("custom error detail"),
        "error message should contain server detail, got: {msg}"
    );
}

#[tokio::test]
async fn malformed_success_response_maps_to_sdk_decode_error() {
    let server = Server::builder()
        .build(MOCK_SERVER_ADDRESS)
        .await
        .expect("start malformed server");
    let addr = server.local_addr().expect("local addr");
    let mut module = RpcModule::new(());
    module
        .register_method(
            "gen_getActivation",
            |_params, _ctx, _| json!({ "status": 42 }),
        )
        .expect("register method");
    let handle = server.start(module);
    let client = GenClient::new_http(&format!("http://{addr}")).expect("build client");

    let err = client
        .get_activation(test_activation_id(1))
        .await
        .expect_err("should fail");

    assert!(
        matches!(err, SdkError::Decode(_)),
        "expected SdkError::Decode, got {err:?}"
    );
    handle.stop().expect("stop server");
}

#[tokio::test]
async fn transport_error_on_connection_refused() {
    let client = GenClient::new_http(UNREACHABLE_RPC_URL).expect("build client");
    let err = client
        .get_activation(test_activation_id(1))
        .await
        .expect_err("should fail");

    assert!(
        matches!(
            err,
            SdkError::Transport(TransportError::RequestFailed { .. })
        ),
        "expected SdkError::Transport, got {err:?}"
    );
}
