//! Test context providing RPC client and entity factory.

use bon::Builder;
use client_sdk::types::EntityId;
use client_sdk::{Client, HttpTransport, TokioSleepStrategy};
use gen_rpc_client::ValidatorRpcApiClient;
use gen_rpc_client::conversions::entity_id_to_rpc;
use gen_rpc_client::{HttpClient, types::ActivationId as RpcActivationId};
use std::sync::Arc;
use std::time::Instant;

use crate::entity_factory::EntityFactory;
use crate::validator_container::ValidatorContainer;
use crate::validator_subprocess::ValidatorSubprocess;

/// Environment variable for external RPC URL.
pub const VALIDATOR_RPC_URL_ENV_VAR: &str = "VALIDATOR_RPC_URL";

/// The main context object for integration tests.
#[derive(Builder)]
pub struct TestContext {
    rpc_url: String,
    http_client: HttpClient,
    entity_factory: EntityFactory,
    ready_at: Instant,
    /// Optional container handle - kept alive so the container is dropped when the test ends.
    /// Wrapped in Arc for sharing with CLI executors.
    container: Option<Arc<ValidatorContainer>>,
    /// Optional subprocess handle - kept alive so the subprocess is terminated when the test ends.
    subprocess: Option<ValidatorSubprocess>,
}

impl TestContext {
    /// Returns the RPC endpoint URL.
    pub fn rpc_url(&self) -> &str {
        &self.rpc_url
    }

    /// Returns a reference to the HTTP client for raw RPC calls.
    pub fn http_client(&self) -> &HttpClient {
        &self.http_client
    }

    /// Returns the entity factory for generating unique entity IDs.
    pub fn entity_factory(&self) -> &EntityFactory {
        &self.entity_factory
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

    /// Creates an SDK client for the given entity.
    pub fn sdk_client(&self, entity_id: EntityId) -> Client<HttpTransport> {
        let transport = self.transport(entity_id);
        Client::builder()
            .transport(transport)
            .wait_strategy(Arc::new(TokioSleepStrategy))
            .build()
    }

    /// Creates an HTTP transport for the given entity.
    pub fn transport(&self, entity_id: EntityId) -> HttpTransport {
        HttpTransport::new(&self.rpc_url, entity_id).expect("transport creation should succeed")
    }

    /// Generates a new unique entity ID.
    pub fn new_entity(&self) -> EntityId {
        self.entity_factory.new_entity()
    }

    /// Generates a new entity ID in the specified shard.
    pub fn new_entity_in_shard(&self, target_shard: u64, shard_count: u64) -> EntityId {
        self.entity_factory
            .new_entity_in_shard(target_shard, shard_count)
    }

    /// Bootstraps an entity by calling the entity_faucet RPC (server builds and submits the genesis activation).
    pub async fn bootstrap_entity(&self, entity_id: EntityId) -> Result<RpcActivationId, String> {
        self.http_client
            .entity_faucet(entity_id_to_rpc(entity_id))
            .await
            .map_err(|e| format!("failed to run entity faucet: {e}"))
    }

    /// Bootstraps multiple entities in sequence.
    pub async fn bootstrap_entities(
        &self,
        entity_ids: &[EntityId],
    ) -> Result<Vec<RpcActivationId>, String> {
        let mut activation_ids = Vec::with_capacity(entity_ids.len());
        for &entity_id in entity_ids {
            let activation_id = self.bootstrap_entity(entity_id).await?;
            activation_ids.push(activation_id);
        }
        Ok(activation_ids)
    }

    /// Generates a new entity and bootstraps it.
    pub async fn new_bootstrapped_entity(&self) -> Result<(EntityId, RpcActivationId), String> {
        let entity_id = self.new_entity();
        let activation_id = self.bootstrap_entity(entity_id).await?;
        Ok((entity_id, activation_id))
    }

    /// Generates a new entity in the specified shard and bootstraps it.
    pub async fn new_bootstrapped_entity_in_shard(
        &self,
        target_shard: u64,
        shard_count: u64,
    ) -> Result<(EntityId, RpcActivationId), String> {
        let entity_id = self.new_entity_in_shard(target_shard, shard_count);
        let activation_id = self.bootstrap_entity(entity_id).await?;
        Ok((entity_id, activation_id))
    }
}
