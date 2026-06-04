//! Test context providing RPC client and signer factory.

use bon::Builder;
use client_sdk::transfer::TransferOptions;
use client_sdk::types::AmountInSubunits;
use client_sdk::{GenClient, GenGrpcClient, GenSigner};
use futures::future::try_join_all;
use gen_rpc_client::types::GvmAccount;
use gen_rpc_client::{ActivationId, HttpClient};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use std::time::Instant;
use zeroize::Zeroizing;

use crate::signer_factory::TestSignerFactory;
use crate::validator_container::ValidatorContainer;
use crate::validator_subprocess::ValidatorSubprocess;

/// Environment variable for external RPC URL.
pub const VALIDATOR_RPC_URL_ENV_VAR: &str = "VALIDATOR_RPC_URL";

/// The main context object for integration tests.
#[derive(Builder)]
pub struct TestContext {
    rpc_url: String,
    json_rpc_client: HttpClient,
    signer_factory: TestSignerFactory,
    ready_at: Instant,
    /// Optional container handle - kept alive so the container is dropped when the test ends.
    /// Wrapped in Arc for sharing with CLI executors.
    container: Option<Arc<ValidatorContainer>>,
    /// Optional subprocess handle - kept alive so the subprocess is terminated when the test ends.
    subprocess: Option<ValidatorSubprocess>,
    #[builder(skip = AtomicBool::new(false))]
    faucet_ready: AtomicBool,
}

impl TestContext {
    /// Returns the RPC endpoint URL.
    pub fn rpc_url(&self) -> &str {
        &self.rpc_url
    }

    /// Returns a reference to the JSON-RPC client (jsonrpsee HTTP transport) for raw RPC calls.
    pub fn json_rpc_client(&self) -> &HttpClient {
        &self.json_rpc_client
    }

    /// Returns the signer factory for generating unique test signers.
    pub fn signer_factory(&self) -> &TestSignerFactory {
        &self.signer_factory
    }

    /// Returns the instant when the validator became ready.
    ///
    /// Useful for timeout calculations in polling loops.
    pub fn ready_at(&self) -> Instant {
        self.ready_at
    }

    /// Returns a reference to the container if running in TestContainer mode.
    ///
    /// Returns `None` if not running in TestContainer mode.
    pub fn container(&self) -> Option<&Arc<ValidatorContainer>> {
        self.container.as_ref()
    }

    /// Returns a reference to the subprocess if running in Subprocess mode.
    ///
    /// Returns `None` if not running in Subprocess mode.
    pub fn subprocess(&self) -> Option<&ValidatorSubprocess> {
        self.subprocess.as_ref()
    }

    /// Generates a new unique signer.
    pub fn new_signer(&self) -> GenSigner {
        self.signer_factory.new_signer()
    }

    /// Generates a new unique signer together with its hex-encoded private key.
    pub fn new_signer_with_private_key_hex(&self) -> (GenSigner, Zeroizing<String>) {
        self.signer_factory.new_signer_with_private_key_hex()
    }

    /// Generates a new signer whose entity ID lands in the specified shard.
    pub fn new_signer_in_shard(&self, target_shard: u64, shard_count: u64) -> GenSigner {
        self.signer_factory
            .new_signer_in_shard(target_shard, shard_count)
    }

    /// Creates an empty canonically-owned account at `account` by submitting
    /// a faucet-signed `create_entity_with_id` activation and waiting for it
    /// to be committed.
    ///
    /// On the first call, waits for genesis migrations (block 2) to complete
    /// so the faucet entity is initialized.
    pub async fn create_account(&self, account: GvmAccount) -> Result<ActivationId, String> {
        self.wait_for_faucet_ready().await?;

        let gc = self.gen_client()?;
        let activation_id = gc
            .create_account(account)
            .await
            .map_err(|e| format!("failed to run create-account: {e}"))?;

        crate::activations::poll_activation_completed(&self.json_rpc_client, activation_id)
            .await
            .map_err(|e| format!("create-account activation did not complete: {e}"))?;

        Ok(activation_id)
    }

    /// Submits a faucet transfer of `amount` to `account` and waits for the
    /// activation tree to settle. If `account` does not yet exist, the FT
    /// contract auto-creates it via the receive-failure callback, so a single
    /// call can both create and fund a fresh account.
    ///
    /// Construct `options` via `TransferOptions::builder()`.
    ///
    /// On the first call, waits for genesis migrations (block 2) to complete
    /// so the faucet entity is initialized.
    pub async fn faucet(
        &self,
        account: GvmAccount,
        amount: AmountInSubunits,
        options: TransferOptions,
    ) -> Result<ActivationId, String> {
        self.wait_for_faucet_ready().await?;

        let gc = self.gen_client()?;
        let activation_id = gc
            .faucet(account, amount, options)
            .await
            .map_err(|e| format!("failed to run faucet transfer: {e}"))?;

        gc.wait_for_tree_completion(activation_id)
            .await
            .map_err(|e| format!("faucet activation tree did not settle: {e}"))?;

        Ok(activation_id)
    }

    /// Waits for genesis migrations to be applied (block index > 2) so the
    /// faucet entity is available. Only polls on the first call; subsequent
    /// calls return immediately.
    pub async fn wait_for_faucet_ready(&self) -> Result<(), String> {
        if self.faucet_ready.load(Ordering::Relaxed) {
            return Ok(());
        }

        crate::wait_for_genesis_migrations_with_timeout(
            &self.json_rpc_client,
            Duration::from_secs(120),
        )
        .await?;
        self.faucet_ready.store(true, Ordering::Relaxed);
        Ok(())
    }

    /// Creates a `GenClient` connected to this context's RPC endpoint.
    pub fn gen_client(&self) -> Result<GenClient, String> {
        GenClient::new_json_rpc(&self.rpc_url)
            .map_err(|e| format!("failed to create gen client: {e}"))
    }

    /// Creates a `GenClient` connected to this context's gRPC endpoint.
    pub fn gen_grpc_client(&self) -> Result<GenGrpcClient, String> {
        GenClient::new_grpc(&self.rpc_url)
            .map_err(|e| format!("failed to create gRPC gen client: {e}"))
    }

    /// Creates accounts for multiple `accounts` concurrently.
    pub async fn create_accounts(
        &self,
        accounts: &[GvmAccount],
    ) -> Result<Vec<ActivationId>, String> {
        // Gate genesis-migration readiness once up front so each parallel
        // `create_account` fast-paths through `wait_for_faucet_ready`.
        self.wait_for_faucet_ready().await?;

        try_join_all(accounts.iter().map(|&account| self.create_account(account))).await
    }

    /// Generates a new signer and creates an account for its entity.
    pub async fn new_signer_with_account(&self) -> Result<(GenSigner, ActivationId), String> {
        let signer = self.new_signer();
        let activation_id = self.create_account(signer.account()).await?;
        Ok((signer, activation_id))
    }

    /// Generates a new signer in the specified shard and creates an account
    /// for its entity.
    pub async fn new_signer_with_account_in_shard(
        &self,
        target_shard: u64,
        shard_count: u64,
    ) -> Result<(GenSigner, ActivationId), String> {
        let signer = self.new_signer_in_shard(target_shard, shard_count);
        let activation_id = self.create_account(signer.account()).await?;
        Ok((signer, activation_id))
    }
}
