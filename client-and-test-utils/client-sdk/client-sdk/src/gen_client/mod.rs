mod payload;

use std::collections::{HashSet, VecDeque};
use std::sync::Arc;

use borsh::BorshDeserialize;
use bytes::Bytes;

use ecalls::types::{ComponentCall, FunctionCall};
use gen_rpc_client::types::{
    ActivationId, ActivationInfo, Base64Bytes, ClosedBlock, SimulateActivationResponse, TraceInfo,
    ViewResult,
};
use gen_rpc_client::{ClientConfig, HttpClient, ValidatorRpcApiClient};
use gen_rpc_wire::{
    EXTERNAL_ACTIVATION_PAYLOAD_ENCODING_VERSION, EXTERNAL_ACTIVATION_VERSION, EddsaPublicKey,
    ExternalActivation, ReadOnlyActivation,
};
use rpc_types::{
    Amount, EntityFaucetRequest, FundAccountRequest, GetAbiByContractCodeIdRequest,
    GetAbiByContractCodeIdResponse, GetAbiByContractIdRequest, GetAbiByContractIdResponse,
    GetActivationRequest, GetBlockRequest, GetComponentRequest, GetComponentResponse,
    GetContractRequest, GetContractResponse, GetCurrentBlockIndexRequest,
    GetCurrentBlockIndexResponse, GetEntityRequest, GetEntityResponse, GetStorageAtRequest,
    GetTraceRequest, SimulateActivationRequest, SubmitActivationRequest, ViewRequest,
};
use vm_primitives::gvm::{GvmComponentId, GvmContract, GvmContractCodeId};
use vm_primitives::{
    BlockIndex, ComponentId, EddsaSignature, EntityId, H256, TransactionId,
    external_activation::{ChainId, ExternalActivationVersion, PayloadEncodingVersion},
};

pub use payload::{ActivationPayload, ViewPayload};

use crate::activation_info_polling::ActivationInfoPollConfig;
use crate::activation_info_polling::is_terminal_status;
use crate::activation_result::{
    TraceOutcome, decode_activation_result, find_activation_result_event,
};
use crate::errors::{ActivationPollingError, Result, SdkError, TracePollingError, TransportError};
use crate::wait_strategy::{TokioSleepStrategy, WaitStrategy};

const PLACEHOLDER_EXTERNAL_ACTIVATION_CHAIN_ID: ChainId = ChainId::new(1);

/// Wire-format configuration for external activations.
///
/// Controls the protocol version, chain ID, valid-until-block horizon, and
/// payload encoding version written into every `ExternalActivation` built
/// by `GenClient`.
#[derive(Clone, Debug, bon::Builder)]
pub struct GenClientConfig {
    version: u8,
    chain_id: u32,
    valid_until_block: BlockIndex,
    payload_encoding_version: u8,
}

impl Default for GenClientConfig {
    fn default() -> Self {
        Self {
            version: EXTERNAL_ACTIVATION_VERSION.as_u8(),
            chain_id: PLACEHOLDER_EXTERNAL_ACTIVATION_CHAIN_ID.as_u32(),
            valid_until_block: BlockIndex::new(u128::MAX),
            payload_encoding_version: EXTERNAL_ACTIVATION_PAYLOAD_ENCODING_VERSION.as_u8(),
        }
    }
}

impl GenClientConfig {
    pub fn version(&self) -> u8 {
        self.version
    }

    pub fn chain_id(&self) -> u32 {
        self.chain_id
    }

    pub fn valid_until_block(&self) -> BlockIndex {
        self.valid_until_block
    }

    pub fn payload_encoding_version(&self) -> u8 {
        self.payload_encoding_version
    }
}

/// Identity-free runtime orchestration layer for the Gen blockchain.
///
/// Wraps a `ValidatorRpcApiClient` (typically an HTTP or WebSocket JSON-RPC
/// client) and provides the payload-first lifecycle: build a payload, inspect
/// it, then submit_activation / view / simulate_activation through this client.
///
/// `GenClient` holds no sender or signer identity. Identity lives on each
/// payload (`ActivationPayload.signer_entity_id`, `ViewPayload.sender_entity_id`),
/// so a single `GenClient` can serve multiple entities.
#[derive(Clone)]
pub struct GenClient {
    client: HttpClient,
    wait_strategy: Arc<dyn WaitStrategy>,
    poll_config: ActivationInfoPollConfig,
    config: GenClientConfig,
}

#[bon::bon]
impl GenClient {
    /// Creates a `GenClient` from an existing `HttpClient` with custom
    /// wait strategy, poll configuration, and chain config.
    ///
    /// `config` defaults to `GenClientConfig::default()` (testnet) when
    /// omitted.
    #[builder]
    pub fn new(
        client: HttpClient,
        wait_strategy: Arc<dyn WaitStrategy>,
        poll_config: ActivationInfoPollConfig,
        #[builder(default)] config: GenClientConfig,
    ) -> Self {
        Self {
            client,
            wait_strategy,
            poll_config,
            config,
        }
    }

    /// Creates a new `GenClient` connected to the given HTTP RPC endpoint.
    ///
    /// Uses default wait strategy, poll config, and chain config (testnet).
    ///
    /// # Arguments
    ///
    /// * `url` - JSON-RPC HTTP endpoint URL
    ///
    /// # Returns
    ///
    /// A `GenClient` with default configuration.
    ///
    /// # Errors
    ///
    /// * `SdkError::Transport` if the URL is invalid or the HTTP client cannot
    ///   be constructed
    pub fn new_http(url: &str) -> Result<Self> {
        let client = gen_rpc_client::new_http_client(url, ClientConfig::builder().build())
            .map_err(|err| TransportError::InvalidUrl {
                message: err.to_string(),
            })?;
        Ok(Self {
            client,
            wait_strategy: Arc::new(TokioSleepStrategy),
            poll_config: ActivationInfoPollConfig::default(),
            config: GenClientConfig::default(),
        })
    }

    /// Exposes the underlying `ValidatorRpcApiClient` for direct RPC access.
    ///
    /// Use this when you need a JSON-RPC method that `GenClient` does not
    /// wrap, or when composing custom request flows.
    pub fn rpc(&self) -> &HttpClient {
        &self.client
    }

    pub fn poll_config(&self) -> &ActivationInfoPollConfig {
        &self.poll_config
    }

    pub fn wait_strategy(&self) -> &Arc<dyn WaitStrategy> {
        &self.wait_strategy
    }

    pub fn config(&self) -> &GenClientConfig {
        &self.config
    }

    // -- Lifecycle methods ------------------------------------------------

    /// Executes a read-only view call and returns the raw result bytes.
    ///
    /// # Arguments
    ///
    /// * `payload` - A prepared `ViewPayload` with the target component,
    ///   function, encoded arguments, and gas-payer entity
    ///
    /// # Returns
    ///
    /// Raw result bytes from the view execution.
    ///
    /// # Errors
    ///
    /// * `SdkError::Encode` if payload serialization fails
    /// * `SdkError::Server` if the node returns a JSON-RPC error
    /// * `SdkError::Transport` if a network-level failure occurs
    pub async fn view(&self, payload: &ViewPayload) -> Result<Vec<u8>> {
        let wire = self.build_view_payload(payload)?;
        let ViewResult { bytes } = self
            .client
            .view(ViewRequest::new(wire))
            .await
            .map_err(SdkError::from)?;
        Ok(bytes.into_bytes().to_vec())
    }

    /// Simulates a transaction without submitting it to the network.
    ///
    /// Runs the activation locally. All continuations are followed BFS-style.
    ///
    /// When `block_index` is `None`, the server uses the latest finalized block
    /// from its cache. Pass an explicit block index when the cache may not be
    /// populated (e.g. single-validator test modes without consensus).
    ///
    /// # Arguments
    ///
    /// * `payload` - A prepared `ActivationPayload` describing the call
    /// * `block_index` - Optional block number to simulate against
    ///
    /// # Returns
    ///
    /// Per-activation simulation results.
    ///
    /// # Errors
    ///
    /// * `SdkError::Encode` if payload serialization fails
    /// * `SdkError::Server` if the node returns a JSON-RPC error
    /// * `SdkError::Transport` if a network-level failure occurs
    pub async fn simulate_activation(
        &self,
        payload: &ActivationPayload,
        block_index: Option<rpc_types::BlockIndex>,
    ) -> Result<SimulateActivationResponse> {
        let wire = self.build_tx_wire(payload)?;

        self.client
            .simulate_activation(SimulateActivationRequest::new(wire, block_index))
            .await
            .map_err(SdkError::from)
    }

    /// Submits a transaction and returns the activation ID.
    ///
    /// Uses placeholder signing until `GenSigner` (GVM-815) is implemented.
    ///
    /// # Arguments
    ///
    /// * `payload` - A prepared `ActivationPayload` describing the call
    ///
    /// # Returns
    ///
    /// The `ActivationId` assigned to the submitted activation.
    ///
    /// # Errors
    ///
    /// * `SdkError::Encode` if payload serialization fails
    /// * `SdkError::Server` if the node returns a JSON-RPC error
    /// * `SdkError::Transport` if a network-level failure occurs
    pub async fn submit_activation(&self, payload: &ActivationPayload) -> Result<ActivationId> {
        let wire = self.build_tx_wire(payload)?;
        self.client
            .submit_activation(SubmitActivationRequest::new(wire))
            .await
            .map_err(SdkError::from)
    }

    /// Polls an already-submitted activation until it reaches a terminal state,
    /// follows all continuations BFS-style, and decodes the result.
    ///
    /// # Arguments
    ///
    /// * `activation_id` - The activation to wait on (returned by `submit_activation`)
    ///
    /// # Returns
    ///
    /// A `TraceOutcome` containing the decoded result and the full activation
    /// trace.
    ///
    /// # Errors
    ///
    /// * `SdkError::Server` if the node returns a JSON-RPC error
    /// * `SdkError::Transport` if a network-level failure occurs
    /// * `SdkError::ActivationPolling` if polling times out
    /// * `SdkError::TracePolling` if the trace has unexpected structure
    /// * `SdkError::ActivationResult` if result decoding fails
    pub async fn wait<R: BorshDeserialize>(
        &self,
        activation_id: ActivationId,
    ) -> Result<TraceOutcome<R>> {
        self.wait_for_outcome(activation_id).await
    }

    /// Submits a transaction and polls until the activation reaches a terminal
    /// state, then decodes the result.
    ///
    /// Equivalent to calling `submit_activation` followed by `wait`.
    /// Follows all continuations BFS-style and expects exactly one terminal
    /// activation with a result event.
    ///
    /// # Arguments
    ///
    /// * `payload` - A prepared `ActivationPayload` describing the call
    ///
    /// # Returns
    ///
    /// A `TraceOutcome` containing the decoded result and the full activation
    /// trace.
    ///
    /// # Errors
    ///
    /// * `SdkError::Encode` if payload serialization fails
    /// * `SdkError::Server` if the node returns a JSON-RPC error
    /// * `SdkError::Transport` if a network-level failure occurs
    /// * `SdkError::ActivationPolling` if polling times out
    /// * `SdkError::TracePolling` if the trace has unexpected structure
    /// * `SdkError::ActivationResult` if result decoding fails
    pub async fn submit_activation_and_wait<R: BorshDeserialize>(
        &self,
        payload: &ActivationPayload,
    ) -> Result<TraceOutcome<R>> {
        let activation_id = self.submit_activation(payload).await?;
        self.wait(activation_id).await
    }

    // -- Query methods ----------------------------------------------------

    /// Queries the current status of an activation.
    ///
    /// # Arguments
    ///
    /// * `activation_id` - The activation to query
    ///
    /// # Returns
    ///
    /// `Some(ActivationInfo)` if the activation exists, `None` otherwise.
    ///
    /// # Errors
    ///
    /// * `SdkError::Server` if the node returns a JSON-RPC error
    /// * `SdkError::Transport` if a network-level failure occurs
    pub async fn get_activation(
        &self,
        activation_id: ActivationId,
    ) -> Result<Option<ActivationInfo>> {
        self.client
            .get_activation(GetActivationRequest::new(activation_id))
            .await
            .map_err(SdkError::from)
    }

    /// Returns entity information (owner, installed components).
    ///
    /// # Arguments
    ///
    /// * `entity_id` - The entity to query
    ///
    /// # Returns
    ///
    /// A `GetEntityResponse` containing the entity owner and installed
    /// components.
    ///
    /// # Errors
    ///
    /// * `SdkError::Server` if the node returns a JSON-RPC error
    /// * `SdkError::Transport` if a network-level failure occurs
    pub async fn get_entity(&self, entity_id: EntityId) -> Result<GetEntityResponse> {
        self.client
            .get_entity(GetEntityRequest::new(entity_id))
            .await
            .map_err(SdkError::from)
    }

    /// Returns the latest finalized block index.
    ///
    /// # Returns
    ///
    /// The current finalized block index response.
    ///
    /// # Errors
    ///
    /// * `SdkError::Server` if the node returns a JSON-RPC error
    /// * `SdkError::Transport` if a network-level failure occurs or the
    ///   index is not cached yet
    pub async fn get_current_block_index(&self) -> Result<GetCurrentBlockIndexResponse> {
        self.client
            .get_current_block_index(GetCurrentBlockIndexRequest::new())
            .await
            .map_err(SdkError::from)
    }

    /// Returns an aggregated closed block for a given block index.
    ///
    /// # Arguments
    ///
    /// * `block_index` - The block number to query
    ///
    /// # Returns
    ///
    /// The aggregated `ClosedBlock` from all shards.
    ///
    /// # Errors
    ///
    /// * `SdkError::Server` if the node returns a JSON-RPC error
    /// * `SdkError::Transport` if a network-level failure occurs
    pub async fn get_block(&self, block_index: u128) -> Result<ClosedBlock> {
        self.client
            .get_block(GetBlockRequest::new(block_index.into()))
            .await
            .map_err(SdkError::from)
    }

    /// Returns component metadata and ABI.
    ///
    /// # Arguments
    ///
    /// * `component_id` - The GVM component identifier to query
    ///
    /// # Returns
    ///
    /// Component metadata including ABI, resolved ID, and owner.
    ///
    /// # Errors
    ///
    /// * `SdkError::Server` if the node returns a JSON-RPC error
    /// * `SdkError::Transport` if a network-level failure occurs
    pub async fn get_component(
        &self,
        component_id: GvmComponentId,
    ) -> Result<GetComponentResponse> {
        self.client
            .get_component(GetComponentRequest::new(component_id))
            .await
            .map_err(SdkError::from)
    }

    /// Returns the raw storage value for a component at a given key.
    ///
    /// # Arguments
    ///
    /// * `component_id` - The component to query
    /// * `key` - The storage key
    ///
    /// # Returns
    ///
    /// The raw storage bytes, or `None` if the key does not exist.
    ///
    /// # Errors
    ///
    /// * `SdkError::Server` if the node returns a JSON-RPC error
    /// * `SdkError::Transport` if a network-level failure occurs
    pub async fn get_storage_at(
        &self,
        component_id: ComponentId,
        key: H256,
    ) -> Result<Option<Base64Bytes>> {
        self.client
            .get_storage_at(GetStorageAtRequest::new(component_id, key))
            .await
            .map_err(SdkError::from)
    }

    /// Returns contract metadata and all component ABIs.
    ///
    /// # Arguments
    ///
    /// * `contract` - The GVM contract identifier to query
    ///
    /// # Returns
    ///
    /// Contract details including ABIs, code ID, and owner.
    ///
    /// # Errors
    ///
    /// * `SdkError::Server` if the node returns a JSON-RPC error
    /// * `SdkError::Transport` if a network-level failure occurs
    pub async fn get_contract(&self, contract: GvmContract) -> Result<GetContractResponse> {
        self.client
            .get_contract(GetContractRequest::new(contract))
            .await
            .map_err(SdkError::from)
    }

    /// Returns contract ABIs by contract ID.
    ///
    /// # Arguments
    ///
    /// * `contract` - The GVM contract identifier
    ///
    /// # Returns
    ///
    /// ABIs for all components in the contract.
    ///
    /// # Errors
    ///
    /// * `SdkError::Server` if the node returns a JSON-RPC error
    /// * `SdkError::Transport` if a network-level failure occurs
    pub async fn get_abi_by_contract_id(
        &self,
        contract: GvmContract,
    ) -> Result<GetAbiByContractIdResponse> {
        self.client
            .get_abi_by_contract_id(GetAbiByContractIdRequest::new(contract))
            .await
            .map_err(SdkError::from)
    }

    /// Returns contract ABIs by contract code ID.
    ///
    /// # Arguments
    ///
    /// * `contract_code_id` - The GVM contract code identifier
    ///
    /// # Returns
    ///
    /// ABIs for all components in the contract code.
    ///
    /// # Errors
    ///
    /// * `SdkError::Server` if the node returns a JSON-RPC error
    /// * `SdkError::Transport` if a network-level failure occurs
    pub async fn get_abi_by_contract_code_id(
        &self,
        contract_code_id: GvmContractCodeId,
    ) -> Result<GetAbiByContractCodeIdResponse> {
        self.client
            .get_abi_by_contract_code_id(GetAbiByContractCodeIdRequest::new(contract_code_id))
            .await
            .map_err(SdkError::from)
    }

    /// Returns trace details by transaction ID.
    ///
    /// # Arguments
    ///
    /// * `trace_id` - The trace (transaction) identifier
    ///
    /// # Returns
    ///
    /// Trace details including activation IDs.
    ///
    /// # Errors
    ///
    /// * `SdkError::Server` if the node returns a JSON-RPC error
    /// * `SdkError::Transport` if a network-level failure occurs
    pub async fn get_trace(&self, trace_id: TransactionId) -> Result<TraceInfo> {
        self.client
            .get_trace(GetTraceRequest::new(trace_id))
            .await
            .map_err(SdkError::from)
    }

    // -- Test helpers -----------------------------------------------------

    /// Bootstraps an entity via the faucet endpoint (test-only).
    ///
    /// # Arguments
    ///
    /// * `entity_id` - The entity to create
    ///
    /// # Returns
    ///
    /// The faucet activation ID.
    ///
    /// # Errors
    ///
    /// * `SdkError::Server` if the node returns a JSON-RPC error
    /// * `SdkError::Transport` if a network-level failure occurs
    pub async fn entity_faucet(&self, entity_id: EntityId) -> Result<ActivationId> {
        self.client
            .entity_faucet(EntityFaucetRequest::new(entity_id))
            .await
            .map_err(SdkError::from)
    }

    /// Funds an account with a specific amount (test-only).
    ///
    /// # Arguments
    ///
    /// * `entity_id` - The entity to fund
    /// * `amount` - The amount to fund
    ///
    /// # Returns
    ///
    /// `true` on success.
    ///
    /// # Errors
    ///
    /// * `SdkError::Server` if the node returns a JSON-RPC error
    /// * `SdkError::Transport` if a network-level failure occurs
    pub async fn fund_account(&self, entity_id: EntityId, amount: Amount) -> Result<bool> {
        self.client
            .fund_account(FundAccountRequest::new(entity_id, amount))
            .await
            .map_err(SdkError::from)
    }

    /// Resets blockchain state to genesis (test-only).
    ///
    /// # Returns
    ///
    /// `true` on success.
    ///
    /// # Errors
    ///
    /// * `SdkError::Server` if the node returns a JSON-RPC error
    /// * `SdkError::Transport` if a network-level failure occurs
    pub async fn reset_state(&self) -> Result<bool> {
        self.client.reset_state().await.map_err(SdkError::from)
    }

    // -- Private helpers --------------------------------------------------

    fn build_function_call(func: &str, args_bytes: &[u8]) -> FunctionCall {
        FunctionCall::new(func, args_bytes.to_vec())
    }

    /// Serializes a `ActivationPayload` into the Borsh-encoded `ExternalActivation`
    /// wire format, wrapped in `Base64Bytes`.
    ///
    /// Exposed so callers can build the wire bytes for use with lower-level RPCs
    /// (e.g. `simulate_activation`) without submitting the transaction.
    pub fn build_tx_wire(&self, payload: &ActivationPayload) -> Result<Base64Bytes> {
        let call_data = Self::build_function_call(payload.func(), payload.args_bytes());
        let mut component_call =
            ComponentCall::new(*payload.component_id(), payload.func(), call_data.input);
        if let Some(m) = payload.metadata() {
            component_call = component_call.with_metadata(m.clone());
        }
        // TODO(CORE-561): Replace placeholders with canonical signing (GenSigner, GVM-815).
        let external = ExternalActivation::builder()
            .component_call(component_call)
            .to(*payload.component_id().component_entity_id())
            .signer(EddsaPublicKey::from(*payload.signer_entity_id().as_array()))
            .signature(EddsaSignature::new([0u8; 64]))
            .version(ExternalActivationVersion::new(self.config.version()))
            .chain_id(ChainId::new(self.config.chain_id()))
            .valid_until_block(self.config.valid_until_block())
            .payload_encoding_version(PayloadEncodingVersion::new(
                self.config.payload_encoding_version(),
            ))
            .build();
        let bytes = borsh::to_vec(&external).map_err(|err| SdkError::Encode(err.to_string()))?;
        Ok(Base64Bytes::from(Bytes::from(bytes)))
    }

    fn build_view_payload(&self, payload: &ViewPayload) -> Result<Base64Bytes> {
        let call_data = Self::build_function_call(payload.func(), payload.args_bytes());
        let component_call =
            ComponentCall::new(*payload.component_id(), payload.func(), call_data.input);
        let read_only = ReadOnlyActivation::new(component_call, payload.sender_entity_id());
        let bytes = borsh::to_vec(&read_only).map_err(|err| SdkError::Encode(err.to_string()))?;
        Ok(Base64Bytes::from(Bytes::from(bytes)))
    }

    async fn poll_until_terminal(&self, activation_id: ActivationId) -> Result<ActivationInfo> {
        if self.poll_config.max_attempts() == 0 {
            return Err(SdkError::ActivationPolling(
                ActivationPollingError::MaxAttemptsZero,
            ));
        }

        let mut saw_any_info = false;

        for attempt in 0..self.poll_config.max_attempts() {
            if let Some(info) = self.get_activation(activation_id).await? {
                saw_any_info = true;
                if is_terminal_status(&info.status) {
                    return Ok(info);
                }
            }

            if attempt.saturating_add(1) < self.poll_config.max_attempts() {
                self.wait_strategy
                    .sleep(self.poll_config.poll_interval())
                    .await;
            }
        }

        if !saw_any_info {
            return Err(SdkError::ActivationPolling(
                ActivationPollingError::ActivationInfoNotAvailable {
                    activation_id: activation_id.to_string(),
                    max_attempts: self.poll_config.max_attempts(),
                },
            ));
        }

        Err(SdkError::ActivationPolling(
            ActivationPollingError::ActivationNotTerminal {
                activation_id: activation_id.to_string(),
                max_attempts: self.poll_config.max_attempts(),
            },
        ))
    }

    // TODO(GVM-859): Replace BFS traversal with a single `get_activations_by_trace_id` RPC call.
    async fn collect_all_activations(
        &self,
        root_activation_id: ActivationId,
    ) -> Result<Vec<ActivationInfo>> {
        let mut pending = VecDeque::from([root_activation_id]);
        let mut visited = HashSet::new();
        let mut all_activations = Vec::new();

        while let Some(current) = pending.pop_front() {
            if !visited.insert(current) {
                return Err(SdkError::TracePolling(
                    TracePollingError::ActivationCycleDetected {
                        activation_id: current.to_string(),
                    },
                ));
            }

            let info = self.poll_until_terminal(current).await?;
            all_activations.push(info.clone());

            for continuation in &info.continuations {
                pending.push_back(*continuation);
            }
        }

        Ok(all_activations)
    }

    // TODO(GVM-860): Handle spawn-heavy traces where multiple leaves carry result events.
    async fn wait_for_outcome<R: BorshDeserialize>(
        &self,
        activation_id: ActivationId,
    ) -> Result<TraceOutcome<R>> {
        let all_activations = self.collect_all_activations(activation_id).await?;

        let terminals: Vec<&ActivationInfo> = all_activations
            .iter()
            .filter(|a| {
                a.continuations.is_empty() && find_activation_result_event(&a.events).is_some()
            })
            .collect();

        let terminal = match terminals.as_slice() {
            [one] => *one,
            [] => {
                return Err(SdkError::TracePolling(
                    TracePollingError::NoRootActivationResult,
                ));
            }
            _ => {
                return Err(SdkError::TracePolling(
                    TracePollingError::TooManyActivationResults {
                        expected: 1,
                        activations: all_activations,
                    },
                ));
            }
        };

        let result = decode_activation_result(terminal).map_err(SdkError::from)?;
        let terminal_info = terminal.clone();

        Ok(TraceOutcome::new(result, all_activations, terminal_info))
    }
}

#[cfg(test)]
mod tests;
