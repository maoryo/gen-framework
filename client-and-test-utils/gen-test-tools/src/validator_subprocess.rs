//! Validator subprocess management for integration tests.
//!
//! This module provides [`ValidatorSubprocess`] which starts the local validator
//! using the `gen service validator local` command as a subprocess.

use bon::Builder;
use gen_rpc_client::{ClientConfig, HttpClient, new_json_rpc_client};
use std::path::PathBuf;
use std::process::Command as StdCommand;
use std::process::ExitStatus;
use std::time::{Duration, Instant};
use thiserror::Error;
use tokio::process::{Child, Command};
use tokio::time::sleep;

use crate::DEFAULT_READY_TIMEOUT;
use crate::DEFAULT_RPC_PORT;
use crate::utils::{probe_grpc_ready_once, probe_rpc_ready_once};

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

    /// Startup failed because another process is already listening on the validator port.
    #[error("{message}")]
    ExistingValidatorDetected { message: String },

    /// The subprocess exited unexpectedly.
    #[error("validator subprocess exited unexpectedly with code: {0:?}")]
    UnexpectedExit(Option<i32>),

    /// Failed to inspect the subprocess exit state while waiting for readiness.
    #[error("failed to inspect validator subprocess status: {0}")]
    ProcessStatusCheckFailed(std::io::Error),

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

#[derive(Debug, Clone, PartialEq, Eq)]
struct ListeningProcessInfo {
    pid: u32,
    command: Option<String>,
}

#[derive(Clone, Copy)]
enum ReadinessProbeKind {
    Rpc,
    Grpc,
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

        let mut child = cmd.spawn().map_err(ValidatorSubprocessError::SpawnFailed)?;
        let pid = child.id().ok_or_else(|| {
            ValidatorSubprocessError::ConfigError(
                "validator subprocess started without a PID".to_owned(),
            )
        })?;

        eprintln!("Validator subprocess started with pid={pid}");

        // Wait for the validator to become ready
        let wait_start = Instant::now();
        let ready_at =
            wait_for_validator_rpc_ready(&mut child, config.rpc_url(), config.ready_timeout())
                .await?;
        ensure_listener_owned_by_child(config.rpc_url(), pid)?;

        eprintln!(
            "Validator subprocess is ready: rpc_url={}, elapsed_ms={}",
            config.rpc_url(),
            wait_start.elapsed().as_millis()
        );

        let grpc_wait_start = Instant::now();
        let grpc_timeout = config.ready_timeout().saturating_sub(wait_start.elapsed());
        let grpc_ready_at =
            wait_for_validator_grpc_ready(&mut child, config.rpc_url(), grpc_timeout).await?;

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

async fn wait_for_validator_rpc_ready(
    child: &mut Child,
    rpc_url: &str,
    timeout_duration: Duration,
) -> Result<Instant, ValidatorSubprocessError> {
    wait_for_validator_readiness(
        child,
        rpc_url,
        timeout_duration,
        ValidatorSubprocessError::ReadyTimeout(timeout_duration),
        ReadinessProbeKind::Rpc,
    )
    .await
}

async fn wait_for_validator_grpc_ready(
    child: &mut Child,
    grpc_url: &str,
    timeout_duration: Duration,
) -> Result<Instant, ValidatorSubprocessError> {
    wait_for_validator_readiness(
        child,
        grpc_url,
        timeout_duration,
        ValidatorSubprocessError::GrpcReadyTimeout(timeout_duration),
        ReadinessProbeKind::Grpc,
    )
    .await
}

async fn wait_for_validator_readiness(
    child: &mut Child,
    endpoint_url: &str,
    timeout_duration: Duration,
    timeout_error: ValidatorSubprocessError,
    probe_kind: ReadinessProbeKind,
) -> Result<Instant, ValidatorSubprocessError> {
    let start = Instant::now();
    let poll_interval = Duration::from_millis(250);

    loop {
        if let Some(status) = child
            .try_wait()
            .map_err(ValidatorSubprocessError::ProcessStatusCheckFailed)?
        {
            return Err(classify_startup_exit(endpoint_url, status));
        }

        let remaining = timeout_duration.saturating_sub(start.elapsed());
        if remaining.is_zero() {
            return Err(timeout_error);
        }

        let attempt_timeout = remaining.min(Duration::from_millis(500));
        let ready = match probe_kind {
            ReadinessProbeKind::Rpc => probe_rpc_ready_once(endpoint_url, attempt_timeout).await,
            ReadinessProbeKind::Grpc => probe_grpc_ready_once(endpoint_url, attempt_timeout).await,
        };
        if ready {
            return Ok(Instant::now());
        }

        sleep(remaining.min(poll_interval)).await;
    }
}

fn classify_startup_exit(endpoint_url: &str, status: ExitStatus) -> ValidatorSubprocessError {
    if let Some(port) = extract_port_from_url(endpoint_url)
        && let Some(process) = find_listening_process(port)
    {
        let message = format_listener_conflict_message(
            endpoint_url,
            "validator failed to start because the RPC port is already in use",
            Some(process),
        );
        return ValidatorSubprocessError::ExistingValidatorDetected { message };
    }

    ValidatorSubprocessError::UnexpectedExit(status.code())
}

fn format_listener_conflict_message(
    rpc_url: &str,
    prefix: &str,
    process: Option<ListeningProcessInfo>,
) -> String {
    let port = extract_port_from_url(rpc_url).unwrap_or(DEFAULT_RPC_PORT);
    let listener_description = process
        .as_ref()
        .map(format_listener_description)
        .unwrap_or_else(|| format!("port {port}"));
    let remediation = process
        .as_ref()
        .map(kill_command_suggestion)
        .unwrap_or_else(|| {
            format!(
                "Inspect it with `lsof -nP -iTCP:{port} -sTCP:LISTEN` and stop it if it is stale."
            )
        });

    format!(
        "{} at {}. Existing listener: {}. This usually means another local validator is still running in another shell or screen session. {}",
        capitalize_first(prefix),
        rpc_url,
        listener_description,
        remediation
    )
}

fn ensure_listener_owned_by_child(
    rpc_url: &str,
    child_pid: u32,
) -> Result<(), ValidatorSubprocessError> {
    let Some(port) = extract_port_from_url(rpc_url) else {
        return Ok(());
    };

    let Some(process) = find_listening_process(port) else {
        return Ok(());
    };

    if process.pid == child_pid {
        return Ok(());
    }

    let message = format!(
        "Validator failed to start because the RPC port is already in use at {}. \
Spawned subprocess pid {} did not take ownership of the listener. Existing listener: {}. {}",
        rpc_url,
        child_pid,
        format_listener_description(&process),
        kill_command_suggestion(&process)
    );
    Err(ValidatorSubprocessError::ExistingValidatorDetected { message })
}

fn format_listener_description(process: &ListeningProcessInfo) -> String {
    match process.command.as_deref() {
        Some(command) if !command.is_empty() => format!("pid {} ({command})", process.pid),
        _ => format!("pid {}", process.pid),
    }
}

fn kill_command_suggestion(process: &ListeningProcessInfo) -> String {
    format!(
        "If that process is not intentional, stop it with `kill {}`.",
        process.pid
    )
}

fn capitalize_first(message: &str) -> String {
    let mut chars = message.chars();
    match chars.next() {
        Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
        None => String::new(),
    }
}

fn extract_port_from_url(url: &str) -> Option<u16> {
    let authority = url
        .split_once("://")
        .map_or(url, |(_, remainder)| remainder)
        .split('/')
        .next()?;

    if authority.starts_with('[') {
        let (_, port) = authority.rsplit_once("]:")?;
        return port.parse().ok();
    }

    let (_, port) = authority.rsplit_once(':')?;
    port.parse().ok()
}

fn find_listening_process(port: u16) -> Option<ListeningProcessInfo> {
    #[expect(
        clippy::disallowed_methods,
        reason = "The subprocess startup path needs a synchronous lsof probe to identify an already-running local validator by PID."
    )]
    let output = StdCommand::new("lsof")
        .args(["-nP", &format!("-iTCP:{port}"), "-sTCP:LISTEN", "-Fpc"])
        .output()
        .ok()?;

    if !output.status.success() && output.stdout.is_empty() {
        return None;
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let process = parse_lsof_process_info(stdout.as_ref())?;
    let command = command_for_pid(process.pid).or(process.command);

    Some(ListeningProcessInfo {
        pid: process.pid,
        command,
    })
}

fn parse_lsof_process_info(output: &str) -> Option<ListeningProcessInfo> {
    let mut pid = None;
    let mut command = None;

    for line in output.lines() {
        if let Some(value) = line.strip_prefix('p') {
            pid = value.parse::<u32>().ok();
            continue;
        }

        if let Some(value) = line.strip_prefix('c') {
            command = (!value.is_empty()).then(|| value.to_owned());
        }

        if pid.is_some() && command.is_some() {
            break;
        }
    }

    pid.map(|process_pid| ListeningProcessInfo {
        pid: process_pid,
        command,
    })
}

fn command_for_pid(pid: u32) -> Option<String> {
    #[expect(
        clippy::disallowed_methods,
        reason = "The subprocess startup path needs a synchronous ps probe to format a clear occupied-port error for developers."
    )]
    let output = StdCommand::new("ps")
        .args(["-p", &pid.to_string(), "-o", "command="])
        .output()
        .ok()?;

    if !output.status.success() {
        return None;
    }

    let command = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    (!command.is_empty()).then_some(command)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_port_from_url_returns_port_for_ipv4_and_ipv6_urls() {
        assert_eq!(extract_port_from_url("http://127.0.0.1:30001"), Some(30001));
        assert_eq!(
            extract_port_from_url("http://localhost:30002/rpc"),
            Some(30002)
        );
        assert_eq!(extract_port_from_url("http://[::1]:30003"), Some(30003));
    }

    #[test]
    fn extract_port_from_url_returns_none_without_explicit_port() {
        assert_eq!(extract_port_from_url("http://127.0.0.1"), None);
        assert_eq!(extract_port_from_url("not-a-url"), None);
    }

    #[test]
    fn parse_lsof_process_info_reads_first_pid_and_command() {
        let output = "p12345\ncgen\np54321\ncsecond\n";
        let process = parse_lsof_process_info(output).expect("expected process info");
        assert_eq!(
            process,
            ListeningProcessInfo {
                pid: 12345,
                command: Some("gen".to_owned()),
            }
        );
    }

    #[test]
    fn format_listener_conflict_message_includes_pid_and_kill_command() {
        let message = format_listener_conflict_message(
            "http://127.0.0.1:30001",
            "a validator is already responding on the test RPC URL",
            Some(ListeningProcessInfo {
                pid: 12345,
                command: Some("gen service validator local".to_owned()),
            }),
        );
        assert!(
            message.contains("kill 12345"),
            "message should include the suggested kill command"
        );
    }

    #[test]
    fn ensure_listener_owned_by_child_skips_when_url_has_no_port() {
        let result = ensure_listener_owned_by_child("http://127.0.0.1", 12345);
        assert!(
            result.is_ok(),
            "urls without explicit ports should be ignored"
        );
    }
}
