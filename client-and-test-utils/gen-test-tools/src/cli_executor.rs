//! CLI command execution abstraction for different test modes.
//!
//! This module provides the [`CliExecutor`] trait and implementations for
//! executing CLI commands in different validator test modes:
//!
//! - [`SubprocessCliExecutor`] - Executes CLI via external `gen` binary
//! - [`ContainerCliExecutor`] - Executes CLI inside a testcontainer

use async_trait::async_trait;
use gen_rpc_client::RpcTransport;
use std::env;
use std::path::PathBuf;
use std::sync::Arc;
use thiserror::Error;
use tokio::process::Command;

use crate::GEN_CLI_PATH_ENV_VAR;
use crate::validator_container::ValidatorContainer;

/// Prepends global RPC CLI arguments (`--rpc-url` and `--rpc-transport`) to the argument list.
///
/// # Arguments
///
/// * `args` - Mutable vector to prepend RPC arguments to
/// * `rpc_url` - RPC server URL
/// * `rpc_transport` - Transport type (JSON-RPC or gRPC)
pub fn prepend_rpc_global_cli_args(
    args: &mut Vec<String>,
    rpc_url: &str,
    rpc_transport: RpcTransport,
) {
    args.push("--rpc-url".to_string());
    args.push(rpc_url.to_owned());
    args.push("--rpc-transport".to_string());
    args.push(rpc_transport.to_cli_value().to_owned());
}

/// Error type for CLI executor operations.
#[derive(Error, Debug)]
pub enum CliExecutorError {
    /// CLI execution failed.
    #[error("CLI execution failed: {0}")]
    ExecutionFailed(String),

    /// CLI returned non-zero exit code.
    #[error("CLI returned exit code {exit_code}: {stderr}")]
    NonZeroExit {
        /// Exit code from CLI
        exit_code: i32,
        /// Stderr output from CLI
        stderr: String,
    },
}

/// Result of a CLI command execution.
#[derive(Debug, Clone)]
pub struct CliOutput {
    /// Standard output from the command.
    pub stdout: String,
    /// Standard error from the command.
    pub stderr: String,
    /// Exit code (0 for success).
    pub exit_code: i32,
}

impl CliOutput {
    /// Creates a new `CliOutput` with the given values.
    pub fn new(stdout: String, stderr: String, exit_code: i32) -> Self {
        Self {
            stdout,
            stderr,
            exit_code,
        }
    }

    /// Returns `true` if the command succeeded (exit code 0).
    pub fn success(&self) -> bool {
        self.exit_code == 0
    }
}

/// Trait for executing CLI commands in different modes.
///
/// This trait abstracts how CLI commands are executed, allowing tests
/// to run the same CLI operations in different environments (subprocess,
/// container, or library mode).
///
/// Each executor is initialized with the RPC URL and stores it internally.
#[async_trait]
pub trait CliExecutor: Send + Sync {
    /// Executes a CLI client command with the given arguments.
    ///
    /// For subprocess execution, this runs `gen client --rpc-url <url> <args...>`.
    /// For container execution, the CLI runs inside the container and may use
    /// the container-local default RPC URL.
    ///
    /// # Arguments
    ///
    /// * `args` - Arguments to pass to the `client` subcommand
    ///
    /// # Returns
    ///
    /// Returns `Ok(CliOutput)` on success (even if the command returns non-zero exit code),
    /// or `Err(CliExecutorError)` if execution itself fails.
    ///
    /// # Errors
    ///
    /// Returns `CliExecutorError::ExecutionFailed` when the command cannot be executed.
    async fn run_client_command(&self, args: &[&str]) -> Result<CliOutput, CliExecutorError>;

    /// Executes a CLI wallet command with the given arguments.
    ///
    /// For subprocess execution, this runs `gen wallet --rpc-url <url> <args...>`.
    /// For container execution, the CLI runs inside the container and may use
    /// the container-local default RPC URL.
    ///
    /// # Arguments
    ///
    /// * `args` - Arguments to pass to the `wallet` subcommand
    ///
    /// # Returns
    ///
    /// Returns `Ok(CliOutput)` on success (even if the command returns non-zero exit code),
    /// or `Err(CliExecutorError)` if execution itself fails.
    ///
    /// # Errors
    ///
    /// Returns `CliExecutorError::ExecutionFailed` when the command cannot be executed.
    async fn run_wallet_command(&self, args: &[&str]) -> Result<CliOutput, CliExecutorError>;

    /// Returns the RPC URL this executor is configured to use.
    ///
    /// # Returns
    ///
    /// The RPC URL as a string slice.
    fn rpc_url(&self) -> &str;
}

/// CLI executor that runs commands via external subprocess.
///
/// This executor launches the `gen` CLI binary as a subprocess.
/// The binary path is resolved from `GEN_CLI_PATH` environment variable
/// or defaults to `gen` in PATH.
#[derive(Debug, Clone)]
pub struct SubprocessCliExecutor {
    cli_path: PathBuf,
    rpc_url: String,
    rpc_transport: RpcTransport,
}

impl SubprocessCliExecutor {
    /// Creates a new subprocess executor with the given RPC URL.
    ///
    /// Resolves CLI path from `GEN_CLI_PATH` env var or `gen` in PATH.
    pub fn new(rpc_url: String, rpc_transport: RpcTransport) -> Self {
        let cli_path = resolve_cli_path();
        Self {
            cli_path,
            rpc_url,
            rpc_transport,
        }
    }

    /// Creates a new subprocess executor with a specific CLI path, RPC URL, and transport.
    ///
    /// # Arguments
    ///
    /// * `cli_path` - Path to the `gen` CLI binary
    /// * `rpc_url` - RPC server URL
    /// * `rpc_transport` - Transport type (JSON-RPC or gRPC)
    pub fn with_path(cli_path: PathBuf, rpc_url: String, rpc_transport: RpcTransport) -> Self {
        Self {
            cli_path,
            rpc_url,
            rpc_transport,
        }
    }

    /// Returns the CLI binary path.
    pub fn cli_path(&self) -> &PathBuf {
        &self.cli_path
    }
}

#[async_trait]
impl CliExecutor for SubprocessCliExecutor {
    async fn run_client_command(&self, args: &[&str]) -> Result<CliOutput, CliExecutorError> {
        let mut cmd = Command::new(&self.cli_path);
        cmd.arg("client");
        let mut global_args = Vec::new();
        prepend_rpc_global_cli_args(&mut global_args, &self.rpc_url, self.rpc_transport);
        cmd.args(global_args).args(args);

        let output = cmd
            .output()
            .await
            .map_err(|e| CliExecutorError::ExecutionFailed(e.to_string()))?;

        let stdout = String::from_utf8_lossy(&output.stdout).to_string();
        let stderr = String::from_utf8_lossy(&output.stderr).to_string();
        let exit_code = output.status.code().unwrap_or(-1);

        Ok(CliOutput::new(stdout, stderr, exit_code))
    }

    async fn run_wallet_command(&self, args: &[&str]) -> Result<CliOutput, CliExecutorError> {
        let mut cmd = Command::new(&self.cli_path);
        cmd.arg("wallet");
        let mut global_args = Vec::new();
        prepend_rpc_global_cli_args(&mut global_args, &self.rpc_url, self.rpc_transport);
        cmd.args(global_args).args(args);

        let output = cmd
            .output()
            .await
            .map_err(|e| CliExecutorError::ExecutionFailed(e.to_string()))?;

        let stdout = String::from_utf8_lossy(&output.stdout).to_string();
        let stderr = String::from_utf8_lossy(&output.stderr).to_string();
        let exit_code = output.status.code().unwrap_or(-1);

        Ok(CliOutput::new(stdout, stderr, exit_code))
    }

    fn rpc_url(&self) -> &str {
        &self.rpc_url
    }
}

/// CLI executor that runs commands inside a Docker container.
///
/// This executor uses `docker exec` to run CLI commands inside the
/// validator's testcontainer.
#[derive(Clone)]
pub struct ContainerCliExecutor {
    container: Arc<ValidatorContainer>,
    rpc_transport: RpcTransport,
}

impl ContainerCliExecutor {
    /// Creates a new container executor with the given container reference.
    ///
    /// CLI commands use [`ValidatorContainer::container_rpc_url`] (loopback inside the
    /// container), not the host-mapped [`ValidatorContainer::rpc_url`].
    pub fn new(container: Arc<ValidatorContainer>, rpc_transport: RpcTransport) -> Self {
        Self {
            container,
            rpc_transport,
        }
    }
}

#[async_trait]
impl CliExecutor for ContainerCliExecutor {
    async fn run_client_command(&self, args: &[&str]) -> Result<CliOutput, CliExecutorError> {
        let mut full_args_owned = Vec::new();
        prepend_rpc_global_cli_args(
            &mut full_args_owned,
            self.container.container_rpc_url(),
            self.rpc_transport,
        );
        full_args_owned.extend(args.iter().map(|arg| (*arg).to_owned()));
        let full_args: Vec<&str> = full_args_owned.iter().map(String::as_str).collect();
        self.container
            .exec_cli_with_env("client", &full_args, &Default::default())
            .await
            .map_err(|e| CliExecutorError::ExecutionFailed(e.to_string()))
    }

    async fn run_wallet_command(&self, args: &[&str]) -> Result<CliOutput, CliExecutorError> {
        let mut full_args_owned = Vec::new();
        prepend_rpc_global_cli_args(
            &mut full_args_owned,
            self.container.container_rpc_url(),
            self.rpc_transport,
        );
        full_args_owned.extend(args.iter().map(|arg| (*arg).to_owned()));
        let full_args: Vec<&str> = full_args_owned.iter().map(String::as_str).collect();
        self.container
            .exec_cli_with_env("wallet", &full_args, &Default::default())
            .await
            .map_err(|e| CliExecutorError::ExecutionFailed(e.to_string()))
    }

    fn rpc_url(&self) -> &str {
        self.container.rpc_url()
    }
}

/// Resolves the CLI binary path from environment or PATH.
fn resolve_cli_path() -> PathBuf {
    if let Ok(path) = env::var(GEN_CLI_PATH_ENV_VAR) {
        let resolved_path = PathBuf::from(path);
        if resolved_path.exists() {
            return resolved_path;
        }
    }
    PathBuf::from("gen")
}
