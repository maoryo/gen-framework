//! Gen Test Tools - Testing utilities for Gen integration tests.
//!
//! This crate provides utilities for writing integration tests against Gen validators:
//!
//! - [`TestSeed`] - Deterministic seed for reproducible test signer generation
//! - [`TestSignerFactory`] - Factory for generating unique test signers
//! - [`TestContext`] - Main context object providing RPC client and signer factory
//! - [`ValidatorSubprocess`] - Manages a local validator subprocess for tests
//! - [`ValidatorContainer`] - Manages a validator in a Docker container via testcontainers
//! - [`fixture::test_context`] - rstest fixture for easy test setup
//! - [`cli_executor`] - CLI command execution abstraction for different test modes

mod activations;
mod amounts;
pub mod cli_executor;
mod context;
mod fixture;
mod seed;
mod signer_factory;

mod utils;
mod validator_container;
mod validator_subprocess;

use gen_rpc_client::{GenRpcApiClient as _, HttpClient};
use rpc_types::GetCurrentBlockIndexRequest;
use std::time::Duration;
use tokio_retry2::{Retry, RetryError, strategy::ExponentialFactorBackoff};

pub use activations::{assert_get_block_observes_activation_starts, poll_activation_completed};
pub use amounts::tokens_to_subunits;
pub use context::{TestContext, VALIDATOR_RPC_URL_ENV_VAR};
pub use signer_factory::TestSignerFactory;
pub use utils::{wait_for_grpc_ready, wait_for_rpc_ready};

pub use fixture::{
    DEFAULT_IMAGE_NAME, DEFAULT_IMAGE_TAG, GEN_CLI_PATH_ENV_VAR, GEN_CONTAINER_IMAGE_ENV_VAR,
    GEN_CONTAINER_TAG_ENV_VAR, GEN_VALIDATOR_CONFIG_ENV_VAR, GEN_VALIDATOR_MODE_ENV_VAR,
    ValidatorMode, build_test_context, create_external_context, create_test_container_context,
    create_test_container_context_with_volumes, create_test_context, resolve_subprocess_cli_path,
    test_context,
};
pub use seed::{TEST_SEED_ENV_VAR, TestSeed};

pub use validator_container::{
    ContainerVolume, ValidatorContainer, ValidatorContainerConfig, ValidatorContainerError,
};
pub use validator_subprocess::{
    ValidatorSubprocess, ValidatorSubprocessConfig, ValidatorSubprocessError,
};

// Re-export CLI executor types
pub use cli_executor::{
    CliExecutor, CliExecutorError, CliOutput, ContainerCliExecutor, SubprocessCliExecutor,
    prepend_rpc_global_cli_args,
};

/// Default RPC port used by the validator config.
pub const DEFAULT_RPC_PORT: u16 = 30001;

/// RPC URL for CLI commands executed inside a validator testcontainer.
///
/// The host-mapped URL from [`ValidatorContainer::rpc_url`] is not reachable from
/// `docker exec`; the validator listens on [`DEFAULT_RPC_PORT`] on loopback inside
/// the container.
pub fn container_local_rpc_url() -> String {
    format!("http://127.0.0.1:{DEFAULT_RPC_PORT}")
}
/// Default timeout for waiting for the validator to become ready.
pub(crate) const DEFAULT_READY_TIMEOUT: Duration = Duration::from_secs(15);

const GENESIS_MIGRATION_BLOCK: u64 = 2;

/// Polls `get_current_block_index` until the block index exceeds the genesis
/// migration block, indicating that faucet and governance entities are ready.
///
/// Uses a default timeout of 10 seconds. For environments where block
/// finalization is slower (e.g. no-consensus mode), use
/// [`wait_for_genesis_migrations_with_timeout`] instead.
///
/// # Arguments
///
/// * `rpc_client` - RPC client used to poll block index
///
/// # Returns
///
/// Returns `Ok(())` once the block index is past the genesis migration block.
///
/// # Errors
///
/// Returns an error string if the 10-second timeout elapses before the
/// migration block is reached, or if retries are exhausted.
pub async fn wait_for_genesis_migrations(rpc_client: &HttpClient) -> Result<(), String> {
    wait_for_genesis_migrations_with_timeout(rpc_client, Duration::from_secs(10)).await
}

/// Polls `get_current_block_index` until the block index exceeds the genesis
/// migration block, indicating that faucet and governance entities are ready.
///
/// # Arguments
///
/// * `rpc_client` - RPC client used to poll block index
/// * `timeout` - Maximum duration to wait before giving up
///
/// # Returns
///
/// Returns `Ok(())` once the block index is past the genesis migration block.
///
/// # Errors
///
/// Returns an error string if `timeout` elapses before the migration block
/// is reached, or if retries are exhausted.
pub async fn wait_for_genesis_migrations_with_timeout(
    rpc_client: &HttpClient,
    timeout: Duration,
) -> Result<(), String> {
    const POLL_INTERVAL_IN_MILLIS: u64 = 200;

    let retry_strategy = ExponentialFactorBackoff::from_millis(POLL_INTERVAL_IN_MILLIS, 1.0)
        .max_delay(Duration::from_millis(POLL_INTERVAL_IN_MILLIS));

    tokio::time::timeout(
        timeout,
        Retry::spawn(retry_strategy, async || {
            poll_block_index_past_genesis(rpc_client).await
        }),
    )
    .await
    .map_err(|_| "Timed out waiting for genesis migrations (faucet entity not ready)".to_string())?
    .map_err(|e| format!("Failed waiting for genesis migrations: {e}"))
}

async fn poll_block_index_past_genesis(rpc_client: &HttpClient) -> Result<(), RetryError<String>> {
    match rpc_client
        .get_current_block_index(GetCurrentBlockIndexRequest::new())
        .await
    {
        Ok(resp) if resp.block_index().value() > GENESIS_MIGRATION_BLOCK => Ok(()),
        Ok(_) => Err(RetryError::transient(
            "block index not past genesis migration block".to_string(),
        )),
        Err(e) => Err(RetryError::transient(format!("RPC error: {e}"))),
    }
}

#[cfg(test)]
mod container_rpc_url_tests {
    use super::container_local_rpc_url;

    #[test]
    fn container_local_rpc_url_targets_loopback_internal_port() {
        assert_eq!(container_local_rpc_url(), "http://127.0.0.1:30001");
    }
}
