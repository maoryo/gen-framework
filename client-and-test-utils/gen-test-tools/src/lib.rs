//! Gen Test Tools - Testing utilities for Gen integration tests.
//!
//! This crate provides utilities for writing integration tests against Gen validators:
//!
//! - [`TestSeed`] - Deterministic seed for reproducible test entity generation
//! - [`EntityFactory`] - Factory for generating unique entity IDs
//! - [`TestContext`] - Main context object providing RPC client and entity factory
//! - [`ValidatorSubprocess`] - Manages a local validator subprocess for tests
//! - [`ValidatorContainer`] - Manages a validator in a Docker container via testcontainers
//! - [`fixture::test_context`] - rstest fixture for easy test setup
//! - [`cli_executor`] - CLI command execution abstraction for different test modes

mod activations;
mod amounts;
pub mod cli_executor;
mod context;
mod entity_factory;
mod fixture;
mod seed;

mod utils;
mod validator_container;
mod validator_subprocess;

use std::time::Duration;

pub use activations::assert_get_block_observes_activation_starts;
pub use amounts::tokens_to_subunits;
pub use context::{TestContext, VALIDATOR_RPC_URL_ENV_VAR};
pub use entity_factory::EntityFactory;

pub use fixture::{
    DEFAULT_IMAGE_NAME, DEFAULT_IMAGE_TAG, GEN_CLI_PATH_ENV_VAR, GEN_CONTAINER_IMAGE_ENV_VAR,
    GEN_CONTAINER_TAG_ENV_VAR, GEN_VALIDATOR_CONFIG_ENV_VAR, GEN_VALIDATOR_MODE_ENV_VAR,
    ValidatorMode, build_test_context, create_external_context, create_test_container_context,
    create_test_container_context_with_volumes, create_test_context, test_context,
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
};

/// Default RPC port used by the validator config.
pub(crate) const DEFAULT_RPC_PORT: u16 = 30001;
/// Default timeout for waiting for the validator to become ready.
pub(crate) const DEFAULT_READY_TIMEOUT: Duration = Duration::from_secs(15);
