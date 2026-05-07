use std::collections::BTreeMap;
use std::sync::Arc;

use borsh::BorshSerialize;
use bytes::Bytes;
use gen_activation_wire::encode_gvm_read_only_operations_payload;
use gen_rpc_client::types::{
    ActivationId, ActivationInfo, Base64Bytes, ClosedBlock, SimulateActivationResponse, TraceInfo,
    ViewResult,
};
use gen_rpc_client::{ClientConfig, GenRpcApiClient, HttpClient};
use gen_rpc_wire::{
    EXTERNAL_ACTIVATION_PAYLOAD_ENCODING_VERSION, EXTERNAL_ACTIVATION_VERSION,
    ExternalActivationHeader, GenExternalActivation, GenReadOnlyActivation,
    GvmWireReadOnlyOperation, SignableGenExternalActivation,
};
use gen_types::AmountInSubunits;
use rpc_types::{
    GetAbiByContractCodeIdRequest, GetAbiByContractCodeIdResponse, GetAbiByContractIdRequest,
    GetAbiByContractIdResponse, GetAccountRequest, GetAccountResponse, GetActivationRequest,
    GetBalanceRequest, GetBalancesRequest, GetBalancesResponse, GetBlockRequest,
    GetComponentRequest, GetComponentResponse, GetContractRequest, GetContractResponse,
    GetCurrentBlockIndexRequest, GetCurrentBlockIndexResponse, GetStorageAtRequest,
    GetTraceRequest, GetVersionRequest, GetVersionResponse, SimulateActivationRequest,
    SubmitActivationRequest, ViewRequest,
};
use vm_primitives::gvm::{GvmAccount, GvmComponentId, GvmContract, GvmContractCodeId};
use vm_primitives::{
    ComponentId, EddsaSignature, H256, TransactionId,
    external_activation::{
        ActivationTag, ChainId, ExternalActivationVersion, PayloadEncodingVersion,
    },
};

pub use crate::payload::{ActivationPayload, ViewPayload};

use crate::activation_info_polling::ActivationInfoPollConfig;
use crate::activation_info_polling::is_terminal_status;
use crate::activation_options::ActivationOptions;
use crate::activation_result::TraceOutcome;
use crate::activation_tree::{ActivationTree, collect_activation_tree};
use crate::errors::{ActivationPollingError, Result, SdkError, TransportError};
use crate::faucet::FaucetTransferOptions;
use crate::gen_signer::{EddsaSigner, GenPublicKey, GenSigner, SignerError};
use crate::wait_strategy::{TokioSleepStrategy, WaitStrategy};

const PLACEHOLDER_EXTERNAL_ACTIVATION_CHAIN_ID: ChainId = ChainId::new(1);

/// Wire-format configuration for external activations.
///
/// Controls the protocol version, chain ID, and payload encoding version
/// written into every canonical wire `GenExternalActivation` by `GenClient`.
///
/// Per-submission options such as the valid-until-block horizon and the
/// activation tag are supplied at call time via `ActivationOptions`.
#[derive(Clone, Debug, bon::Builder)]
pub struct GenClientConfig {
    version: u8,
    chain_id: u32,
    payload_encoding_version: u8,
}

impl Default for GenClientConfig {
    fn default() -> Self {
        Self {
            version: EXTERNAL_ACTIVATION_VERSION.as_u8(),
            chain_id: PLACEHOLDER_EXTERNAL_ACTIVATION_CHAIN_ID.as_u32(),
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

    pub fn payload_encoding_version(&self) -> u8 {
        self.payload_encoding_version
    }

    /// Builds the canonical wire header for an external activation by
    /// combining this client-wide chain config with per-submission options.
    ///
    /// Lets callers produce a correctly-shaped `ExternalActivationHeader`
    /// without owning a `GenClient` or restating the version / chain-id /
    /// payload-encoding-version plumbing at every site.
    pub fn external_activation_header(
        &self,
        options: &ActivationOptions,
    ) -> ExternalActivationHeader {
        ExternalActivationHeader::builder()
            .version(ExternalActivationVersion::new(self.version))
            .chain_id(ChainId::new(self.chain_id))
            .valid_until_block(options.valid_until_block_or_default())
            .payload_encoding_version(PayloadEncodingVersion::new(self.payload_encoding_version))
            .build()
    }
}

/// Identity-free runtime orchestration layer for the Gen blockchain.
///
/// Wraps a `GenRpcApiClient` (typically an HTTP or WebSocket JSON-RPC
/// client) and provides the payload-first lifecycle: build a payload, inspect
/// it, then submit_activation / view / simulate_activation through this client.
///
/// `GenClient` holds no sender or signer identity. State-changing calls remain
/// unsigned until they are turned into canonical signable activations, while
/// read-only calls keep the caller on `ViewPayload.sender_account`.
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
        Self::new_http_with_rpc_config(new_http_rpc_config_without_default_headers(url))
    }

    /// Creates a new `GenClient` using a caller-provided transport configuration.
    pub fn new_http_with_rpc_config(rpc_config: ClientConfig) -> Result<Self> {
        let client = gen_rpc_client::new_http_client(rpc_config).map_err(|err| {
            TransportError::BackendInitFailed {
                message: err.to_string(),
            }
        })?;
        Ok(Self {
            client,
            wait_strategy: Arc::new(TokioSleepStrategy),
            poll_config: ActivationInfoPollConfig::default(),
            config: GenClientConfig::default(),
        })
    }

    /// Exposes the underlying `GenRpcApiClient` for direct RPC access.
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

    /// Returns the server's reported artifact release version and RPC protocol version.
    pub async fn get_version(&self) -> Result<GetVersionResponse> {
        self.client
            .get_version(GetVersionRequest::new())
            .await
            .map_err(SdkError::from)
    }

    /// Builds the canonical unsigned activation that will later be signed,
    /// using default activation options.
    pub fn build_signable_activation(
        &self,
        signer_public_key: &GenPublicKey,
        payload: &ActivationPayload,
    ) -> Result<SignableGenExternalActivation> {
        self.build_signable_activation_with_options(
            signer_public_key,
            payload,
            &ActivationOptions::default(),
        )
    }

    /// Builds the canonical unsigned activation that will later be signed.
    ///
    /// `options` supplies the per-submission `valid_until_block` horizon and
    /// activation tag.
    pub fn build_signable_activation_with_options(
        &self,
        signer_public_key: &GenPublicKey,
        payload: &ActivationPayload,
        options: &ActivationOptions,
    ) -> Result<SignableGenExternalActivation> {
        Ok(payload.to_signable(
            signer_public_key,
            self.header_for(options),
            options.tag_or_default(),
        )?)
    }

    fn header_for(&self, options: &ActivationOptions) -> ExternalActivationHeader {
        self.config.external_activation_header(options)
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
    /// * `signer_public_key` - The public key of the signer whose identity will
    ///   appear in the simulated activation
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
        signer_public_key: &GenPublicKey,
        block_index: Option<rpc_types::BlockIndex>,
    ) -> Result<SimulateActivationResponse> {
        self.simulate_activation_with_options(
            payload,
            signer_public_key,
            block_index,
            &ActivationOptions::default(),
        )
        .await
    }

    /// Simulates a transaction without submitting it to the network, using
    /// caller-supplied activation options.
    pub async fn simulate_activation_with_options(
        &self,
        payload: &ActivationPayload,
        signer_public_key: &GenPublicKey,
        block_index: Option<rpc_types::BlockIndex>,
        options: &ActivationOptions,
    ) -> Result<SimulateActivationResponse> {
        let signable_activation =
            self.build_signable_activation_with_options(signer_public_key, payload, options)?;
        self.simulate_signable_activation(&signable_activation, block_index)
            .await
    }

    /// Simulates a pre-built canonical unsigned activation without submitting it.
    ///
    /// # Arguments
    ///
    /// * `activation` - The canonical unsigned activation produced by `build_signable_activation`
    /// * `block_index` - Optional block index to simulate against
    ///
    /// # Returns
    ///
    /// Per-activation simulation results.
    ///
    /// # Errors
    ///
    /// * `SdkError::Encode` if activation serialization fails
    /// * `SdkError::Server` if the node returns a JSON-RPC error
    /// * `SdkError::Transport` if a network-level failure occurs
    pub async fn simulate_signable_activation(
        &self,
        activation: &SignableGenExternalActivation,
        block_index: Option<rpc_types::BlockIndex>,
    ) -> Result<SimulateActivationResponse> {
        let wire = self.build_simulation_wire(activation)?;

        self.client
            .simulate_activation(SimulateActivationRequest::new(wire, block_index))
            .await
            .map_err(SdkError::from)
    }

    /// Submits a transaction and returns the activation ID.
    ///
    /// # Arguments
    ///
    /// * `activation` - A canonical signed activation ready for submission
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
    pub async fn submit_activation(
        &self,
        activation: &GenExternalActivation,
    ) -> Result<ActivationId> {
        let wire = self.build_signed_activation_wire(activation)?;
        self.client
            .submit_activation(SubmitActivationRequest::new(wire))
            .await
            .map_err(SdkError::from)
    }

    /// Builds, signs, and submits a transaction in one step.
    ///
    /// Equivalent to:
    /// 1. build the canonical activation header from this client's config
    /// 2. sign the `ActivationPayload` with `signer`
    /// 3. submit the signed activation
    ///
    /// `signer` may be any [`EddsaSigner`] — the in-process [`GenSigner`]
    /// or a custom KMS / HSM adapter.
    ///
    /// # Arguments
    ///
    /// * `signer` - The signer that will authorize the activation
    /// * `payload` - A prepared `ActivationPayload` describing the call
    ///
    /// # Returns
    ///
    /// The `ActivationId` assigned to the submitted activation.
    ///
    /// # Errors
    ///
    /// * `SdkError::Signer` if building the canonical activation fails
    /// * `SdkError::EddsaSigner` if the signer adapter rejects the request
    /// * `SdkError::Encode` if payload serialization fails
    /// * `SdkError::Server` if the node returns a JSON-RPC error
    /// * `SdkError::Transport` if a network-level failure occurs
    pub async fn sign_and_submit_activation<S: EddsaSigner>(
        &self,
        signer: &S,
        payload: &ActivationPayload,
    ) -> Result<ActivationId> {
        self.sign_and_submit_activation_with_options(signer, payload, &ActivationOptions::default())
            .await
    }

    /// Builds, signs, and submits a transaction in one step, using
    /// caller-supplied activation options.
    pub async fn sign_and_submit_activation_with_options<S: EddsaSigner>(
        &self,
        signer: &S,
        payload: &ActivationPayload,
        options: &ActivationOptions,
    ) -> Result<ActivationId> {
        let signable =
            self.build_signable_activation_with_options(signer.public_key(), payload, options)?;
        let activation = signer.sign_activation(signable).await?;
        self.submit_activation(&activation).await
    }

    /// Polls an already-submitted activation until it reaches a terminal state
    /// and follows all continuations BFS-style.
    ///
    /// # Arguments
    ///
    /// * `activation_id` - The activation to wait on (returned by `submit_activation`)
    ///
    /// # Returns
    ///
    /// A `TraceOutcome` containing the raw result bytes and the full activation
    /// trace.
    ///
    /// # Errors
    ///
    /// * `SdkError::Server` if the node returns a JSON-RPC error
    /// * `SdkError::Transport` if a network-level failure occurs
    /// * `SdkError::ActivationPolling` if polling times out
    /// * `SdkError::TracePolling` if the trace has unexpected structure
    pub async fn wait(&self, activation_id: ActivationId) -> Result<TraceOutcome> {
        self.wait_for_outcome(activation_id).await
    }

    /// Submits a transaction and polls until the activation reaches a terminal
    /// state.
    ///
    /// Equivalent to calling `submit_activation` followed by `wait`.
    /// Follows all continuations BFS-style and expects exactly one terminal
    /// activation with a result event.
    ///
    /// # Arguments
    ///
    /// * `activation` - A canonical signed activation ready for submission
    ///
    /// # Returns
    ///
    /// A `TraceOutcome` containing the raw result bytes and the full activation
    /// trace.
    ///
    /// # Errors
    ///
    /// * `SdkError::Encode` if payload serialization fails
    /// * `SdkError::Server` if the node returns a JSON-RPC error
    /// * `SdkError::Transport` if a network-level failure occurs
    /// * `SdkError::ActivationPolling` if polling times out
    /// * `SdkError::TracePolling` if the trace has unexpected structure
    pub async fn submit_activation_and_wait(
        &self,
        activation: &GenExternalActivation,
    ) -> Result<TraceOutcome> {
        let activation_id = self.submit_activation(activation).await?;
        self.wait(activation_id).await
    }

    /// Builds, signs, submits, and waits for a transaction in one step.
    ///
    /// Equivalent to calling `sign_and_submit_activation` followed by `wait`.
    ///
    /// # Arguments
    ///
    /// * `signer` - The signer that will authorize the activation
    /// * `payload` - A prepared `ActivationPayload` describing the call
    ///
    /// # Returns
    ///
    /// A `TraceOutcome` containing the raw result bytes and the full activation
    /// trace.
    ///
    /// # Errors
    ///
    /// * `SdkError::Signer` if activation signing fails
    /// * `SdkError::Encode` if payload serialization fails
    /// * `SdkError::Server` if the node returns a JSON-RPC error
    /// * `SdkError::Transport` if a network-level failure occurs
    /// * `SdkError::ActivationPolling` if polling times out
    /// * `SdkError::TracePolling` if the trace has unexpected structure
    pub async fn sign_and_submit_and_wait_activation<S: EddsaSigner>(
        &self,
        signer: &S,
        payload: &ActivationPayload,
    ) -> Result<TraceOutcome> {
        self.sign_and_submit_and_wait_activation_with_options(
            signer,
            payload,
            &ActivationOptions::default(),
        )
        .await
    }

    /// Builds, signs, submits, and waits for a transaction in one step, using
    /// caller-supplied activation options.
    pub async fn sign_and_submit_and_wait_activation_with_options<S: EddsaSigner>(
        &self,
        signer: &S,
        payload: &ActivationPayload,
        options: &ActivationOptions,
    ) -> Result<TraceOutcome> {
        let activation_id = self
            .sign_and_submit_activation_with_options(signer, payload, options)
            .await?;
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
        match self
            .client
            .get_activation(GetActivationRequest::new(activation_id))
            .await
        {
            Ok(response) => Ok(Some(response.into())),
            Err(error) => {
                let sdk_error = SdkError::from(error);
                if Self::is_activation_not_found_error(&sdk_error) {
                    return Ok(None);
                }
                Err(sdk_error)
            }
        }
    }

    /// Returns entity information (owner, installed components).
    ///
    /// # Arguments
    ///
    /// * `entity_id` - The entity to query
    ///
    /// # Returns
    ///
    /// A `GetAccountResponse` containing the account owner and installed
    /// components.
    ///
    /// # Errors
    ///
    /// * `SdkError::Server` if the node returns a JSON-RPC error
    /// * `SdkError::Transport` if a network-level failure occurs
    pub async fn get_account(&self, account: GvmAccount) -> Result<GetAccountResponse> {
        self.client
            .get_account(GetAccountRequest::new(account))
            .await
            .map_err(SdkError::from)
    }

    /// Returns the default GEN token balance for an account.
    ///
    /// # Arguments
    ///
    /// * `account` - The account to query
    ///
    /// # Returns
    ///
    /// The configured default GEN balance amount for the account.
    ///
    /// # Errors
    ///
    /// * `SdkError::Server` if the node returns a JSON-RPC error
    /// * `SdkError::Transport` if a network-level failure occurs
    pub async fn get_balance(&self, account: GvmAccount) -> Result<gen_rpc_client::types::Amount> {
        self.client
            .get_balance(GetBalanceRequest::new(account))
            .await
            .map_err(SdkError::from)
    }

    /// Returns all fungible balances for an account.
    ///
    /// # Arguments
    ///
    /// * `account` - The account to query
    ///
    /// # Returns
    ///
    /// A `GetBalancesResponse` containing balances keyed by contract.
    ///
    /// # Errors
    ///
    /// * `SdkError::Server` if the node returns a JSON-RPC error
    /// * `SdkError::Transport` if a network-level failure occurs
    pub async fn get_balances(&self, account: GvmAccount) -> Result<GetBalancesResponse> {
        self.client
            .get_balances(GetBalancesRequest::new(account))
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
    pub async fn get_block(&self, block_index: u64) -> Result<ClosedBlock> {
        self.client
            .get_block(GetBlockRequest::new(block_index.into()))
            .await
            .map(|response| response.into_closed_block())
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
            .map(|response| response.into_trace_info())
            .map_err(SdkError::from)
    }

    // -- Faucet helpers ---------------------------------------------------

    /// Submits a faucet-signed `Account::create_entity_with_id(account)`
    /// activation, creating an empty canonically-owned account at `account`.
    ///
    /// # Errors
    ///
    /// * `SdkError::Encode` if the payload cannot be built
    /// * `SdkError::Server` if the node returns a JSON-RPC error
    /// * `SdkError::Transport` if a network-level failure occurs
    pub async fn create_account(&self, account: GvmAccount) -> Result<ActivationId> {
        let payload =
            crate::faucet::build_create_account_payload(account).map_err(SdkError::Encode)?;
        let activation = self.sign_with_faucet_key(&payload, ActivationTag::ZERO)?;
        self.submit_activation(&activation).await
    }

    /// Submits a faucet-signed `transfer` (or `transfer_with_confirmation`
    /// when `options.with_confirmation` is true) from the faucet's holder
    /// for `options.token_contract` (defaults to the genesis FT) to
    /// `account`'s holder. If `account` does not exist, the FT contract
    /// auto-creates it via the receive-failure callback, so a single
    /// `faucet` activation can both create and fund a fresh account.
    ///
    /// Construct `options` via `FaucetTransferOptions::builder()`.
    ///
    /// # Errors
    ///
    /// * `SdkError::Encode` if the payload cannot be built
    /// * `SdkError::Server` if the node returns a JSON-RPC error
    /// * `SdkError::Transport` if a network-level failure occurs
    pub async fn faucet(
        &self,
        account: GvmAccount,
        amount: AmountInSubunits,
        options: FaucetTransferOptions,
    ) -> Result<ActivationId> {
        let payload = crate::faucet::build_transfer_payload(account, amount, options)
            .map_err(SdkError::Encode)?;
        let activation = self.sign_with_faucet_key(&payload, options.tag())?;
        self.submit_activation(&activation).await
    }

    // -- Private helpers --------------------------------------------------

    fn encode_borsh_payload<T: BorshSerialize>(payload: &T) -> Result<Base64Bytes> {
        let bytes = borsh::to_vec(payload).map_err(|err| SdkError::Encode(err.to_string()))?;
        Ok(Base64Bytes::from(Bytes::from(bytes)))
    }

    fn is_activation_not_found_error(error: &SdkError) -> bool {
        matches!(
            error,
            SdkError::Server(crate::errors::ServerError::JsonRpc {
                data: Some(data),
                ..
            }) if data.is_activation_not_found()
        )
    }

    fn build_signed_activation_wire(
        &self,
        activation: &GenExternalActivation,
    ) -> Result<Base64Bytes> {
        Self::encode_borsh_payload(activation)
    }

    fn build_simulation_wire(
        &self,
        activation: &SignableGenExternalActivation,
    ) -> Result<Base64Bytes> {
        let signed_activation = activation
            .clone()
            .into_signed(EddsaSignature::new([0; 64]))
            .map_err(SignerError::ActivationWireSerialize)?;
        Self::encode_borsh_payload(&signed_activation)
    }

    fn sign_with_faucet_key(
        &self,
        payload: &ActivationPayload,
        tag: ActivationTag,
    ) -> Result<GenExternalActivation> {
        let faucet_private_key_bytes =
            zeroize::Zeroizing::new(crate::faucet::private_key().to_bytes());
        let faucet_signer =
            GenSigner::from_private_key_bytes(&faucet_private_key_bytes).map_err(SdkError::from)?;
        let options = ActivationOptions::default();
        faucet_signer
            .sign_activation_payload_with_tag(payload, self.header_for(&options), tag)
            .map_err(SdkError::from)
    }

    fn build_view_payload(&self, payload: &ViewPayload) -> Result<Base64Bytes> {
        let wire_operation =
            GvmWireReadOnlyOperation::from_component_call(payload.component_call().clone());
        let operations_payload = encode_gvm_read_only_operations_payload(&[wire_operation])
            .map_err(|err| SdkError::Encode(err.to_string()))?;
        let read_only = GenReadOnlyActivation::new(
            *payload.component().component_entity_id(),
            operations_payload.into(),
        );
        Self::encode_borsh_payload(&read_only)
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

    /// Waits for the entire activation tree rooted at `activation_id` to reach
    /// terminal status and returns all collected activations.
    ///
    /// This is the correct completion primitive for fan-out async flows where
    /// work continues in spawned continuations after the root activation returns.
    pub async fn wait_for_tree_completion(
        &self,
        root_activation_id: ActivationId,
    ) -> Result<ActivationTree> {
        collect_activation_tree(root_activation_id, async |activation_id| {
            self.poll_until_terminal(activation_id).await
        })
        .await
    }

    // TODO(GVM-860): Handle spawn-heavy traces where multiple leaves carry result events.
    async fn wait_for_outcome(&self, activation_id: ActivationId) -> Result<TraceOutcome> {
        self.wait_for_tree_completion(activation_id)
            .await?
            .into_trace_outcome()
    }
}

pub(crate) fn new_http_rpc_config_without_default_headers(url: &str) -> ClientConfig {
    ClientConfig::builder()
        .server_url(url.to_owned())
        .headers(BTreeMap::new())
        .build()
}

#[cfg(test)]
mod tests;
