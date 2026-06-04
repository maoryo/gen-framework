//! Validator container management for integration tests using testcontainers.
//!
//! This module provides [`ValidatorContainer`] which starts the local validator
//! using testcontainers with the `gen-cli` Docker image.
//!
//! Each test gets its own container instance. The container is automatically
//! stopped when dropped at the end of each test (while tokio runtime is still active).

use bon::Builder;
use gen_rpc_client::{ClientConfig, HttpClient, new_json_rpc_client};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use testcontainers::core::{AccessMode, ContainerPort, ExecCommand, IntoContainerPort as _, Mount};
use testcontainers::runners::AsyncRunner as _;
use testcontainers::{ContainerAsync, GenericImage, ImageExt as _};
use thiserror::Error;
use tokio::io::AsyncReadExt;
use tokio::sync::Mutex;

use crate::cli_executor::CliOutput;
use crate::utils::{wait_for_grpc_ready, wait_for_rpc_ready};
use crate::{DEFAULT_READY_TIMEOUT, DEFAULT_RPC_PORT, container_local_rpc_url};

/// Represents a bind mount volume for the container.
#[derive(Debug, Clone)]
pub struct ContainerVolume {
    /// Absolute path on the host filesystem.
    host_path: PathBuf,
    /// Path inside the container where the volume will be mounted.
    container_path: String,
    /// Access mode for the bind mount.
    access_mode: AccessMode,
}

impl ContainerVolume {
    /// Creates a new read-only bind mount volume.
    ///
    /// # Arguments
    ///
    /// * `host_path` - Absolute path on the host filesystem to mount
    /// * `container_path` - Path inside the container where the volume will be mounted
    pub fn new(host_path: PathBuf, container_path: String) -> Self {
        Self {
            host_path,
            container_path,
            access_mode: AccessMode::ReadOnly,
        }
    }

    /// Creates a new read-write bind mount volume.
    pub fn new_read_write(host_path: PathBuf, container_path: String) -> Self {
        Self {
            host_path,
            container_path,
            access_mode: AccessMode::ReadWrite,
        }
    }

    /// Returns the host path.
    pub fn host_path(&self) -> &PathBuf {
        &self.host_path
    }

    /// Returns the container path.
    pub fn container_path(&self) -> &str {
        &self.container_path
    }

    /// Returns the mount access mode.
    pub fn access_mode(&self) -> AccessMode {
        self.access_mode
    }
}

/// Error type for validator container operations.
#[derive(Error, Debug)]
pub enum ValidatorContainerError {
    /// Failed to start the container.
    #[error("failed to start validator container: {0}")]
    StartFailed(String),

    /// Failed to start the validator within the timeout.
    #[error("validator did not become ready within {0:?}")]
    ReadyTimeout(Duration),

    /// Failed to get the mapped port.
    #[error("failed to get mapped port: {0}")]
    PortMappingFailed(String),

    /// Failed to connect to the RPC endpoint.
    #[error("failed to connect to RPC endpoint: {0}")]
    RpcConnectionFailed(String),

    /// Failed to execute a command in the container.
    #[error("failed to execute command in container: {0}")]
    ExecFailed(String),
}

/// Configuration for starting a validator container.
#[derive(Builder)]
pub struct ValidatorContainerConfig {
    /// Docker image name for the gen-cli container.
    #[builder(default = "gen-cli".to_string())]
    image_name: String,
    /// Docker image tag.
    #[builder(default = "latest".to_string())]
    image_tag: String,
    /// Timeout for waiting for the validator to be ready.
    #[builder(default = DEFAULT_READY_TIMEOUT)]
    ready_timeout: Duration,
    /// Read-only volumes to mount into the container.
    #[builder(default)]
    volumes: Vec<ContainerVolume>,
}

impl ValidatorContainerConfig {
    /// Returns the image name.
    pub fn image_name(&self) -> &str {
        &self.image_name
    }

    /// Returns the image tag.
    pub fn image_tag(&self) -> &str {
        &self.image_tag
    }

    /// Returns the ready timeout.
    pub fn ready_timeout(&self) -> Duration {
        self.ready_timeout
    }

    /// Returns the volumes to mount.
    pub fn volumes(&self) -> &[ContainerVolume] {
        &self.volumes
    }
}

/// Manages a validator running in a Docker container via testcontainers.
///
/// The container is started using the `gen-cli` Docker image with the
/// `service validator local` command. The RPC port (30001) is mapped to a random
/// available host port.
///
/// The container is automatically stopped and removed when this struct is dropped.
pub struct ValidatorContainer {
    /// The running container instance wrapped in Arc<Mutex> for exec operations.
    /// The Arc allows sharing across async boundaries, and Mutex provides
    /// interior mutability needed for exec operations.
    container: Arc<Mutex<ContainerAsync<GenericImage>>>,
    /// Container ID for identification.
    container_id: String,
    /// RPC URL of the running validator (with mapped host port).
    rpc_url: String,
    /// RPC URL for CLI commands run via `docker exec` inside this container.
    container_rpc_url: String,
    /// Instant when the validator became ready.
    ready_at: Instant,
}

impl ValidatorContainer {
    /// Starts a new validator container with the given configuration.
    ///
    /// This function will:
    /// 1. Start the Docker container with the gen-cli image
    /// 2. Wait for the RPC endpoint to become reachable
    /// 3. Return the container handle
    ///
    /// # Errors
    ///
    /// Returns an error if:
    /// - The container fails to start
    /// - The port mapping cannot be retrieved
    /// - The validator doesn't become ready within the timeout
    pub async fn start(config: ValidatorContainerConfig) -> Result<Self, ValidatorContainerError> {
        eprintln!(
            "Starting validator container: image={}:{}",
            config.image_name(),
            config.image_tag()
        );

        // Note: We don't use WaitFor here because the validator startup message
        // may vary. Instead, we rely on wait_for_rpc_ready() which polls the RPC endpoint.
        let mut image = GenericImage::new(config.image_name(), config.image_tag())
            .with_exposed_port(ContainerPort::Tcp(DEFAULT_RPC_PORT))
            .with_cmd(["gen", "service", "validator", "local", "--embedded-config"]);

        // Add bind mounts for configured volumes
        for volume in config.volumes() {
            let host_path = volume
                .host_path()
                .to_str()
                .ok_or_else(|| {
                    ValidatorContainerError::StartFailed(format!(
                        "Invalid host path: {:?}",
                        volume.host_path()
                    ))
                })?
                .to_owned();

            let access_mode = volume.access_mode();
            let access_label = match access_mode {
                AccessMode::ReadOnly => "read-only",
                AccessMode::ReadWrite => "read-write",
            };

            eprintln!(
                "  Mounting volume: {} -> {} ({})",
                host_path,
                volume.container_path(),
                access_label
            );

            let mount =
                Mount::bind_mount(host_path, volume.container_path()).with_access_mode(access_mode);
            image = image.with_mount(mount);
        }

        let running_container = image
            .start()
            .await
            .map_err(|e| ValidatorContainerError::StartFailed(e.to_string()))?;

        // Get the host where the container can be reached (respects TESTCONTAINERS_HOST_OVERRIDE)
        let host = running_container
            .get_host()
            .await
            .map_err(|e| ValidatorContainerError::PortMappingFailed(e.to_string()))?;

        // Get the random host port mapped to the container's internal RPC port
        let host_port = running_container
            .get_host_port_ipv4(DEFAULT_RPC_PORT.tcp())
            .await
            .map_err(|e| ValidatorContainerError::PortMappingFailed(e.to_string()))?;
        let rpc_url = format!("http://{host}:{host_port}");

        eprintln!("Validator container started, waiting for RPC: {rpc_url}");

        // Wait for the validator to become ready
        let wait_start = Instant::now();

        // Get container ID for identification
        let container_id = running_container.id().to_string();
        let container = Arc::new(Mutex::new(running_container));

        let rpc_ready_at = match wait_for_rpc_ready(&rpc_url, config.ready_timeout()).await {
            Some(ready_at) => ready_at,
            None => {
                eprintln!("Validator failed to become ready");
                Self::print_container_logs(&container).await;

                // Container will be cleaned up by drop
                return Err(ValidatorContainerError::ReadyTimeout(
                    config.ready_timeout(),
                ));
            }
        };

        let grpc_wait_timeout = config.ready_timeout().saturating_sub(wait_start.elapsed());
        if grpc_wait_timeout.is_zero() {
            eprintln!("Validator gRPC did not become ready before timeout budget was exhausted");
            Self::print_container_logs(&container).await;
            return Err(ValidatorContainerError::ReadyTimeout(
                config.ready_timeout(),
            ));
        }

        let ready_at = match wait_for_grpc_ready(&rpc_url, grpc_wait_timeout).await {
            Some(grpc_ready_at) => grpc_ready_at,
            None => {
                eprintln!("Validator gRPC failed to become ready");
                Self::print_container_logs(&container).await;
                return Err(ValidatorContainerError::ReadyTimeout(
                    config.ready_timeout(),
                ));
            }
        };

        eprintln!(
            "Validator container is ready: rpc_url={}, grpc_url={}, container_id={}, elapsed_ms={}",
            rpc_url,
            rpc_url,
            container_id,
            wait_start.elapsed().as_millis()
        );

        Ok(Self {
            container,
            container_id,
            rpc_url,
            container_rpc_url: container_local_rpc_url(),
            ready_at: ready_at.max(rpc_ready_at),
        })
    }

    /// Returns the RPC URL of the running validator.
    ///
    /// This URL includes the mapped host port and can be used to connect
    /// to the validator from the host machine.
    pub fn rpc_url(&self) -> &str {
        &self.rpc_url
    }

    /// Returns the RPC URL for CLI commands executed inside this container.
    pub fn container_rpc_url(&self) -> &str {
        &self.container_rpc_url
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
    pub fn create_rpc_client(&self) -> Result<HttpClient, ValidatorContainerError> {
        new_json_rpc_client(
            ClientConfig::builder()
                .server_url(self.rpc_url.clone())
                .build(),
        )
        .map_err(|e| ValidatorContainerError::RpcConnectionFailed(e.to_string()))
    }

    /// Returns the container ID.
    ///
    /// This can be used for identification or logging.
    pub fn container_id(&self) -> &str {
        &self.container_id
    }

    /// Executes a CLI command inside the container
    pub async fn exec_cli(&self, args: &[&str]) -> Result<CliOutput, ValidatorContainerError> {
        // Build the command: gen <args...>
        let mut cmd_parts: Vec<String> = vec!["gen".to_string()];
        cmd_parts.extend(args.iter().map(|s| s.to_string()));
        self.exec_parts(cmd_parts).await
    }

    /// Executes a CLI command inside the container with extra environment variables.
    pub async fn exec_cli_with_env(
        &self,
        subcommand: &str,
        args: &[&str],
        envs: &HashMap<String, String>,
    ) -> Result<CliOutput, ValidatorContainerError> {
        if envs.is_empty() {
            let mut cmd_parts: Vec<String> = vec!["gen".to_string(), subcommand.to_string()];
            cmd_parts.extend(args.iter().map(|s| s.to_string()));
            return self.exec_parts(cmd_parts).await;
        }

        let mut shell_command = String::new();
        for (key, value) in envs {
            shell_command.push_str("export ");
            shell_command.push_str(key);
            shell_command.push('=');
            shell_command.push_str(&shell_quote(value));
            shell_command.push_str("; ");
        }
        shell_command.push_str("gen ");
        shell_command.push_str(subcommand);
        for arg in args {
            shell_command.push(' ');
            shell_command.push_str(&shell_quote(arg));
        }

        self.exec_parts(vec!["sh".to_string(), "-lc".to_string(), shell_command])
            .await
    }

    async fn exec_parts(
        &self,
        cmd_parts: Vec<String>,
    ) -> Result<CliOutput, ValidatorContainerError> {
        let container = Arc::clone(&self.container);

        // Use spawn_blocking with a dedicated single-threaded runtime because ExecResult
        // methods return non-Send futures. By running them inside a separate runtime
        // within spawn_blocking, we isolate the non-Send futures from the outer async
        // function, satisfying the async_trait Send requirement.
        let (stdout, stderr, exit_code) = tokio::task::spawn_blocking(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("Failed to create runtime");

            rt.block_on(async {
                let exec_cmd = ExecCommand::new(cmd_parts);

                // Acquire lock and execute command using testcontainers SDK
                let container_guard = container.lock().await;
                let mut exec_result = container_guard
                    .exec(exec_cmd)
                    .await
                    .map_err(|e| ValidatorContainerError::ExecFailed(e.to_string()))?;

                // Collect stdout
                let stdout = exec_result
                    .stdout_to_vec()
                    .await
                    .map_err(|e| ValidatorContainerError::ExecFailed(e.to_string()))?;

                // Collect stderr
                let stderr = exec_result
                    .stderr_to_vec()
                    .await
                    .map_err(|e| ValidatorContainerError::ExecFailed(e.to_string()))?;

                // Get exit code
                let exit_code = exec_result
                    .exit_code()
                    .await
                    .map_err(|e| ValidatorContainerError::ExecFailed(e.to_string()))?
                    .map(|c| c as i32)
                    .unwrap_or(-1);

                Ok::<_, ValidatorContainerError>((stdout, stderr, exit_code))
            })
        })
        .await
        .map_err(|e| ValidatorContainerError::ExecFailed(format!("Task join error: {e}")))??;

        Ok(CliOutput::new(
            String::from_utf8_lossy(&stdout).to_string(),
            String::from_utf8_lossy(&stderr).to_string(),
            exit_code,
        ))
    }

    /// Prints the container logs to the console.
    async fn print_container_logs(container: &Arc<Mutex<ContainerAsync<GenericImage>>>) {
        eprintln!("capturing container logs...");

        // Read stdout
        let mut stdout_reader = container.lock().await.stdout(false);
        let mut stdout_content = Vec::new();
        if let Err(e) = stdout_reader.read_to_end(&mut stdout_content).await {
            eprintln!("Failed to read container stdout: {e}");
        } else if !stdout_content.is_empty() {
            eprintln!(
                "=== Container STDOUT ===\n{}",
                String::from_utf8_lossy(&stdout_content)
            );
        }

        // Read stderr
        let mut stderr_reader = container.lock().await.stderr(false);
        let mut stderr_content = Vec::new();
        if let Err(e) = stderr_reader.read_to_end(&mut stderr_content).await {
            eprintln!("Failed to read container stderr: {e}");
        } else if !stderr_content.is_empty() {
            eprintln!(
                "=== Container STDERR ===\n{}",
                String::from_utf8_lossy(&stderr_content)
            );
        }
    }
}

fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\"'\"'"))
}

impl Drop for ValidatorContainer {
    fn drop(&mut self) {
        let container = Arc::clone(&self.container);
        tokio::spawn(async move {
            Self::print_container_logs(&container).await;
        });
    }
}
