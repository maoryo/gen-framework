use std::collections::BTreeMap;
use std::time::Duration;

use borsh::BorshSerialize;
use bytes::Bytes;
use gen_activation_wire::encode_gvm_read_only_operations_payload;
use gen_rpc_client::{
    ClientConfig, HttpClient,
    errors::GenJsonRpcError,
    types::{
        ActivationId, ActivationInfo, Amount, Base64Bytes, ClosedBlock, SimulateActivationResponse,
        TraceInfo, ViewResult,
    },
};
use gen_rpc_wire::{
    EXTERNAL_ACTIVATION_PAYLOAD_ENCODING_VERSION, EXTERNAL_ACTIVATION_VERSION,
    ExternalActivationHeader, GenExternalActivation, GenReadOnlyActivation,
    GvmWireReadOnlyOperation, SignableGenExternalActivation,
    auto_valid_until_block_from_current_block,
};
use gen_types::AmountInSubunits;
use rpc_types::{
    GetAbiByContractCodeIdRequest, GetAbiByContractCodeIdResponse, GetAbiByContractIdRequest,
    GetAbiByContractIdResponse, GetAccountRequest, GetAccountResponse, GetBalanceRequest,
    GetBalancesRequest, GetBalancesResponse, GetBlockRequest, GetComponentRequest,
    GetComponentResponse, GetContractRequest, GetContractResponse, GetCurrentBlockIndexResponse,
    GetStorageAtRequest, GetTraceRequest, GetVersionResponse, SimulateActivationRequest,
    SubmitActivationRequest, ViewRequest,
};
use vm_primitives::{
    BlockIndex, ComponentId, EddsaSignature, EntityId, H256, TransactionId,
    external_activation::{ChainId, ExternalActivationVersion, PayloadEncodingVersion},
    gvm::{GvmAccount, GvmComponentId, GvmContract, GvmContractCodeId},
};

pub use crate::payload::{ActivationPayload, ViewPayload};

use crate::activation_info_polling::ActivationInfoPollConfig;
use crate::activation_options::ActivationOptions;
use crate::activation_result::TraceOutcome;
use crate::activation_tree::{ActivationTree, collect_activation_tree};
use crate::contract_clients::genesis::fungible_token::{holder as ft_holder, self_refs};
use crate::errors::{ActivationPollingError, Result, SdkError, ServerError, TransportError};
use crate::transfer::holder_account_alias;

use crate::faucet;
use crate::gen_signer::{EddsaSigner, GenPublicKey, SignerError};
use crate::transfer::TransferOptions;
use crate::wait_strategy::{TokioSleepStrategy, WaitStrategy};

mod rpc_transport;

pub use rpc_transport::{GenClientRpcTransport, GrpcTransport, JsonRpcTransport};

const PLACEHOLDER_EXTERNAL_ACTIVATION_CHAIN_ID: ChainId = ChainId::new(1);
const VALID_UNTIL_BLOCK_CACHE_RETRY_ATTEMPTS: usize = 20;
const VALID_UNTIL_BLOCK_CACHE_RETRY_DELAY: Duration = Duration::from_millis(50);
const LATEST_FINALIZED_BLOCK_INDEX_NOT_CACHED_YET: &str =
    "latest finalized block index is not cached yet";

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

    /// Builds an external-activation header from this config and an explicitly
    /// resolved `valid_until_block`.
    pub fn external_activation_header(
        &self,
        valid_until_block: BlockIndex,
    ) -> ExternalActivationHeader {
        ExternalActivationHeader::builder()
            .version(ExternalActivationVersion::new(self.version()))
            .chain_id(ChainId::new(self.chain_id()))
            .valid_until_block(valid_until_block)
            .payload_encoding_version(PayloadEncodingVersion::new(self.payload_encoding_version()))
            .build()
    }
}

/// Identity-free runtime orchestration layer for the Gen blockchain.
///
/// Wraps JSON-RPC (jsonrpsee [`HttpClient`]) or gRPC (`gen_rpc_client::GrpcClient`) and provides the payload-first lifecycle: build a
/// payload, inspect it, then submit_activation / view / simulate_activation through
/// this client.
///
/// `GenClient` holds no sender or signer identity. State-changing calls remain
/// unsigned until they are turned into canonical signable activations, while
/// read-only calls keep the caller on `ViewPayload.sender_account`.
#[derive(Clone)]
pub struct GenClient<TTransport = JsonRpcTransport, TWaitStrategy = TokioSleepStrategy> {
    transport: TTransport,
    wait_strategy: TWaitStrategy,
    poll_config: ActivationInfoPollConfig,
    config: GenClientConfig,
}

pub type GenJsonRpcClient = GenClient<JsonRpcTransport, TokioSleepStrategy>;
pub type GenGrpcClient = GenClient<GrpcTransport, TokioSleepStrategy>;

fn map_transport_init_error(error: GenJsonRpcError) -> TransportError {
    match error {
        GenJsonRpcError::JsonRpcHttpClient(message) | GenJsonRpcError::GrpcClient(message) => {
            TransportError::InvalidUrl { message }
        }
        GenJsonRpcError::JsonRpcWsClient(message) => TransportError::BackendInitFailed { message },
    }
}

#[bon::bon]
impl<TWaitStrategy> GenClient<JsonRpcTransport, TWaitStrategy>
where
    TWaitStrategy: WaitStrategy,
{
    /// Creates a `GenClient` from an existing jsonrpsee JSON-RPC [`HttpClient`]
    /// with custom wait strategy, poll configuration, and chain config.
    ///
    /// `config` defaults to `GenClientConfig::default()` (testnet) when
    /// omitted.
    #[builder]
    pub fn new(
        client: HttpClient,
        wait_strategy: TWaitStrategy,
        poll_config: ActivationInfoPollConfig,
        #[builder(default)] config: GenClientConfig,
    ) -> Self {
        Self {
            transport: JsonRpcTransport::new(client),
            wait_strategy,
            poll_config,
            config,
        }
    }
}

impl GenClient<JsonRpcTransport, TokioSleepStrategy> {
    /// Creates a new `GenClient` connected to the given JSON-RPC endpoint URL.
    ///
    /// Uses default wait strategy, poll config, and chain config (testnet).
    ///
    /// # Arguments
    ///
    /// * `url` - Validator JSON-RPC base URL (typically `http://` or `https://`)
    ///
    /// # Returns
    ///
    /// A `GenClient` with default configuration.
    ///
    /// # Errors
    ///
    /// * `SdkError::Transport` if the URL is invalid or the JSON-RPC client cannot
    ///   be constructed
    pub fn new_json_rpc(url: &str) -> Result<GenJsonRpcClient> {
        GenClient::<JsonRpcTransport, TokioSleepStrategy>::new_json_rpc_with_rpc_config(
            json_rpc_client_config_without_default_headers(url),
        )
    }

    /// Creates a new `GenClient` using a caller-provided transport configuration.
    pub fn new_json_rpc_with_rpc_config(rpc_config: ClientConfig) -> Result<GenJsonRpcClient> {
        let client =
            gen_rpc_client::new_json_rpc_client(rpc_config).map_err(map_transport_init_error)?;
        Ok(GenClient {
            transport: JsonRpcTransport::new(client),
            wait_strategy: TokioSleepStrategy,
            poll_config: ActivationInfoPollConfig::default(),
            config: GenClientConfig::default(),
        })
    }
}

impl GenClient<GrpcTransport, TokioSleepStrategy> {
    /// Creates a new `GenClient` connected to the given gRPC RPC endpoint.
    pub fn new_grpc(url: &str) -> Result<GenGrpcClient> {
        GenClient::<GrpcTransport, TokioSleepStrategy>::new_grpc_with_rpc_config(
            ClientConfig::builder().server_url(url.to_owned()).build(),
            GenClientConfig::default(),
        )
    }

    pub fn new_grpc_with_rpc_config(
        rpc_config: ClientConfig,
        config: GenClientConfig,
    ) -> Result<GenGrpcClient> {
        let client =
            gen_rpc_client::new_grpc_client(rpc_config).map_err(map_transport_init_error)?;
        Ok(GenClient {
            transport: GrpcTransport::new(client),
            wait_strategy: TokioSleepStrategy,
            poll_config: ActivationInfoPollConfig::default(),
            config,
        })
    }
}

impl<TTransport, TWaitStrategy> GenClient<TTransport, TWaitStrategy>
where
    TTransport: GenClientRpcTransport,
    TWaitStrategy: WaitStrategy,
{
    /// Returns the normalized RPC transport (JSON-RPC or gRPC).
    ///
    /// Exposes the same RPC methods as [`GenClient`] (for example `rpc_get_version`) on the
    /// active backend. For behavior not on this surface, construct a `gen_rpc_client` client
    /// separately.
    pub fn rpc_transport(&self) -> &TTransport {
        &self.transport
    }

    pub fn poll_config(&self) -> &ActivationInfoPollConfig {
        &self.poll_config
    }

    pub fn wait_strategy(&self) -> &TWaitStrategy {
        &self.wait_strategy
    }

    pub fn config(&self) -> &GenClientConfig {
        &self.config
    }

    async fn sleep_before_next_poll(
        &self,
        attempt_index: usize,
        max_attempts: usize,
        interval: Duration,
    ) {
        if attempt_index.saturating_add(1) < max_attempts {
            self.wait_strategy.sleep(interval).await;
        }
    }

    /// Returns the server's reported artifact release version and RPC protocol version.
    pub async fn get_version(&self) -> Result<GetVersionResponse> {
        self.transport.rpc_get_version().await
    }

    /// Returns the current finalized block plus the SDK's short validity buffer.
    pub async fn get_fresh_valid_until_block(&self) -> Result<BlockIndex> {
        for attempt in 0..VALID_UNTIL_BLOCK_CACHE_RETRY_ATTEMPTS {
            match self.get_current_block_index().await {
                Ok(current_block_index) => {
                    return auto_valid_until_block_from_current_block(BlockIndex::new(
                        current_block_index.block_index().value(),
                    ))
                    .ok_or_else(|| {
                        SdkError::Server(ServerError::Other {
                            message: "resolved fresh valid_until_block overflowed".to_owned(),
                        })
                    });
                }
                Err(error)
                    if Self::should_retry_missing_finalized_block_index(&error)
                        && attempt.saturating_add(1) < VALID_UNTIL_BLOCK_CACHE_RETRY_ATTEMPTS =>
                {
                    self.sleep_before_next_poll(
                        attempt,
                        VALID_UNTIL_BLOCK_CACHE_RETRY_ATTEMPTS,
                        VALID_UNTIL_BLOCK_CACHE_RETRY_DELAY,
                    )
                    .await;
                }
                Err(error) => return Err(error),
            }
        }

        Err(SdkError::Server(ServerError::Other {
            message: "failed to resolve fresh valid_until_block".to_owned(),
        }))
    }

    /// Builds an external-activation header from this client's static wire config
    /// and an explicitly resolved `valid_until_block`.
    pub fn external_activation_header(
        &self,
        valid_until_block: BlockIndex,
    ) -> ExternalActivationHeader {
        self.config.external_activation_header(valid_until_block)
    }

    /// Builds the canonical unsigned activation that will later be signed,
    /// using default activation options.
    ///
    /// When `valid_until_block` is not supplied in `ActivationOptions`,
    /// `GenClient` fetches the current finalized block and adds the SDK's short
    /// validity buffer before building the signable bytes.
    pub async fn build_signable_activation(
        &self,
        signer_public_key: &GenPublicKey,
        payload: &ActivationPayload,
    ) -> Result<SignableGenExternalActivation> {
        self.build_signable_activation_with_options(
            signer_public_key,
            payload,
            &ActivationOptions::default(),
        )
        .await
    }

    /// Builds the canonical unsigned activation that will later be signed.
    ///
    /// `options` supplies the per-submission `valid_until_block` horizon and
    /// activation tag. When `valid_until_block` is omitted, `GenClient`
    /// resolves it from the current finalized block plus a short buffer.
    pub async fn build_signable_activation_with_options(
        &self,
        signer_public_key: &GenPublicKey,
        payload: &ActivationPayload,
        options: &ActivationOptions,
    ) -> Result<SignableGenExternalActivation> {
        self.build_signable_activation_with_resolved_options(signer_public_key, payload, options)
            .await
    }

    fn header_for_valid_until_block(
        &self,
        valid_until_block: BlockIndex,
    ) -> ExternalActivationHeader {
        self.external_activation_header(valid_until_block)
    }

    async fn resolve_valid_until_block_for_execution(
        &self,
        options: &ActivationOptions,
    ) -> Result<BlockIndex> {
        if let Some(valid_until_block) = options.valid_until_block() {
            return Ok(valid_until_block);
        }

        self.get_fresh_valid_until_block().await
    }

    async fn build_signable_activation_with_resolved_options(
        &self,
        signer_public_key: &GenPublicKey,
        payload: &ActivationPayload,
        options: &ActivationOptions,
    ) -> Result<SignableGenExternalActivation> {
        let valid_until_block = self
            .resolve_valid_until_block_for_execution(options)
            .await?;
        Ok(payload.to_signable(
            signer_public_key,
            self.header_for_valid_until_block(valid_until_block),
            options.tag_or_default(),
        )?)
    }

    fn should_retry_missing_finalized_block_index(error: &SdkError) -> bool {
        matches!(
            error,
            SdkError::Server(ServerError::JsonRpc { message, .. })
                if message.contains(LATEST_FINALIZED_BLOCK_INDEX_NOT_CACHED_YET)
        )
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
        let ViewResult { bytes } = self.transport.rpc_view(ViewRequest::new(wire)).await?;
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
        let signable_activation = self
            .build_signable_activation_with_resolved_options(signer_public_key, payload, options)
            .await?;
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
        self.transport
            .rpc_simulate_activation(SimulateActivationRequest::new(wire, block_index))
            .await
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
        self.transport
            .rpc_submit_activation(SubmitActivationRequest::new(wire))
            .await
    }

    /// Submits an already-encoded activation payload as-is.
    pub async fn submit_activation_payload(&self, payload: Base64Bytes) -> Result<ActivationId> {
        self.transport
            .rpc_submit_activation(SubmitActivationRequest::new(payload))
            .await
    }

    /// Executes a raw wire-level view request.
    pub async fn view_with_request(&self, request: ViewRequest) -> Result<ViewResult> {
        self.transport.rpc_view(request).await
    }

    /// Queries entity/account data using a pre-built request.
    pub async fn get_account_with_request(
        &self,
        request: GetAccountRequest,
    ) -> Result<GetAccountResponse> {
        self.transport.rpc_get_account(request).await
    }

    /// Submits a payload through the internal RPC endpoint.
    pub async fn internal_submit_activation(&self, payload: Base64Bytes) -> Result<ActivationId> {
        self.transport.rpc_internal_submit_activation(payload).await
    }

    /// Reads native-token balance through the internal RPC endpoint.
    pub async fn gci_get_balance(&self, entity_id: EntityId) -> Result<Amount> {
        self.transport.rpc_gci_get_balance(entity_id).await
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
        let signable = self
            .build_signable_activation_with_resolved_options(signer.public_key(), payload, options)
            .await?;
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
        self.transport.rpc_get_activation(activation_id).await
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
        self.transport
            .rpc_get_account(GetAccountRequest::new(account))
            .await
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
    pub async fn get_balance(&self, account: GvmAccount) -> Result<Amount> {
        self.get_balance_with_request(GetBalanceRequest::new(account))
            .await
    }

    /// Returns the token balance for an account, with an optional contract
    /// override.
    ///
    /// # Arguments
    ///
    /// * `request` - Balance request containing the target account and optional
    ///   contract
    ///
    /// # Returns
    ///
    /// The resolved balance amount.
    ///
    /// # Errors
    ///
    /// * `SdkError::Server` if the node returns a JSON-RPC error
    /// * `SdkError::Transport` if a network-level failure occurs
    pub async fn get_balance_with_request(&self, request: GetBalanceRequest) -> Result<Amount> {
        self.transport.rpc_get_balance(request).await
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
        self.transport
            .rpc_get_balances(GetBalancesRequest::new(account))
            .await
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
        self.transport.rpc_get_current_block_index().await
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
        self.transport
            .rpc_get_block(GetBlockRequest::new(block_index.into()))
            .await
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
        self.transport
            .rpc_get_component(GetComponentRequest::new(component_id))
            .await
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
        self.transport
            .rpc_get_storage_at(GetStorageAtRequest::new(component_id, key))
            .await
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
        self.transport
            .rpc_get_contract(GetContractRequest::new(contract))
            .await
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
        self.transport
            .rpc_get_abi_by_contract_id(GetAbiByContractIdRequest::new(contract))
            .await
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
        self.transport
            .rpc_get_abi_by_contract_code_id(GetAbiByContractCodeIdRequest::new(contract_code_id))
            .await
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
        self.transport
            .rpc_get_trace(GetTraceRequest::new(trace_id))
            .await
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
        let payload = faucet::build_create_account_payload(account).map_err(SdkError::Encode)?;
        let signer = faucet::signer().map_err(SdkError::from)?;
        self.sign_and_submit_activation(&signer, &payload).await
    }

    /// Submits a `transfer` (or `transfer_with_confirmation` when
    /// `options.with_confirmation` is true) on `options.token_contract`
    /// (defaults to the genesis FT) from `sender`'s holder to `recipient`'s
    /// holder, signed by `signer`. If `recipient` doesn't yet have a
    /// holder installed (or doesn't exist), the FT contract auto-installs
    /// the holder via the receive-failure callback, so a single transfer
    /// can both fund a fresh recipient and create the recipient entity.
    ///
    /// The activation targets the sender's account alias (index `ACCOUNT`,
    /// FT contract, FT Holder code); the kernel resolves it to the
    /// installed holder via the FT contract's default route.
    ///
    /// Construct `options` via [`TransferOptions::builder()`].
    ///
    /// # Errors
    ///
    /// * [`SdkError::Encode`] if the amount is zero or the payload cannot
    ///   be built
    /// * [`SdkError::Server`] if the node returns a JSON-RPC error
    /// * [`SdkError::Transport`] if a network-level failure occurs
    pub async fn transfer<S: EddsaSigner>(
        &self,
        signer: &S,
        sender: GvmAccount,
        recipient: GvmAccount,
        amount: AmountInSubunits,
        options: TransferOptions,
    ) -> Result<ActivationId> {
        if amount.is_zero() {
            return Err(SdkError::Encode("Transfer amount must be > 0".to_owned()));
        }
        let sender_alias = holder_account_alias(sender.entity_id(), options.token_contract());
        let recipient_alias = holder_account_alias(recipient.entity_id(), options.token_contract());
        let holder = ft_holder::Holder::at(sender_alias);
        let destination = self_refs::Holder::new(recipient_alias);
        let typed = if options.with_confirmation() {
            holder.transfer_with_confirmation(amount, destination)?
        } else {
            holder.transfer(amount, destination)?
        };
        let activation_options = ActivationOptions::builder().tag(options.tag()).build();
        typed
            .submit_with_options(self, signer, &activation_options)
            .await
    }

    /// Submits a faucet-signed transfer to `account`. Thin wrapper over
    /// [`Self::transfer`] that builds the faucet signer and uses the
    /// reserved faucet entity as the sender. If `account` doesn't exist,
    /// the FT contract auto-creates it via the receive-failure callback,
    /// so a single `faucet` activation can both create and fund a fresh
    /// account.
    ///
    /// Construct `options` via [`TransferOptions::builder()`].
    ///
    /// Requests above [`faucet::FAUCET_MAX_REQUEST_SUBUNITS`] are rejected
    /// before any RPC is sent. This cap is enforced here on a best-effort
    /// basis: callers that sign an activation against the faucet entity
    /// through another path can still drain more than this amount. The
    /// guard is intended to bridge the gap until the faucet is moved
    /// behind an external service that can enforce the limit server-side.
    ///
    /// # Errors
    ///
    /// * [`SdkError::FaucetAmountExceedsLimit`] if `amount` is above
    ///   [`faucet::FAUCET_MAX_REQUEST_SUBUNITS`]
    /// * [`SdkError::Encode`] if the payload cannot be built
    /// * [`SdkError::Server`] if the node returns a JSON-RPC error
    /// * [`SdkError::Transport`] if a network-level failure occurs
    pub async fn faucet(
        &self,
        account: GvmAccount,
        amount: AmountInSubunits,
        options: TransferOptions,
    ) -> Result<ActivationId> {
        let requested = u128::from(amount);
        if requested > faucet::FAUCET_MAX_REQUEST_SUBUNITS {
            return Err(SdkError::FaucetAmountExceedsLimit {
                requested,
                limit: faucet::FAUCET_MAX_REQUEST_SUBUNITS,
            });
        }
        let faucet_signer = faucet::signer().map_err(SdkError::from)?;
        self.transfer(
            &faucet_signer,
            GvmAccount::from(faucet::entity_id()),
            account,
            amount,
            options,
        )
        .await
    }

    // -- Private helpers --------------------------------------------------

    fn encode_borsh_payload<T: BorshSerialize>(payload: &T) -> Result<Base64Bytes> {
        let bytes = borsh::to_vec(payload).map_err(|err| SdkError::Encode(err.to_string()))?;
        Ok(Base64Bytes::from(Bytes::from(bytes)))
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
                if info.status.is_terminal() {
                    return Ok(info);
                }
            }

            self.sleep_before_next_poll(
                attempt,
                self.poll_config.max_attempts(),
                self.poll_config.poll_interval(),
            )
            .await;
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

/// Connects to the validator and returns a configured JSON-RPC [`GenClient`].
pub fn connect_jsonrpc_gen_client(rpc_config: ClientConfig) -> Result<GenJsonRpcClient, SdkError> {
    GenClient::new_json_rpc_with_rpc_config(rpc_config)
}

/// Connects to the validator and returns a configured gRPC [`GenGrpcClient`].
pub fn connect_grpc_gen_client(rpc_config: ClientConfig) -> Result<GenGrpcClient, SdkError> {
    GenClient::new_grpc_with_rpc_config(rpc_config, GenClientConfig::default())
}

pub(crate) fn json_rpc_client_config_without_default_headers(url: &str) -> ClientConfig {
    ClientConfig::builder()
        .server_url(url.to_owned())
        .headers(BTreeMap::new())
        .build()
}

#[cfg(test)]
mod tests;
