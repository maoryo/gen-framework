//! Test fixture providing [`TestContext`] for integration tests.
//!
//! See the crate-level README for usage examples and configuration options.

use gen_rpc_client::{ClientConfig, new_json_rpc_client};
use rstest::fixture;
use std::env;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use crate::context::VALIDATOR_RPC_URL_ENV_VAR;
use crate::seed::TestSeed;
use crate::validator_container::{ContainerVolume, ValidatorContainer, ValidatorContainerConfig};
use crate::validator_subprocess::{ValidatorSubprocess, ValidatorSubprocessConfig};
use crate::{DEFAULT_RPC_PORT, TestContext, TestSignerFactory};

/// Default RPC HOST for External mode.
const DEFAULT_RPC_LOCALHOST: &str = "http://127.0.0.1";

/// Default Docker image name for TestContainer mode.
pub const DEFAULT_IMAGE_NAME: &str = "gen-cli";

/// Default Docker image tag for TestContainer mode.
pub const DEFAULT_IMAGE_TAG: &str = "latest";

/// Environment variable for the path to the `gen` CLI binary.
pub const GEN_CLI_PATH_ENV_VAR: &str = "GEN_CLI_PATH";

/// Environment variable for the path to the validator config file.
pub const GEN_VALIDATOR_CONFIG_ENV_VAR: &str = "GEN_VALIDATOR_CONFIG";

/// Environment variable to control the validator mode.
pub const GEN_VALIDATOR_MODE_ENV_VAR: &str = "GEN_VALIDATOR_MODE";

/// Environment variable for the Docker image name for TestContainer mode.
pub const GEN_CONTAINER_IMAGE_ENV_VAR: &str = "GEN_CONTAINER_IMAGE";

/// Environment variable for the Docker image tag for TestContainer mode.
pub const GEN_CONTAINER_TAG_ENV_VAR: &str = "GEN_CONTAINER_TAG";

/// Validator mode for the test.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValidatorMode {
    /// Test manages its own validator subprocess.
    Subprocess,
    /// Test connects to an externally-provided validator.
    External,
    /// Test manages a validator running in a Docker container via testcontainers.
    ///
    /// This mode provides better isolation than subprocess management,
    /// preventing port conflicts and ensuring clean state between test runs.
    TestContainer,
}

impl ValidatorMode {
    /// Detects the validator mode from the `GEN_VALIDATOR_MODE` environment variable.
    ///
    /// Valid values:
    /// - `subprocess` - Run the validator as a local subprocess (default)
    /// - `test-container` - Run the validator in a Docker container
    /// - `external` - Connect to an external validator (defaults to `http://127.0.0.1:30001`)
    pub fn from_env() -> Self {
        match env::var(GEN_VALIDATOR_MODE_ENV_VAR) {
            Ok(val) => match val.to_lowercase().as_str() {
                "external" => ValidatorMode::External,
                "test-container" => ValidatorMode::TestContainer,
                "subprocess" => ValidatorMode::Subprocess,
                other => panic!(
                    "Invalid value for {GEN_VALIDATOR_MODE_ENV_VAR}: '{other}'. \
                     Valid values are: external, test-container, subprocess"
                ),
            },
            Err(_) => ValidatorMode::Subprocess,
        }
    }
}

/// rstest fixture that provides a [`TestContext`] for integration tests.
///
/// See the crate-level README for usage examples and configuration options.
#[fixture]
pub async fn test_context() -> TestContext {
    create_test_context(ValidatorMode::from_env()).await
}

/// Creates a [`TestContext`] using the specified validator mode.
///
/// Generates or reads a [`TestSeed`] from the environment, then delegates to the
/// appropriate context creation function based on the validator mode.
///
/// # Arguments
///
/// * `mode` - The validator mode determining how the validator is managed
///
/// # Returns
///
/// A configured [`TestContext`] connected to a validator running in the specified mode.
pub async fn create_test_context(mode: ValidatorMode) -> TestContext {
    let seed = TestSeed::from_env_or_generate();
    match mode {
        ValidatorMode::External => create_external_context(seed).await,
        ValidatorMode::Subprocess => create_subprocess_context(seed).await,
        ValidatorMode::TestContainer => create_test_container_context(seed).await,
    }
}

/// Creates a context connected to an external validator.
pub async fn create_external_context(seed: TestSeed) -> TestContext {
    let rpc_url = env::var(VALIDATOR_RPC_URL_ENV_VAR)
        .unwrap_or_else(|_| format!("{DEFAULT_RPC_LOCALHOST}:{DEFAULT_RPC_PORT}"));

    let resolved_rpc_url = rpc_url.trim();
    assert!(
        !resolved_rpc_url.is_empty(),
        "VALIDATOR_RPC_URL must not be empty in external mode"
    );

    eprintln!("Connecting to external validator: {resolved_rpc_url}");

    build_test_context(resolved_rpc_url.to_owned(), seed, Instant::now())
}

/// Resolves the `gen` CLI binary used to spawn validator subprocesses.
///
/// Checks `GEN_CLI_PATH` first, then common workspace build output locations.
pub fn resolve_subprocess_cli_path() -> PathBuf {
    if let Ok(path) = env::var(GEN_CLI_PATH_ENV_VAR) {
        return PathBuf::from(path);
    }

    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let candidates = [
        manifest_dir.join("../../../../target/release/gen"),
        manifest_dir.join("../../../../target/debug/gen"),
    ];
    for candidate in candidates {
        if let Ok(resolved) = candidate.canonicalize()
            && resolved.is_file()
        {
            return resolved;
        }
    }

    PathBuf::from("gen")
}

/// Creates a context with a test-managed validator subprocess.
async fn create_subprocess_context(seed: TestSeed) -> TestContext {
    let config = {
        let cli_path = resolve_subprocess_cli_path();

        let config_path = env::var(GEN_VALIDATOR_CONFIG_ENV_VAR)
            .map(PathBuf::from)
            .ok();

        ValidatorSubprocessConfig::builder()
            .cli_path(cli_path)
            .maybe_config_path(config_path)
            .build()
    };

    let subprocess = ValidatorSubprocess::start(config)
        .await
        .expect("validator subprocess should start");

    let rpc_url = subprocess.rpc_url().to_owned();
    let ready_at = subprocess.ready_at();

    let json_rpc_client =
        new_json_rpc_client(ClientConfig::builder().server_url(rpc_url.clone()).build())
            .expect("JSON-RPC client creation should succeed");

    TestContext::builder()
        .rpc_url(rpc_url)
        .json_rpc_client(json_rpc_client)
        .signer_factory(TestSignerFactory::new(seed))
        .ready_at(ready_at)
        .subprocess(subprocess)
        .build()
}

/// Creates a context with a validator running in a Docker container.
///
/// Each test gets its own container. The container is dropped when the test ends,
/// while tokio is still running, allowing proper async cleanup.
pub async fn create_test_container_context(seed: TestSeed) -> TestContext {
    create_test_container_context_with_volumes(seed, Vec::new()).await
}

/// Creates a context with a validator running in a Docker container with mounted volumes.
///
/// Each test gets its own container. The container is dropped when the test ends,
/// while tokio is still running, allowing proper async cleanup.
///
/// # Arguments
///
/// * `seed` - The test seed for generating deterministic entity IDs
/// * `volumes` - Read-only volumes to mount into the container
pub async fn create_test_container_context_with_volumes(
    seed: TestSeed,
    volumes: Vec<ContainerVolume>,
) -> TestContext {
    let config = {
        let image_name =
            env::var(GEN_CONTAINER_IMAGE_ENV_VAR).unwrap_or_else(|_| DEFAULT_IMAGE_NAME.to_owned());
        let image_tag =
            env::var(GEN_CONTAINER_TAG_ENV_VAR).unwrap_or_else(|_| DEFAULT_IMAGE_TAG.to_owned());

        ValidatorContainerConfig::builder()
            .image_name(image_name)
            .image_tag(image_tag)
            .volumes(volumes)
            .build()
    };

    let container = ValidatorContainer::start(config)
        .await
        .expect("validator container should start");

    let rpc_url = container.rpc_url().to_owned();
    let ready_at = container.ready_at();

    let json_rpc_client =
        new_json_rpc_client(ClientConfig::builder().server_url(rpc_url.clone()).build())
            .expect("JSON-RPC client creation should succeed");

    // Container is wrapped in Arc for sharing with CLI executors
    TestContext::builder()
        .rpc_url(rpc_url)
        .json_rpc_client(json_rpc_client)
        .signer_factory(TestSignerFactory::new(seed))
        .ready_at(ready_at)
        .container(Arc::new(container))
        .build()
}

/// Builds a TestContext from the given parameters.
pub fn build_test_context(rpc_url: String, seed: TestSeed, ready_at: Instant) -> TestContext {
    let json_rpc_client =
        new_json_rpc_client(ClientConfig::builder().server_url(rpc_url.clone()).build())
            .expect("JSON-RPC client creation should succeed");

    TestContext::builder()
        .rpc_url(rpc_url)
        .json_rpc_client(json_rpc_client)
        .signer_factory(TestSignerFactory::new(seed))
        .ready_at(ready_at)
        .build()
}
