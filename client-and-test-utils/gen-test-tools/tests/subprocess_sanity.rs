#![cfg(feature = "integration-tests")]

use gen_rpc_client::{BlockIndex, GenRpcApiClient as _};
use gen_test_tools::ValidatorMode;
use gen_test_tools::create_test_context;
use rpc_types::GetBlockRequest;

/// Sanity test that verifies basic RPC connectivity.
///
/// This test:
/// 1. Connects to the validator via `VALIDATOR_RPC_URL`
/// 2. Verifies get_block works for block 0
/// 3. Creates and bootstraps a new entity
/// 4. Verifies the entity was created successfully
#[tokio::test]
async fn rpc_sanity_test() {
    let ctx = create_test_context(ValidatorMode::Subprocess).await;

    eprintln!("Connected to validator at: {}", ctx.rpc_url());

    let _block_0 = ctx
        .json_rpc_client()
        .get_block(GetBlockRequest::new(BlockIndex::from(0u64)))
        .await
        .expect("should be able to get block 0");

    let (signer, activation_id) = ctx
        .new_signer_with_account()
        .await
        .expect("should be able to bootstrap a new entity");
    let entity_id = signer.entity_id();

    eprintln!("✓ Entity {entity_id} bootstrapped with activation {activation_id}");
}
