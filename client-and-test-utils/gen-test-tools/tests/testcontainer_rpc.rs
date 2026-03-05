#![cfg(feature = "integration-tests")]

use gen_rpc_client::{BlockIndex, ValidatorRpcApiClient as _};
use gen_test_tools::{
    ValidatorContainer, ValidatorContainerConfig, ValidatorContainerError, ValidatorMode,
    create_test_context,
};
use rpc_types::GetBlockRequest;

/// Test that verifies we can start a validator container and communicate via RPC.
#[tokio::test]
async fn validator_container_starts_and_responds_to_rpc() {
    let ctx = create_test_context(ValidatorMode::TestContainer).await;
    let client = ctx.http_client();

    // Test basic RPC call - get genesis block
    let block = client
        .get_block(GetBlockRequest::new(BlockIndex::from(0u64)))
        .await
        .expect("should get genesis block");

    // Genesis block should have index 0
    assert_eq!(
        block.block_index.value(),
        0,
        "genesis block should have index 0"
    );

    eprintln!("Successfully verified RPC communication with containerized validator");
}

/// Test that verifies error handling when container startup fails.
#[tokio::test]
async fn validator_container_reports_error_for_missing_image() {
    let config = ValidatorContainerConfig::builder()
        .image_name("nonexistent-image-that-should-not-exist".to_owned())
        .image_tag("nonexistent-tag".to_owned())
        .build();

    let result = ValidatorContainer::start(config).await;

    assert!(
        matches!(result, Err(ValidatorContainerError::StartFailed(_))),
        "should fail with StartFailed error for missing image"
    );
}
