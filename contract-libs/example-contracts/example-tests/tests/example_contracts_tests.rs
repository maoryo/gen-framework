//! Manual-run integration tests for all 12 example contracts.
//!
//! Each test is a one-line wrapper around a `pub async fn` in
//! [`example_contracts_test`] (see `src/lib.rs`). They are gated behind
//! `#[ignore]` because they need a validator the developer starts themselves.
//!
//! Run with: `cargo test -p example-contracts-test --ignored`

use example_contracts_test::{
    step_01_root_deployment, step_02_root_counter, step_03_multi_component,
    step_04_cross_contract_install, step_05_custom_errors, step_06_async_error_handling,
    step_07_events_and_context, step_08_collections_and_storage,
    step_09_entity_creation_and_callbacks, step_10_fungible_token_integration,
    step_11_default_routes, step_12_delegated_access,
};
use gen_test_tools::{TestContext, test_context};
use rstest::rstest;

#[tokio::test]
#[rstest]
#[ignore = "Requires a running validator. Run with: cargo test -p example-contracts-test --ignored"]
async fn examples_step_01_root_deployment(#[future] test_context: TestContext) {
    step_01_root_deployment(&test_context.await).await;
}

#[tokio::test]
#[rstest]
#[ignore = "Requires a running validator. Run with: cargo test -p example-contracts-test --ignored"]
async fn examples_step_02_root_counter(#[future] test_context: TestContext) {
    step_02_root_counter(&test_context.await).await;
}

#[tokio::test]
#[rstest]
#[ignore = "Requires a running validator. Run with: cargo test -p example-contracts-test --ignored"]
async fn examples_step_03_multi_component(#[future] test_context: TestContext) {
    step_03_multi_component(&test_context.await).await;
}

#[tokio::test]
#[rstest]
#[ignore = "Requires a running validator. Run with: cargo test -p example-contracts-test --ignored"]
async fn examples_step_04_cross_contract_install(#[future] test_context: TestContext) {
    step_04_cross_contract_install(&test_context.await).await;
}

#[tokio::test]
#[rstest]
#[ignore = "Requires a running validator. Run with: cargo test -p example-contracts-test --ignored"]
async fn examples_step_05_custom_errors(#[future] test_context: TestContext) {
    step_05_custom_errors(&test_context.await).await;
}

#[tokio::test]
#[rstest]
#[ignore = "Requires a running validator. Run with: cargo test -p example-contracts-test --ignored"]
async fn examples_step_06_async_error_handling(#[future] test_context: TestContext) {
    step_06_async_error_handling(&test_context.await).await;
}

#[tokio::test]
#[rstest]
#[ignore = "Requires a running validator. Run with: cargo test -p example-contracts-test --ignored"]
async fn examples_step_07_events_and_context(#[future] test_context: TestContext) {
    step_07_events_and_context(&test_context.await).await;
}

#[tokio::test]
#[rstest]
#[ignore = "Requires a running validator. Run with: cargo test -p example-contracts-test --ignored"]
async fn examples_step_08_collections_and_storage(#[future] test_context: TestContext) {
    step_08_collections_and_storage(&test_context.await).await;
}

#[tokio::test]
#[rstest]
#[ignore = "Requires a running validator. Run with: cargo test -p example-contracts-test --ignored"]
async fn examples_step_09_entity_creation_and_callbacks(#[future] test_context: TestContext) {
    step_09_entity_creation_and_callbacks(&test_context.await).await;
}

#[tokio::test]
#[rstest]
#[ignore = "Requires a running validator. Run with: cargo test -p example-contracts-test --ignored"]
async fn examples_step_10_fungible_token_integration(#[future] test_context: TestContext) {
    step_10_fungible_token_integration(&test_context.await).await;
}

#[tokio::test]
#[rstest]
#[ignore = "Requires a running validator. Run with: cargo test -p example-contracts-test --ignored"]
async fn examples_step_11_default_routes(#[future] test_context: TestContext) {
    step_11_default_routes(&test_context.await).await;
}

#[tokio::test]
#[rstest]
#[ignore = "Requires a running validator. Run with: cargo test -p example-contracts-test --ignored"]
async fn examples_step_12_delegated_access(#[future] test_context: TestContext) {
    step_12_delegated_access(&test_context.await).await;
}
