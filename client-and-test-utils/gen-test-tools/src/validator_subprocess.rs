//! Validator subprocess management for integration tests.
//!
//! This module provides [`ValidatorSubprocess`] which starts the local validator
//! using the `gen service validator local` command as a subprocess.

use bon::Builder;
use gen_rpc_client::{ClientConfig, HttpClient, new_json_rpc_client};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use thiserror::Error;
use tokio::process::{Child, Command};

use crate::DEFAULT_READY_TIMEOUT;
use crate::DEFAULT_RPC_PORT;
use crate::utils::{wait_for_grpc_ready, wait_for_rpc_ready};

/// Error type for validator subprocess operations.
#[derive(Error, Debug)]
pub enum ValidatorSubprocessError {
    /// Failed to spawn the subprocess.
    #[error("failed to spawn validator subprocess: {0}")]
    SpawnFailed(std::io::Error),

    /// Failed to start the validator within the timeout.
    #[error("validator did not become ready within {0:?}")]
    ReadyTimeout(Duration),

    /// Failed to start the validator gRPC endpoint within the timeout.
    #[error("validator gRPC did not become ready within {0:?}")]
    GrpcReadyTimeout(Duration),

    /// The subprocess exited unexpectedly.
    #[error("validator subprocess exited unexpectedly with code: {0:?}")]
    UnexpectedExit(Option<i32>),

    /// Failed to connect to the RPC endpoint.
    #[error("failed to connect to RPC endpoint: {0}")]
    RpcConnectionFailed(String),

    /// Configuration error.
    #[error("configuration error: {0}")]
    ConfigError(String),
}

/// Configuration for starting a validator subprocess.
#[derive(Builder)]
pub struct ValidatorSubprocessConfig {
    /// Path to the `gen` CLI binary.
    #[builder(default = PathBuf::from("gen"))]
    cli_path: PathBuf,
    /// Path to the validator config file. If `None`, the CLI is invoked with
    /// `--embedded-config`; otherwise the path is passed as `--config <path>`.
    config_path: Option<PathBuf>,
    /// RPC URL to poll for readiness.
    #[builder(default = default_rpc_url())]
    rpc_url: String,
    /// Timeout for waiting for the validator to be ready.
    #[builder(default = DEFAULT_READY_TIMEOUT)]
    ready_timeout: Duration,
    /// Working directory for the subprocess.
    working_dir: Option<PathBuf>,
}

fn default_rpc_url() -> String {
    format!("http://127.0.0.1:{DEFAULT_RPC_PORT}")
}

impl ValidatorSubprocessConfig {
    /// Returns the CLI path.
    pub fn cli_path(&self) -> &PathBuf {
        &self.cli_path
    }

    /// Returns the config path.
    pub fn config_path(&self) -> Option<&PathBuf> {
        self.config_path.as_ref()
    }

    /// Returns the RPC URL.
    pub fn rpc_url(&self) -> &str {
        &self.rpc_url
    }

    /// Returns the ready timeout.
    pub fn ready_timeout(&self) -> Duration {
        self.ready_timeout
    }

    /// Returns the working directory.
    pub fn working_dir(&self) -> Option<&PathBuf> {
        self.working_dir.as_ref()
    }
}

/// Manages a validator running as a subprocess.
///
/// The subprocess is started using `gen service validator local`. Stdout and stderr
/// are inherited from the parent process, so validator logs appear in test output.
///
/// The subprocess is automatically terminated when this struct is dropped.
pub struct ValidatorSubprocess {
    /// Child process handle.
    _child: Child,
    /// Process ID (cached because tokio's Child::id() returns Option after process exits).
    pid: u32,
    /// RPC URL of the running validator.
    rpc_url: String,
    /// Instant when the validator became ready.
    ready_at: Instant,
}

impl ValidatorSubprocess {
    /// Starts a new validator subprocess with the given configuration.
    ///
    /// This function will:
    /// 1. Spawn `gen service validator local` as a child process
    /// 2. Wait for the RPC endpoint to become reachable
    /// 3. Wait for the gRPC endpoint health check to report `SERVING`
    /// 4. Return the subprocess handle
    ///
    /// Stdout and stderr are inherited from the parent process, so validator
    /// logs appear directly in the test output.
    ///
    /// If no config file is specified, the CLI will use its embedded default config.
    ///
    /// # Errors
    ///
    /// Returns an error if:
    /// - The subprocess fails to spawn
    /// - The validator doesn't become ready within the timeout
    /// - The config file doesn't exist (when explicitly specified)
    pub async fn start(
        config: ValidatorSubprocessConfig,
    ) -> Result<Self, ValidatorSubprocessError> {
        // Validate CLI binary exists or is in PATH
        let cli_path = config.cli_path();
        if !cli_path.exists() && !is_in_path(cli_path) {
            return Err(ValidatorSubprocessError::ConfigError(format!(
                "CLI binary not found: '{}'. Either set GEN_CLI_PATH to the binary location, \
                add it to PATH, or build it with 'cargo build -p gen-cli' (binary name is 'gen')",
                cli_path.display()
            )));
        }

        // Validate explicit config file exists if specified
        if let Some(path) = config.config_path()
            && !path.exists()
        {
            return Err(ValidatorSubprocessError::ConfigError(format!(
                "Config file not found: {}",
                path.display()
            )));
        }

        eprintln!(
            "Starting validator subprocess: cli={}, config={:?}, rpc_url={}",
            cli_path.display(),
            config.config_path(),
            config.rpc_url()
        );

        // Build and spawn the command
        let mut cmd = Command::new(cli_path);
        cmd.args(["service", "validator", "local"]);

        if let Some(path) = config.config_path() {
            cmd.arg("--config").arg(path);
        } else {
            cmd.arg("--embedded-config");
        }

        if let Some(working_dir) = config.working_dir() {
            cmd.current_dir(working_dir);
        }

        // Enable process killing when the Child handle is dropped
        cmd.kill_on_drop(true);

        let child = cmd.spawn().map_err(ValidatorSubprocessError::SpawnFailed)?;
        let pid = child.id().expect("child process should have a PID");

        eprintln!("Validator subprocess started with pid={pid}");

        // Wait for the validator to become ready
        let wait_start = Instant::now();
        let ready_at = match wait_for_rpc_ready(config.rpc_url(), config.ready_timeout()).await {
            Some(rpc_ready_instant) => rpc_ready_instant,
            None => {
                return Err(ValidatorSubprocessError::ReadyTimeout(
                    config.ready_timeout(),
                ));
            }
        };

        eprintln!(
            "Validator subprocess is ready: rpc_url={}, elapsed_ms={}",
            config.rpc_url(),
            wait_start.elapsed().as_millis()
        );

        let grpc_wait_start = Instant::now();
        let grpc_timeout = config.ready_timeout().saturating_sub(wait_start.elapsed());
        let grpc_ready_at = match wait_for_grpc_ready(config.rpc_url(), grpc_timeout).await {
            Some(grpc_ready_instant) => grpc_ready_instant,
            None => {
                return Err(ValidatorSubprocessError::GrpcReadyTimeout(grpc_timeout));
            }
        };

        eprintln!(
            "Validator subprocess gRPC is ready: grpc_url={}, elapsed_ms={}",
            config.rpc_url(),
            grpc_wait_start.elapsed().as_millis()
        );

        Ok(Self {
            _child: child,
            pid,
            rpc_url: config.rpc_url().to_owned(),
            ready_at: ready_at.max(grpc_ready_at),
        })
    }

    /// Returns the process ID of the subprocess.
    pub fn pid(&self) -> u32 {
        self.pid
    }

    /// Returns the RPC URL of the running validator.
    pub fn rpc_url(&self) -> &str {
        &self.rpc_url
    }

    /// Returns the instant when the validator became ready.
    pub fn ready_at(&self) -> Instant {
        self.ready_at
    }

    /// Creates a JSON-RPC client connected to this validator's RPC endpoint.
    ///
    /// # Errors
    ///
    /// Returns an error if client creation fails.
    pub fn create_rpc_client(&self) -> Result<HttpClient, ValidatorSubprocessError> {
        new_json_rpc_client(
            ClientConfig::builder()
                .server_url(self.rpc_url.clone())
                .build(),
        )
        .map_err(|e| ValidatorSubprocessError::RpcConnectionFailed(e.to_string()))
    }
}

/// Checks if a binary exists in the system PATH.
fn is_in_path(binary: &std::path::Path) -> bool {
    // If the path contains a separator, it's not a simple command name
    if binary.components().count() > 1 {
        return false;
    }

    let binary_name = match binary.to_str() {
        Some(name) => name,
        None => return false,
    };

    std::env::var_os("PATH")
        .map(|paths| {
            std::env::split_paths(&paths).any(|dir| {
                let full_path = dir.join(binary_name);
                full_path.exists() && full_path.is_file()
            })
        })
        .unwrap_or(false)
}
