//! Event Parsing from Blocks Test
//!
//! This test demonstrates how to parse events from blockchain blocks via RPC,
//! simulating what an indexer or block explorer would do.
//!
//! The `EventParser` uses kernel events (which contain `GvmComponentId`) to resolve
//! the correct decoder for user events. Kernel events are attached to each parsed user
//! event for debugging via `EnrichedUserEvent::kernel_events()`.
//!
//! It shows multiple approaches:
//! 1. **EventParser with type-safe parsing**: Using `EventParser` with generated event types
//! 2. **Raw event extraction**: Using `extract_gvm_events_from_block` for flexible parsing
//! 3. **Iterator API**: Using `iter_block()` for lazy event parsing
//! 4. **Filtered parsing**: Using `parse_block_filtered()` to extract specific event types
//! 5. **JSON serialization**: Validating serde JSON roundtrip for user and kernel events
//! 6. **Kernel event monitoring**: Extracting and processing all kernel event types
//!
//! All tests use a polling pattern instead of fixed block ranges to reliably catch
//! events from spawned tasks in async systems.

use borsh::BorshDeserialize;
use client_sdk::events::{
    BlockEventContext, EventParser, FilterId, FilteredResults, GvmEvent, KernelEvent, ParsedEvent,
    RawUserEvent, extract_gvm_events_from_block, extract_user_events_from_block,
    kernel_event_to_json,
};
use client_sdk::payload::TypedActivationPayload;
use client_sdk::types::{AmountInSubunits, GvmComponentId, GvmContractCodeId};
use client_sdk::{GenClient, GenSigner};
use client_sdk_macros::generate_contract_client;
use gen_rpc_client::{
    ActivationId, BlockIndex, ClosedBlock, GenRpcApiClient, types::ActivationInfo,
};
use gen_test_tools::{TestContext, test_context};
use rpc_types::{GetActivationRequest, GetBlockRequest};
use rstest::rstest;
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};
use tracing::info;
#[generate_contract_client(
    "../../contract-libs/genesis-framework/fungible-token/artifacts/fungible_token_modules.json"
)]
pub mod fungible_token {}

use fungible_token::holder::events::{BurnedEvent, Events as HolderEvents};
use fungible_token::issuer::events::Events as IssuerEvents;
use fungible_token::root::events::{Events as RootEvents, MintEvent};

/// Timeout for polling blocks until expected events are found.
const POLL_TIMEOUT: Duration = Duration::from_secs(30);

/// Delay between retries when a block is not yet available.
const POLL_RETRY_DELAY: Duration = Duration::from_millis(100);

// =============================================================================
// Local DeployParams replacement (no integration-test-dsl dependency)
// =============================================================================

/// Deployment parameters for fungible token with sensible defaults.
#[derive(Clone, Debug)]
struct DeployParams {
    name: String,
    symbol: String,
    decimals: u8,
    icon_uri: Option<String>,
    website_uri: Option<String>,
    max_supply: Option<AmountInSubunits>,
}

impl Default for DeployParams {
    fn default() -> Self {
        Self {
            name: "Gen Token".to_owned(),
            symbol: "GEN".to_owned(),
            decimals: 9,
            icon_uri: Some("https://gen.com/icon.png".to_owned()),
            website_uri: Some("https://gen.com".to_owned()),
            max_supply: Some(AmountInSubunits::new(1_000_000_000_000_000_000)),
        }
    }
}

// =============================================================================
// Token State Tracking (simulates what an indexer would build)
// =============================================================================

/// Tracks the indexed state of a fungible token from parsed events.
///
/// This struct represents what an indexer or block explorer would maintain
/// as it processes events from the blockchain.
#[derive(Debug, Default)]
struct TokenIndexedState {
    /// Token balances by holder address (component ID string)
    balances: HashMap<String, u128>,
    /// Total supply of tokens
    total_supply: u128,
    /// Total amount minted
    total_minted: u128,
    /// Total amount burned
    total_burned: u128,
    /// Total amount transferred
    total_transferred: u128,
    /// Number of mint events
    mint_count: u32,
    /// Number of transfer events
    transfer_count: u32,
    /// Number of burn events
    burn_count: u32,
    /// Number of holder installations
    holder_count: u32,
    /// Number of issuer installations
    issuer_count: u32,
    /// Transfer history: (from, to, amount)
    transfer_history: Vec<TransferRecord>,
}

/// A record of a single transfer for history tracking.
#[derive(Debug, Clone)]
struct TransferRecord {
    from: String,
    to: String,
    amount: u128,
}

impl TokenIndexedState {
    fn apply_mint(&mut self, to: &str, amount: u128) {
        self.total_minted = self.total_minted.saturating_add(amount);
        self.total_supply = self.total_supply.saturating_add(amount);
        self.mint_count = self.mint_count.saturating_add(1);
        self.balances
            .entry(to.to_string())
            .and_modify(|b| *b = b.saturating_add(amount))
            .or_insert(amount);
    }

    fn apply_transfer(&mut self, from: &str, to: &str, amount: u128) {
        self.total_transferred = self.total_transferred.saturating_add(amount);
        self.transfer_count = self.transfer_count.saturating_add(1);
        // Debit sender
        self.balances
            .entry(from.to_string())
            .and_modify(|b| *b = b.saturating_sub(amount));
        // Credit receiver
        self.balances
            .entry(to.to_string())
            .and_modify(|b| *b = b.saturating_add(amount))
            .or_insert(amount);
        // Record in history
        self.transfer_history.push(TransferRecord {
            from: from.to_string(),
            to: to.to_string(),
            amount,
        });
    }

    fn apply_burn(&mut self, from: &str, amount: u128) {
        self.total_burned = self.total_burned.saturating_add(amount);
        self.total_supply = self.total_supply.saturating_sub(amount);
        self.burn_count = self.burn_count.saturating_add(1);
        self.balances
            .entry(from.to_string())
            .and_modify(|b| *b = b.saturating_sub(amount));
    }

    fn apply_holder_installed(&mut self) {
        self.holder_count = self.holder_count.saturating_add(1);
    }

    fn apply_issuer_installed(&mut self) {
        self.issuer_count = self.issuer_count.saturating_add(1);
    }

    /// Returns the transfer history for validation.
    fn transfer_history(&self) -> &[TransferRecord] {
        &self.transfer_history
    }
}

// =============================================================================
// Helper functions
// =============================================================================

/// Extracts the entity ID from a parsed event.
fn get_event_entity_id(parsed: &ParsedEvent) -> String {
    parsed.context().entity_id().to_string()
}

/// Processes a parsed event using EventParser and updates the indexed state.
fn process_parsed_event(parsed: &ParsedEvent, state: &mut TokenIndexedState) {
    match parsed {
        ParsedEvent::User { context: _, event } => {
            for ke in event.kernel_events() {
                info!("  Kernel context: {}", ke.event_name());
            }
            if let Some(contract_event) = event.downcast_ref::<fungible_token::Events>() {
                process_fungible_token_event(contract_event, state);
            }
        }
        ParsedEvent::UnknownEvent {
            context: _,
            raw,
            reason,
            ..
        } => {
            info!(
                "Unknown event type: {} (reason: {})",
                raw.event_name(),
                reason
            );
        }
        ParsedEvent::DecodeFailed {
            context: _,
            error,
            raw,
            ..
        } => {
            info!("Failed to decode event {}: {}", raw.event_name(), error);
        }
    }
}

/// Processes a fungible token event and updates the indexed state.
fn process_fungible_token_event(event: &fungible_token::Events, state: &mut TokenIndexedState) {
    match event {
        fungible_token::Events::Root(root_event) => match root_event {
            RootEvents::MintEvent(mint) => {
                info!(
                    "Found MintEvent: destination={}, amount={}",
                    mint.destination,
                    u128::from(mint.amount)
                );
                state.apply_mint(&mint.destination.to_string(), u128::from(mint.amount));
            }
            RootEvents::TokenDeployEvent(deploy) => {
                info!(
                    "Found TokenDeployEvent: name={}, symbol={}",
                    deploy.name, deploy.symbol
                );
            }
        },
        fungible_token::Events::Issuer(issuer_event) => match issuer_event {
            IssuerEvents::IssuerInstalledEvent(installed) => {
                info!("Found IssuerInstalledEvent: issuer={}", installed.issuer);
                state.apply_issuer_installed();
            }
        },
        fungible_token::Events::Holder(holder_event) => match holder_event {
            HolderEvents::TransferCompletedEvent(transfer) => {
                info!(
                    "Found TransferCompletedEvent: from={}, to={}, amount={}",
                    transfer.from,
                    transfer.to,
                    u128::from(transfer.amount)
                );
                state.apply_transfer(
                    &transfer.from.to_string(),
                    &transfer.to.to_string(),
                    u128::from(transfer.amount),
                );
            }
            HolderEvents::BurnedEvent(burn) => {
                info!(
                    "Found BurnedEvent: holder={}, amount_burned={}",
                    burn.holder,
                    u128::from(burn.amount_burned)
                );
                state.apply_burn(&burn.holder.to_string(), u128::from(burn.amount_burned));
            }
            HolderEvents::TransferInitiatedEvent(initiated) => {
                info!(
                    "Found TransferInitiatedEvent: from={}, to={}, amount={}",
                    initiated.from,
                    initiated.to,
                    u128::from(initiated.amount)
                );
            }
            HolderEvents::ReceivedEvent(received) => {
                info!(
                    "Found ReceivedEvent: amount_received={}",
                    u128::from(received.amount_received)
                );
            }
            HolderEvents::HolderInstalledEvent(installed) => {
                info!("Found HolderInstalledEvent: holder={}", installed.holder);
                state.apply_holder_installed();
            }
        },
    }
}

/// Processes a user event manually (without EventParser) and updates the indexed state.
fn process_user_event_manual(
    _context: &BlockEventContext,
    raw_event: &RawUserEvent,
    state: &mut TokenIndexedState,
) {
    let event_name = raw_event.event_name();
    let event_bytes = raw_event.event_bytes();

    // Try to decode as root events (MintEvent, TokenDeployEvent)
    if let Ok(event) = RootEvents::decode(event_name, event_bytes) {
        match event {
            RootEvents::MintEvent(mint) => {
                info!(
                    "Found MintEvent: destination={}, amount={}",
                    mint.destination,
                    u128::from(mint.amount)
                );
                state.apply_mint(&mint.destination.to_string(), u128::from(mint.amount));
            }
            RootEvents::TokenDeployEvent(deploy) => {
                info!(
                    "Found TokenDeployEvent: name={}, symbol={}",
                    deploy.name, deploy.symbol
                );
            }
        }
        return;
    }

    // Try to decode as holder events (Transfer, Burn, etc.)
    if let Ok(event) = HolderEvents::decode(event_name, event_bytes) {
        match event {
            HolderEvents::TransferCompletedEvent(transfer) => {
                info!(
                    "Found TransferCompletedEvent: from={}, to={}, amount={}",
                    transfer.from,
                    transfer.to,
                    u128::from(transfer.amount)
                );
                state.apply_transfer(
                    &transfer.from.to_string(),
                    &transfer.to.to_string(),
                    u128::from(transfer.amount),
                );
            }
            HolderEvents::BurnedEvent(burn) => {
                info!(
                    "Found BurnedEvent: holder={}, amount_burned={}",
                    burn.holder,
                    u128::from(burn.amount_burned)
                );
                state.apply_burn(&burn.holder.to_string(), u128::from(burn.amount_burned));
            }
            // Log other events but don't update state
            HolderEvents::TransferInitiatedEvent(initiated) => {
                info!(
                    "Found TransferInitiatedEvent: from={}, to={}, amount={}",
                    initiated.from,
                    initiated.to,
                    u128::from(initiated.amount)
                );
            }
            HolderEvents::ReceivedEvent(received) => {
                info!(
                    "Found ReceivedEvent: amount_received={}",
                    u128::from(received.amount_received)
                );
            }
            HolderEvents::HolderInstalledEvent(installed) => {
                info!("Found HolderInstalledEvent: holder={}", installed.holder);
            }
        }
        return;
    }

    // Try to decode as issuer events
    if let Ok(event) = IssuerEvents::decode(event_name, event_bytes) {
        match event {
            IssuerEvents::IssuerInstalledEvent(installed) => {
                info!("Found IssuerInstalledEvent: issuer={}", installed.issuer);
            }
        }
    }
}

/// Converts tokens to subunits (helper to get the u128 value).
fn tokens_to_subunits_u128(tokens: u128, decimals: u8) -> u128 {
    let multiplier = 10u128.saturating_pow(decimals as u32);
    tokens.saturating_mul(multiplier)
}

/// Polls blocks starting from `start_block`, calling `process_and_check` for each block.
/// The closure processes the block and returns `true` when all expected events have been found.
/// Stops when the closure returns `true` or `POLL_TIMEOUT` elapses.
///
/// This avoids the fragile pattern of fetching a fixed number of extra blocks.
/// In async systems, events from spawned tasks can land in blocks produced well after
/// the main activation ends; polling until the expected events appear is more reliable.
async fn poll_blocks_until_satisfied(
    json_rpc_client: &(impl GenRpcApiClient + Sync),
    start_block: u64,
    mut process_and_check: impl FnMut(&ClosedBlock) -> bool,
) {
    let deadline = Instant::now()
        .checked_add(POLL_TIMEOUT)
        .expect("deadline overflow");
    let mut current = start_block;

    loop {
        assert!(
            Instant::now() < deadline,
            "Timed out after {POLL_TIMEOUT:?} waiting for expected events (polled up to block {current})"
        );

        match json_rpc_client
            .get_block(GetBlockRequest::new(BlockIndex::from(current)))
            .await
        {
            Ok(response) => {
                let block = response.into_closed_block();
                if process_and_check(&block) {
                    return;
                }
                current = current.saturating_add(1);
            }
            Err(_) => {
                tokio::time::sleep(POLL_RETRY_DELAY).await;
            }
        }
    }
}

// =============================================================================
// Common test setup helpers
// =============================================================================

/// Setup for tests that use a single holder (2 entities: deployer + holder).
///
/// Used by: iterator, filtered, multi-filter tests.
struct SimpleTokenSetup {
    gen_client: GenClient,
    deployer_signer: GenSigner,
    holder_signer: GenSigner,
    contract_code_id: GvmContractCodeId,
    deploy_params: DeployParams,
    issuer: fungible_token::issuer::Issuer,
    holder: fungible_token::holder::Holder,
    holder_component_id: GvmComponentId,
    test_entity_ids: HashSet<String>,
}

impl SimpleTokenSetup {
    async fn new(ctx: &TestContext) -> Self {
        let deployer_signer = ctx.new_signer();
        let holder_signer = ctx.new_signer();
        let deployer_entity = deployer_signer.entity_id();
        let holder_entity = holder_signer.entity_id();

        ctx.create_accounts(&[deployer_signer.account(), holder_signer.account()])
            .await
            .expect("bootstrap should succeed");

        let gen_client = ctx
            .gen_client()
            .expect("gen client creation should succeed");

        let push_id = fungible_token::push_contract(deployer_entity.into(), tokio::fs::read)
            .await
            .expect("build push payload")
            .execute(&gen_client, &deployer_signer)
            .await
            .expect("push should succeed");

        let contract_code_id = push_id;
        let deploy_params = DeployParams::default();
        let root = fungible_token::deploy_contract(
            deployer_entity.into(),
            push_id,
            deploy_params.name.clone(),
            deploy_params.symbol.clone(),
            fungible_token::root::Decimals(deploy_params.decimals),
            fungible_token::root::Uris {
                icon_uri: deploy_params.icon_uri.clone(),
                website_uri: deploy_params.website_uri.clone(),
            },
            deploy_params.max_supply,
            None,
        )
        .expect("build deploy payload")
        .execute(&gen_client, &deployer_signer)
        .await
        .expect("deploy should succeed");

        let issuer = fungible_token::install_issuer(deployer_entity.into(), root.gvm_contract())
            .expect("build issuer install payload")
            .execute(&gen_client, &deployer_signer)
            .await
            .expect("issuer installation should succeed");

        let holder = fungible_token::install_holder(holder_entity.into(), root.gvm_contract())
            .expect("build holder install payload")
            .execute(&gen_client, &holder_signer)
            .await
            .expect("holder installation should succeed");
        let holder_component_id = *holder.component_id();

        let test_entity_ids: HashSet<String> = [deployer_entity, holder_entity]
            .into_iter()
            .map(|e| e.to_string())
            .collect();

        Self {
            gen_client,
            deployer_signer,
            holder_signer,
            contract_code_id,
            deploy_params,
            issuer,
            holder,
            holder_component_id,
            test_entity_ids,
        }
    }
}

/// Setup for tests that use two holders (3 entities: deployer + holder_1 + holder_2).
///
/// Used by: event_parser, manual, JSON serialization tests.
struct FullTokenSetup {
    gen_client: GenClient,
    deployer_signer: GenSigner,
    holder_1_signer: GenSigner,
    contract_code_id: GvmContractCodeId,
    deploy_params: DeployParams,
    issuer: fungible_token::issuer::Issuer,
    holder_1: fungible_token::holder::Holder,
    holder_1_component_id: GvmComponentId,
    holder_2_component_id: GvmComponentId,
    test_entity_ids: HashSet<String>,
}

impl FullTokenSetup {
    async fn new(ctx: &TestContext) -> Self {
        let deployer_signer = ctx.new_signer();
        let holder_1_signer = ctx.new_signer();
        let holder_2_signer = ctx.new_signer();
        let deployer_entity = deployer_signer.entity_id();
        let holder_1_entity = holder_1_signer.entity_id();
        let holder_2_entity = holder_2_signer.entity_id();

        ctx.create_accounts(&[
            deployer_signer.account(),
            holder_1_signer.account(),
            holder_2_signer.account(),
        ])
        .await
        .expect("bootstrap should succeed");

        let gen_client = ctx
            .gen_client()
            .expect("gen client creation should succeed");

        let push_id = fungible_token::push_contract(deployer_entity.into(), tokio::fs::read)
            .await
            .expect("build push payload")
            .execute(&gen_client, &deployer_signer)
            .await
            .expect("push should succeed");

        let contract_code_id = push_id;
        let deploy_params = DeployParams::default();
        let root = fungible_token::deploy_contract(
            deployer_entity.into(),
            push_id,
            deploy_params.name.clone(),
            deploy_params.symbol.clone(),
            fungible_token::root::Decimals(deploy_params.decimals),
            fungible_token::root::Uris {
                icon_uri: deploy_params.icon_uri.clone(),
                website_uri: deploy_params.website_uri.clone(),
            },
            deploy_params.max_supply,
            None,
        )
        .expect("build deploy payload")
        .execute(&gen_client, &deployer_signer)
        .await
        .expect("deploy should succeed");

        let issuer = fungible_token::install_issuer(deployer_entity.into(), root.gvm_contract())
            .expect("build issuer install payload")
            .execute(&gen_client, &deployer_signer)
            .await
            .expect("issuer installation should succeed");

        let holder_1 = fungible_token::install_holder(holder_1_entity.into(), root.gvm_contract())
            .expect("build holder 1 install payload")
            .execute(&gen_client, &holder_1_signer)
            .await
            .expect("holder 1 installation should succeed");
        let holder_1_component_id = *holder_1.component_id();

        let holder_2 = fungible_token::install_holder(holder_2_entity.into(), root.gvm_contract())
            .expect("build holder 2 install payload")
            .execute(&gen_client, &holder_2_signer)
            .await
            .expect("holder 2 installation should succeed");
        let holder_2_component_id = *holder_2.component_id();

        let test_entity_ids: HashSet<String> = [deployer_entity, holder_1_entity, holder_2_entity]
            .into_iter()
            .map(|e| e.to_string())
            .collect();

        Self {
            gen_client,
            deployer_signer,
            holder_1_signer,
            contract_code_id,
            deploy_params,
            issuer,
            holder_1,
            holder_1_component_id,
            holder_2_component_id,
            test_entity_ids,
        }
    }
}

async fn submit_and_wait<R: BorshDeserialize>(
    gen_client: &GenClient,
    signer: &GenSigner,
    payload: &TypedActivationPayload<R>,
) -> ActivationId {
    let activation_id = payload
        .submit(gen_client, signer)
        .await
        .expect("activation submission should succeed");
    let outcome = gen_client
        .wait(activation_id)
        .await
        .expect("activation outcome should succeed");
    drop(
        payload
            .decode(&outcome)
            .expect("activation result should decode"),
    );
    activation_id
}

/// Creates an `EventParser` pre-registered with the fungible token contract decoder.
fn new_event_parser(contract_code_id: GvmContractCodeId) -> EventParser {
    let mut parser = EventParser::new();
    parser.register::<fungible_token::Events>(contract_code_id);
    parser
}

/// Computes the earliest start block across a set of activation IDs.
async fn compute_start_block(
    json_rpc_client: &(impl GenRpcApiClient + Sync),
    activation_ids: &[ActivationId],
) -> u64 {
    let mut min_block = u64::MAX;
    for activation_id in activation_ids {
        let activation_info: ActivationInfo = json_rpc_client
            .get_activation(GetActivationRequest::new(*activation_id))
            .await
            .expect("get_activation should succeed")
            .into();
        min_block = min_block.min(activation_info.start_block.value());
    }
    min_block
}

// =============================================================================
// Test: Parse events from blocks using Rust types
// =============================================================================

/// Tests parsing fungible token events from blocks via RPC using EventParser.
///
/// This test demonstrates the full flow that an indexer would use:
/// 1. Deploy a fungible token contract
/// 2. Create an `EventParser` and register the contract decoder
/// 3. Execute various operations (mint, transfer, burn)
/// 4. Fetch blocks via `get_block` RPC
/// 5. Parse events using `EventParser::parse_block`
/// 6. Build indexed state and validate against expected values
#[ignore = "Requires a running validator and compiled contracts. Remove this #[ignore] once both are set up locally, or run with: cargo test -p gen-framework-test-examples --ignored"]
#[tokio::test]
#[rstest]
async fn parse_events_from_blocks_with_event_parser(#[future] test_context: TestContext) {
    info!("=== Event Parsing from Blocks Test (EventParser) ===");

    let ctx = test_context.await;
    let setup = FullTokenSetup::new(&ctx).await;
    let mut event_parser = new_event_parser(setup.contract_code_id);

    // Execute transactions that emit events
    let mint_amount: u128 = tokens_to_subunits_u128(1000, setup.deploy_params.decimals);
    let transfer_amount: u128 = tokens_to_subunits_u128(300, setup.deploy_params.decimals);
    let burn_amount: u128 = tokens_to_subunits_u128(100, setup.deploy_params.decimals);

    info!("Minting {mint_amount} tokens to holder 1");
    let mint_payload = setup
        .issuer
        .mint(
            setup.holder_1_component_id.into(),
            AmountInSubunits::new(mint_amount),
        )
        .expect("build mint payload");
    let mint_activation_id =
        submit_and_wait(&setup.gen_client, &setup.deployer_signer, &mint_payload).await;

    info!("Transferring {transfer_amount} tokens from holder 1 to holder 2");
    let transfer_payload = setup
        .holder_1
        .transfer_with_confirmation(
            AmountInSubunits::new(transfer_amount),
            setup.holder_2_component_id.into(),
        )
        .expect("build transfer payload");
    let transfer_activation_id =
        submit_and_wait(&setup.gen_client, &setup.holder_1_signer, &transfer_payload).await;

    info!("Burning {burn_amount} tokens from holder 1");
    let burn_payload = setup
        .holder_1
        .burn(AmountInSubunits::new(burn_amount))
        .expect("build burn payload");
    let burn_activation_id =
        submit_and_wait(&setup.gen_client, &setup.holder_1_signer, &burn_payload).await;

    // Fetch blocks and parse events (polling until satisfied)
    info!("Polling blocks for activations...");
    let start_block = compute_start_block(
        ctx.json_rpc_client(),
        &[
            mint_activation_id,
            transfer_activation_id,
            burn_activation_id,
        ],
    )
    .await;

    let mut indexed_state = TokenIndexedState::default();
    let mut total_user_events = 0u32;

    poll_blocks_until_satisfied(ctx.json_rpc_client(), start_block, |block| {
        let parsed_events = event_parser.parse_block(block);
        for parsed in &parsed_events {
            let entity_id = get_event_entity_id(parsed);
            if !setup.test_entity_ids.contains(&entity_id) {
                continue;
            }
            if let ParsedEvent::User { event, .. } = parsed {
                assert!(
                    event.gvm_component_id().is_some(),
                    "User event '{}' should have a resolved GvmComponentId",
                    event.type_name()
                );
                assert!(
                    !event.kernel_events().is_empty(),
                    "User event '{}' should have associated kernel events",
                    event.type_name()
                );
                total_user_events = total_user_events.saturating_add(1);
            }
            process_parsed_event(parsed, &mut indexed_state);
        }
        indexed_state.mint_count >= 1
            && indexed_state.transfer_count >= 1
            && indexed_state.burn_count >= 1
    })
    .await;

    // Validate indexed state matches expected values
    info!("=== Indexed State Summary ===");
    info!("Total user events parsed: {total_user_events}");
    info!("Mint count: {}", indexed_state.mint_count);
    info!("Transfer count: {}", indexed_state.transfer_count);
    info!("Burn count: {}", indexed_state.burn_count);
    info!("Total minted: {}", indexed_state.total_minted);
    info!("Total transferred: {}", indexed_state.total_transferred);
    info!("Total burned: {}", indexed_state.total_burned);
    info!("Total supply: {}", indexed_state.total_supply);

    // Expected values
    let expected_holder_1_balance = mint_amount
        .saturating_sub(transfer_amount)
        .saturating_sub(burn_amount);
    let expected_holder_2_balance = transfer_amount;
    let expected_total_supply = mint_amount.saturating_sub(burn_amount);

    // Validate counts (already ensured by polling, but double-check)
    assert_eq!(indexed_state.mint_count, 1, "Should have 1 mint event");
    assert_eq!(
        indexed_state.transfer_count, 1,
        "Should have 1 transfer completed event"
    );
    assert_eq!(indexed_state.burn_count, 1, "Should have 1 burn event");

    // Validate transfer history
    let history = indexed_state.transfer_history();
    assert_eq!(history.len(), 1, "Should have 1 transfer in history");
    assert_eq!(
        history[0].from,
        setup.holder_1_component_id.to_string(),
        "Transfer history 'from' should match holder 1"
    );
    assert_eq!(
        history[0].to,
        setup.holder_2_component_id.to_string(),
        "Transfer history 'to' should match holder 2"
    );
    assert_eq!(
        history[0].amount, transfer_amount,
        "Transfer history amount should match"
    );

    // Validate amounts
    assert_eq!(
        indexed_state.total_minted, mint_amount,
        "Total minted should match"
    );
    assert_eq!(
        indexed_state.total_transferred, transfer_amount,
        "Total transferred should match"
    );
    assert_eq!(
        indexed_state.total_burned, burn_amount,
        "Total burned should match"
    );
    assert_eq!(
        indexed_state.total_supply, expected_total_supply,
        "Total supply should match"
    );

    // Validate balances
    let holder_1_balance = indexed_state
        .balances
        .get(&setup.holder_1_component_id.to_string())
        .copied()
        .unwrap_or(0);
    let holder_2_balance = indexed_state
        .balances
        .get(&setup.holder_2_component_id.to_string())
        .copied()
        .unwrap_or(0);

    assert_eq!(
        holder_1_balance, expected_holder_1_balance,
        "Holder 1 balance should be {expected_holder_1_balance} (got {holder_1_balance})",
    );
    assert_eq!(
        holder_2_balance, expected_holder_2_balance,
        "Holder 2 balance should be {expected_holder_2_balance} (got {holder_2_balance})",
    );

    info!("=== Event Parsing Test PASSED ===");
}

// =============================================================================
// Test: Parse events from blocks using manual decoding (alternative approach)
// =============================================================================

/// Tests parsing fungible token events from blocks without EventParser.
///
/// This test shows the alternative approach of manually trying each component's
/// decoder, which is useful when you don't have access to the contract code ID
/// or want more control over the decoding process.
#[ignore = "Requires a running validator and compiled contracts. Remove this #[ignore] once both are set up locally, or run with: cargo test -p gen-framework-test-examples --ignored"]
#[tokio::test]
#[rstest]
async fn parse_events_from_blocks_manual(#[future] test_context: TestContext) {
    info!("=== Event Parsing from Blocks Test (Manual Decoding) ===");

    let ctx = test_context.await;
    let setup = FullTokenSetup::new(&ctx).await;

    // Execute transactions that emit events
    let mint_amount: u128 = tokens_to_subunits_u128(1000, setup.deploy_params.decimals);
    let transfer_amount: u128 = tokens_to_subunits_u128(300, setup.deploy_params.decimals);
    let burn_amount: u128 = tokens_to_subunits_u128(100, setup.deploy_params.decimals);

    info!("Minting {mint_amount} tokens to holder 1");
    let mint_payload = setup
        .issuer
        .mint(
            setup.holder_1_component_id.into(),
            AmountInSubunits::new(mint_amount),
        )
        .expect("build mint payload");
    let mint_activation_id =
        submit_and_wait(&setup.gen_client, &setup.deployer_signer, &mint_payload).await;

    info!("Transferring {transfer_amount} tokens from holder 1 to holder 2");
    let transfer_payload = setup
        .holder_1
        .transfer_with_confirmation(
            AmountInSubunits::new(transfer_amount),
            setup.holder_2_component_id.into(),
        )
        .expect("build transfer payload");
    let transfer_activation_id =
        submit_and_wait(&setup.gen_client, &setup.holder_1_signer, &transfer_payload).await;

    info!("Burning {burn_amount} tokens from holder 1");
    let burn_payload = setup
        .holder_1
        .burn(AmountInSubunits::new(burn_amount))
        .expect("build burn payload");
    let burn_activation_id =
        submit_and_wait(&setup.gen_client, &setup.holder_1_signer, &burn_payload).await;

    // Fetch blocks and parse events using manual decoding (polling)
    info!("Polling blocks for activations...");
    let start_block = compute_start_block(
        ctx.json_rpc_client(),
        &[
            mint_activation_id,
            transfer_activation_id,
            burn_activation_id,
        ],
    )
    .await;

    let mut indexed_state = TokenIndexedState::default();
    let mut total_user_events = 0u32;

    poll_blocks_until_satisfied(ctx.json_rpc_client(), start_block, |block| {
        let user_events =
            extract_user_events_from_block(block).expect("should extract user events");
        for (context, raw_event) in &user_events {
            if !setup.test_entity_ids.contains(context.entity_id()) {
                continue;
            }
            total_user_events = total_user_events.saturating_add(1);
            process_user_event_manual(context, raw_event, &mut indexed_state);
        }
        indexed_state.mint_count >= 1
            && indexed_state.transfer_count >= 1
            && indexed_state.burn_count >= 1
    })
    .await;

    // Validate indexed state matches expected values
    info!("=== Indexed State Summary (Manual) ===");
    info!("Total user events parsed: {total_user_events}");
    info!("Mint count: {}", indexed_state.mint_count);
    info!("Transfer count: {}", indexed_state.transfer_count);
    info!("Burn count: {}", indexed_state.burn_count);

    // Expected values
    let expected_holder_1_balance = mint_amount
        .saturating_sub(transfer_amount)
        .saturating_sub(burn_amount);
    let expected_holder_2_balance = transfer_amount;
    let expected_total_supply = mint_amount.saturating_sub(burn_amount);

    assert_eq!(indexed_state.mint_count, 1, "Should have 1 mint event");
    assert_eq!(
        indexed_state.transfer_count, 1,
        "Should have 1 transfer completed event"
    );
    assert_eq!(indexed_state.burn_count, 1, "Should have 1 burn event");

    assert_eq!(
        indexed_state.total_minted, mint_amount,
        "Total minted should match"
    );
    assert_eq!(
        indexed_state.total_transferred, transfer_amount,
        "Total transferred should match"
    );
    assert_eq!(
        indexed_state.total_burned, burn_amount,
        "Total burned should match"
    );
    assert_eq!(
        indexed_state.total_supply, expected_total_supply,
        "Total supply should match"
    );

    let holder_1_balance = indexed_state
        .balances
        .get(&setup.holder_1_component_id.to_string())
        .copied()
        .unwrap_or(0);
    let holder_2_balance = indexed_state
        .balances
        .get(&setup.holder_2_component_id.to_string())
        .copied()
        .unwrap_or(0);

    assert_eq!(
        holder_1_balance, expected_holder_1_balance,
        "Holder 1 balance should be {expected_holder_1_balance} (got {holder_1_balance})",
    );
    assert_eq!(
        holder_2_balance, expected_holder_2_balance,
        "Holder 2 balance should be {expected_holder_2_balance} (got {holder_2_balance})",
    );

    info!("=== Manual Event Parsing Test PASSED ===");
}

// =============================================================================
// Test: Iterator-based event parsing
// =============================================================================

/// Tests the iterator API for event parsing.
///
/// This test demonstrates using `iter_block()` for lazy event iteration,
/// which is useful when you want to process events one at a time without
/// collecting them all into a Vec first.
#[ignore = "Requires a running validator and compiled contracts. Remove this #[ignore] once both are set up locally, or run with: cargo test -p gen-framework-test-examples --ignored"]
#[tokio::test]
#[rstest]
async fn iterator_event_parsing_test(#[future] test_context: TestContext) {
    info!("=== Iterator-Based Event Parsing Test ===");

    let ctx = test_context.await;
    let setup = SimpleTokenSetup::new(&ctx).await;
    let mut event_parser = new_event_parser(setup.contract_code_id);

    // Mint and burn tokens
    let mint_amount = tokens_to_subunits_u128(500, setup.deploy_params.decimals);
    let burn_amount = tokens_to_subunits_u128(100, setup.deploy_params.decimals);

    let mint_payload = setup
        .issuer
        .mint(
            setup.holder_component_id.into(),
            AmountInSubunits::new(mint_amount),
        )
        .expect("build mint payload");
    let mint_activation_id =
        submit_and_wait(&setup.gen_client, &setup.deployer_signer, &mint_payload).await;

    let burn_payload = setup
        .holder
        .burn(AmountInSubunits::new(burn_amount))
        .expect("build burn payload");
    let burn_activation_id =
        submit_and_wait(&setup.gen_client, &setup.holder_signer, &burn_payload).await;

    let start_block = compute_start_block(
        ctx.json_rpc_client(),
        &[mint_activation_id, burn_activation_id],
    )
    .await;

    let mut mint_events: u32 = 0;
    let mut burn_events: u32 = 0;

    poll_blocks_until_satisfied(ctx.json_rpc_client(), start_block, |block| {
        for parsed in event_parser.iter_block(block) {
            let entity_id = get_event_entity_id(&parsed);
            if !setup.test_entity_ids.contains(&entity_id) {
                continue;
            }

            if let ParsedEvent::User { event, .. } = parsed
                && let Some(ft_event) = event.downcast_ref::<fungible_token::Events>()
            {
                match ft_event {
                    fungible_token::Events::Root(RootEvents::MintEvent(data)) => {
                        info!("[Iterator] MintEvent: {} tokens", u128::from(data.amount));
                        mint_events = mint_events.saturating_add(1);
                    }
                    fungible_token::Events::Holder(HolderEvents::BurnedEvent(data)) => {
                        info!(
                            "[Iterator] BurnedEvent: {} tokens",
                            u128::from(data.amount_burned)
                        );
                        burn_events = burn_events.saturating_add(1);
                    }
                    _ => {}
                }
            }
        }
        mint_events >= 1 && burn_events >= 1
    })
    .await;

    info!("=== Iterator Test Summary ===");
    info!("Mint events: {mint_events}");
    info!("Burn events: {burn_events}");

    assert_eq!(mint_events, 1, "Expected 1 mint event");
    assert_eq!(burn_events, 1, "Expected 1 burn event");

    info!("=== Iterator Event Parsing Test PASSED ===");
}

// =============================================================================
// Test: Filtered event parsing
// =============================================================================

/// Helper function to extract MintEvent from fungible token events.
fn extract_mint_event(event: &fungible_token::Events) -> Option<MintEvent> {
    match event {
        fungible_token::Events::Root(RootEvents::MintEvent(data)) => Some(data.clone()),
        _ => None,
    }
}

/// Helper function to extract BurnedEvent from fungible token events.
fn extract_burned_event(event: &fungible_token::Events) -> Option<BurnedEvent> {
    match event {
        fungible_token::Events::Holder(HolderEvents::BurnedEvent(data)) => Some(data.clone()),
        _ => None,
    }
}

/// Tests the filtered parsing API for extracting specific event types.
///
/// This test demonstrates using `parse_block_filtered()` and `iter_block_filtered()`
/// to efficiently extract only the events you care about.
#[ignore = "Requires a running validator and compiled contracts. Remove this #[ignore] once both are set up locally, or run with: cargo test -p gen-framework-test-examples --ignored"]
#[tokio::test]
#[rstest]
async fn filtered_event_parsing_test(#[future] test_context: TestContext) {
    info!("=== Filtered Event Parsing Test ===");

    let ctx = test_context.await;
    let setup = SimpleTokenSetup::new(&ctx).await;
    let mut event_parser = new_event_parser(setup.contract_code_id);

    // Execute transactions
    let mint_amount = tokens_to_subunits_u128(1000, setup.deploy_params.decimals);
    let burn_amount = tokens_to_subunits_u128(200, setup.deploy_params.decimals);

    let mint_payload = setup
        .issuer
        .mint(
            setup.holder_component_id.into(),
            AmountInSubunits::new(mint_amount),
        )
        .expect("build mint payload");
    let mint_activation_id =
        submit_and_wait(&setup.gen_client, &setup.deployer_signer, &mint_payload).await;

    let burn_payload = setup
        .holder
        .burn(AmountInSubunits::new(burn_amount))
        .expect("build burn payload");
    let burn_activation_id =
        submit_and_wait(&setup.gen_client, &setup.holder_signer, &burn_payload).await;

    let start_block = compute_start_block(
        ctx.json_rpc_client(),
        &[mint_activation_id, burn_activation_id],
    )
    .await;

    // Test parse_block_filtered for MintEvents and iter_block_filtered for BurnedEvents
    let mut all_mints: Vec<(BlockEventContext, MintEvent)> = Vec::new();
    let mut burn_count: u32 = 0;

    poll_blocks_until_satisfied(ctx.json_rpc_client(), start_block, |block| {
        let mints = event_parser
            .parse_block_filtered::<fungible_token::Events, _, _>(block, extract_mint_event);
        all_mints.extend(
            mints
                .into_iter()
                .filter(|(block_ctx, _)| setup.test_entity_ids.contains(block_ctx.entity_id())),
        );

        for (_context, _burn_data) in event_parser
            .iter_block_filtered::<fungible_token::Events, _, _>(block, extract_burned_event)
            .filter(|(block_ctx, _)| setup.test_entity_ids.contains(block_ctx.entity_id()))
        {
            burn_count = burn_count.saturating_add(1);
        }
        !all_mints.is_empty() && burn_count >= 1
    })
    .await;

    info!("Found {} MintEvent(s):", all_mints.len());
    for (context, mint_data) in &all_mints {
        info!(
            "  - Minted {} tokens to {} (new supply: {})",
            u128::from(mint_data.amount),
            mint_data.destination,
            u128::from(mint_data.new_total_supply)
        );
        info!("    Entity: {}", context.entity_id());
    }

    assert_eq!(all_mints.len(), 1, "Expected exactly 1 MintEvent");
    assert_eq!(
        u128::from(all_mints[0].1.amount),
        mint_amount,
        "Expected mint amount to match"
    );
    assert_eq!(burn_count, 1, "Expected exactly 1 BurnedEvent");

    info!("=== Filtered Parsing Test Summary ===");
    info!("MintEvents found: {}", all_mints.len());
    info!("BurnedEvents found: {burn_count}");

    info!("=== Filtered Event Parsing Test PASSED ===");
}

// =============================================================================
// Test: JSON serialization of user and kernel events
// =============================================================================

/// Tests that both user events and kernel events can be serialized to JSON
/// and that the JSON structure is correct and contains expected fields.
///
/// This test demonstrates the `tx bytes -> rust native type -> serde -> json` flow:
/// 1. Events arrive as Borsh-encoded bytes in block data
/// 2. They're deserialized into Rust types (KernelEvent, fungible_token::Events)
/// 3. The Rust types are then serialized to JSON via serde
/// 4. The JSON is validated for structure and can be deserialized back (roundtrip)
#[ignore = "Requires a running validator and compiled contracts. Remove this #[ignore] once both are set up locally, or run with: cargo test -p gen-framework-test-examples --ignored"]
#[tokio::test]
#[rstest]
async fn json_serialization_of_user_and_kernel_events(#[future] test_context: TestContext) {
    info!("=== JSON Serialization Test for User and Kernel Events ===");

    let ctx = test_context.await;
    let setup = FullTokenSetup::new(&ctx).await;
    let mut event_parser = new_event_parser(setup.contract_code_id);

    // Execute transactions that emit events
    let mint_amount = tokens_to_subunits_u128(1000, setup.deploy_params.decimals);
    let transfer_amount = tokens_to_subunits_u128(300, setup.deploy_params.decimals);
    let burn_amount = tokens_to_subunits_u128(100, setup.deploy_params.decimals);

    let mint_payload = setup
        .issuer
        .mint(
            setup.holder_1_component_id.into(),
            AmountInSubunits::new(mint_amount),
        )
        .expect("build mint payload");
    let mint_activation_id =
        submit_and_wait(&setup.gen_client, &setup.deployer_signer, &mint_payload).await;

    let transfer_payload = setup
        .holder_1
        .transfer_with_confirmation(
            AmountInSubunits::new(transfer_amount),
            setup.holder_2_component_id.into(),
        )
        .expect("build transfer payload");
    let transfer_activation_id =
        submit_and_wait(&setup.gen_client, &setup.holder_1_signer, &transfer_payload).await;

    let burn_payload = setup
        .holder_1
        .burn(AmountInSubunits::new(burn_amount))
        .expect("build burn payload");
    let burn_activation_id =
        submit_and_wait(&setup.gen_client, &setup.holder_1_signer, &burn_payload).await;

    // Fetch blocks (polling) and collect JSON representations
    let start_block = compute_start_block(
        ctx.json_rpc_client(),
        &[
            mint_activation_id,
            transfer_activation_id,
            burn_activation_id,
        ],
    )
    .await;

    let mut user_event_json: Vec<serde_json::Value> = Vec::new();
    let mut kernel_event_json: Vec<serde_json::Value> = Vec::new();
    let mut mint_event_json: Option<serde_json::Value> = None;
    let mut transfer_event_json: Option<serde_json::Value> = None;
    let mut burn_event_json: Option<serde_json::Value> = None;

    poll_blocks_until_satisfied(ctx.json_rpc_client(), start_block, |block| {
        let parsed_events = event_parser.parse_block(block);
        for parsed in &parsed_events {
            let entity_id = get_event_entity_id(parsed);
            if !setup.test_entity_ids.contains(&entity_id) {
                continue;
            }

            if let ParsedEvent::User { event, .. } = parsed {
                // Collect kernel event json from the enriched user event
                for ke in event.kernel_events() {
                    let json = kernel_event_to_json(ke);
                    info!(
                        "Kernel event JSON: {}",
                        serde_json::to_string_pretty(&json).unwrap_or_default()
                    );
                    kernel_event_json.push(json);
                }

                if let Some(contract_event) = event.downcast_ref::<fungible_token::Events>() {
                    let json = serde_json::to_value(contract_event)
                        .expect("user event should serialize to JSON");
                    info!(
                        "User event JSON: {}",
                        serde_json::to_string_pretty(&json).unwrap_or_default()
                    );
                    user_event_json.push(json.clone());

                    match contract_event {
                        fungible_token::Events::Root(RootEvents::MintEvent(_)) => {
                            mint_event_json = Some(json);
                        }
                        fungible_token::Events::Holder(HolderEvents::TransferCompletedEvent(_)) => {
                            transfer_event_json = Some(json);
                        }
                        fungible_token::Events::Holder(HolderEvents::BurnedEvent(_)) => {
                            burn_event_json = Some(json);
                        }
                        _ => {}
                    }
                }
            }
        }
        mint_event_json.is_some() && transfer_event_json.is_some() && burn_event_json.is_some()
    })
    .await;

    // Validate user event JSON structure
    info!("User event json collected: {}", user_event_json.len());
    assert!(
        !user_event_json.is_empty(),
        "Should have at least one user event serialized to JSON"
    );

    // Validate MintEvent JSON structure:
    // serde externally-tagged: {"Root": {"MintEvent": {"amount": N, "destination": ..., ...}}}
    let mint_json = mint_event_json.expect("Should have captured a MintEvent JSON");
    info!("Validating MintEvent JSON structure...");
    let root_inner = mint_json
        .get("Root")
        .expect("MintEvent should be under 'Root' component variant");
    let mint_inner = root_inner
        .get("MintEvent")
        .expect("Root variant should contain 'MintEvent'");
    assert!(
        mint_inner.get("amount").is_some(),
        "MintEvent JSON should have 'amount' field"
    );
    assert!(
        mint_inner.get("destination").is_some(),
        "MintEvent JSON should have 'destination' field"
    );
    assert!(
        mint_inner.get("new_total_supply").is_some(),
        "MintEvent JSON should have 'new_total_supply' field"
    );
    // AmountInSubunits uses #[serde(transparent)], so amount should be a plain number
    assert!(
        mint_inner["amount"].is_number(),
        "AmountInSubunits should serialize as a transparent number, got: {}",
        mint_inner["amount"]
    );
    assert_eq!(
        mint_inner["amount"].as_u64(),
        Some(mint_amount as u64),
        "MintEvent amount should match the minted amount"
    );
    info!("MintEvent JSON structure validated");

    // Validate TransferCompletedEvent JSON structure:
    // {"Holder": {"TransferCompletedEvent": {"from": ..., "to": ..., "amount": N, ...}}}
    let transfer_json =
        transfer_event_json.expect("Should have captured a TransferCompletedEvent JSON");
    info!("Validating TransferCompletedEvent JSON structure...");
    let transfer_holder_inner = transfer_json
        .get("Holder")
        .expect("TransferCompletedEvent should be under 'Holder' component variant");
    let transfer_inner = transfer_holder_inner
        .get("TransferCompletedEvent")
        .expect("Holder variant should contain 'TransferCompletedEvent'");
    assert!(
        transfer_inner.get("from").is_some(),
        "TransferCompletedEvent JSON should have 'from' field"
    );
    assert!(
        transfer_inner.get("to").is_some(),
        "TransferCompletedEvent JSON should have 'to' field"
    );
    assert!(
        transfer_inner.get("amount").is_some(),
        "TransferCompletedEvent JSON should have 'amount' field"
    );
    assert!(
        transfer_inner["amount"].is_number(),
        "Transfer amount should be a transparent number"
    );
    assert_eq!(
        transfer_inner["amount"].as_u64(),
        Some(transfer_amount as u64),
        "Transfer amount should match"
    );
    info!("TransferCompletedEvent JSON structure validated");

    // Validate BurnedEvent JSON structure:
    // {"Holder": {"BurnedEvent": {"holder": ..., "amount_burned": N, ...}}}
    let burn_json = burn_event_json.expect("Should have captured a BurnedEvent JSON");
    info!("Validating BurnedEvent JSON structure...");
    let burn_holder_inner = burn_json
        .get("Holder")
        .expect("BurnedEvent should be under 'Holder' component variant");
    let burn_inner = burn_holder_inner
        .get("BurnedEvent")
        .expect("Holder variant should contain 'BurnedEvent'");
    assert!(
        burn_inner.get("holder").is_some(),
        "BurnedEvent JSON should have 'holder' field"
    );
    assert!(
        burn_inner.get("amount_burned").is_some(),
        "BurnedEvent JSON should have 'amount_burned' field"
    );
    assert!(
        burn_inner["amount_burned"].is_number(),
        "Burned amount should be a transparent number"
    );
    assert_eq!(
        burn_inner["amount_burned"].as_u64(),
        Some(burn_amount as u64),
        "Burned amount should match"
    );
    info!("BurnedEvent JSON structure validated");

    // Validate user event JSON roundtrip (JSON -> Rust type -> JSON)
    info!("Testing user event JSON roundtrip deserialization...");
    let mint_roundtrip: fungible_token::Events = serde_json::from_value(mint_json.clone())
        .expect("MintEvent JSON should deserialize back to fungible_token::Events");
    let mint_roundtrip_json = serde_json::to_value(&mint_roundtrip)
        .expect("Roundtrip type should serialize back to JSON");
    assert_eq!(
        mint_json, mint_roundtrip_json,
        "MintEvent JSON roundtrip should produce identical JSON"
    );
    info!("MintEvent JSON roundtrip passed");

    let transfer_roundtrip: fungible_token::Events = serde_json::from_value(transfer_json.clone())
        .expect("TransferCompletedEvent JSON should deserialize back");
    let transfer_roundtrip_json = serde_json::to_value(&transfer_roundtrip)
        .expect("Roundtrip type should serialize back to JSON");
    assert_eq!(
        transfer_json, transfer_roundtrip_json,
        "TransferCompletedEvent JSON roundtrip should produce identical JSON"
    );
    info!("TransferCompletedEvent JSON roundtrip passed");

    let burn_roundtrip: fungible_token::Events = serde_json::from_value(burn_json.clone())
        .expect("BurnedEvent JSON should deserialize back");
    let burn_roundtrip_json =
        serde_json::to_value(&burn_roundtrip).expect("Roundtrip type should serialize back");
    assert_eq!(
        burn_json, burn_roundtrip_json,
        "BurnedEvent JSON roundtrip should produce identical JSON"
    );
    info!("BurnedEvent JSON roundtrip passed");

    // Validate kernel event JSON structure
    info!("Kernel event json collected: {}", kernel_event_json.len());

    // Kernel events use serde externally-tagged enum format.
    // Each JSON should be an object with exactly one key (the variant name).
    for kernel_json in &kernel_event_json {
        let obj = kernel_json
            .as_object()
            .expect("Kernel event JSON should be an object");
        assert_eq!(
            obj.len(),
            1,
            "Kernel event JSON should have exactly one key (the variant name), got: {:?}",
            obj.keys().collect::<Vec<_>>()
        );

        let variant_name = obj.keys().next().expect("should have one key");
        let variant_data = &obj[variant_name];

        // Each variant's inner data should be a JSON object with known fields
        match variant_name.as_str() {
            "AsyncEntrypointCallResult" | "SyncEntrypointCallResult" => {
                assert!(
                    variant_data.get("execution_id").is_some(),
                    "{variant_name} should have 'execution_id'"
                );
                assert!(
                    variant_data.get("call_result").is_some(),
                    "{variant_name} should have 'call_result'"
                );
            }
            "AsyncEntrypointCall" | "SyncEntrypointCall" => {
                assert!(
                    variant_data.get("execution_id").is_some(),
                    "{variant_name} should have 'execution_id'"
                );
                assert!(
                    variant_data.get("entrypoint_name").is_some(),
                    "{variant_name} should have 'entrypoint_name'"
                );
                assert!(
                    variant_data.get("callee").is_some(),
                    "{variant_name} should have 'callee'"
                );
                assert!(
                    variant_data.get("caller").is_some(),
                    "{variant_name} should have 'caller'"
                );
            }
            "CallRouted" => {
                assert!(
                    variant_data.get("execution_id").is_some(),
                    "CallRouted should have 'execution_id'"
                );
                assert!(
                    variant_data.get("endpoint_name").is_some(),
                    "CallRouted should have 'endpoint_name'"
                );
            }
            "ExecutionYield" => {
                assert!(
                    variant_data.get("execution_id").is_some(),
                    "ExecutionYield should have 'execution_id'"
                );
                assert!(
                    variant_data.get("gas_used").is_some(),
                    "ExecutionYield should have 'gas_used'"
                );
                assert!(
                    variant_data.get("next_step").is_some(),
                    "ExecutionYield should have 'next_step'"
                );
            }
            other => {
                info!("Unknown kernel event variant: {other}");
            }
        }
    }

    // Kernel events may not be present if payloads were truncated, but if present they
    // should all have valid structure (validated above).
    if kernel_event_json.is_empty() {
        info!("Warning: No kernel events captured (truncated payloads may prevent decoding)");
    } else {
        info!(
            "All {} kernel event json have valid structure",
            kernel_event_json.len()
        );
    }

    info!("=== JSON Serialization Test PASSED ===");
}

// =============================================================================
// Test: Multi-filter API for collecting multiple event types in one pass
// =============================================================================

/// Tests the multi-filter API where multiple filters are registered upfront
/// and applied during a single `parse_block_with_filters` call.
///
/// This is more efficient than calling `parse_block_filtered` multiple times
/// because the block is only parsed once.
#[ignore = "Requires a running validator and compiled contracts. Remove this #[ignore] once both are set up locally, or run with: cargo test -p gen-framework-test-examples --ignored"]
#[tokio::test]
#[rstest]
async fn multi_filter_event_parsing_test(#[future] test_context: TestContext) {
    info!("=== Multi-Filter Event Parsing Test ===");

    let ctx = test_context.await;
    let setup = SimpleTokenSetup::new(&ctx).await;
    let mut event_parser = new_event_parser(setup.contract_code_id);

    // Register multiple filters before parsing
    let mint_filter: FilterId =
        event_parser.register_filter::<fungible_token::Events, _, _>(|event| match event {
            fungible_token::Events::Root(RootEvents::MintEvent(data)) => Some(data.clone()),
            _ => None,
        });

    let burn_filter: FilterId =
        event_parser.register_filter::<fungible_token::Events, _, _>(|event| match event {
            fungible_token::Events::Holder(HolderEvents::BurnedEvent(data)) => Some(data.clone()),
            _ => None,
        });

    assert_eq!(event_parser.filter_count(), 2);

    // Execute transactions
    let mint_amount = tokens_to_subunits_u128(1000, setup.deploy_params.decimals);
    let burn_amount = tokens_to_subunits_u128(200, setup.deploy_params.decimals);

    let mint_payload = setup
        .issuer
        .mint(
            setup.holder_component_id.into(),
            AmountInSubunits::new(mint_amount),
        )
        .expect("build mint payload");
    let mint_activation_id =
        submit_and_wait(&setup.gen_client, &setup.deployer_signer, &mint_payload).await;

    let burn_payload = setup
        .holder
        .burn(AmountInSubunits::new(burn_amount))
        .expect("build burn payload");
    let burn_activation_id =
        submit_and_wait(&setup.gen_client, &setup.holder_signer, &burn_payload).await;

    let start_block = compute_start_block(
        ctx.json_rpc_client(),
        &[mint_activation_id, burn_activation_id],
    )
    .await;

    // Use the multi-filter API to collect both event types in a single pass
    let mut all_mints: Vec<(BlockEventContext, MintEvent)> = Vec::new();
    let mut all_burns: Vec<(BlockEventContext, BurnedEvent)> = Vec::new();

    poll_blocks_until_satisfied(ctx.json_rpc_client(), start_block, |block| {
        let mut results: FilteredResults = event_parser.parse_block_with_filters(block);

        let mints = results.take::<MintEvent>(mint_filter);
        all_mints.extend(
            mints
                .into_iter()
                .filter(|(block_ctx, _)| setup.test_entity_ids.contains(block_ctx.entity_id())),
        );

        let burns = results.take::<BurnedEvent>(burn_filter);
        all_burns.extend(
            burns
                .into_iter()
                .filter(|(block_ctx, _)| setup.test_entity_ids.contains(block_ctx.entity_id())),
        );

        !all_mints.is_empty() && !all_burns.is_empty()
    })
    .await;

    info!("Found {} MintEvent(s):", all_mints.len());
    for (context, mint_data) in &all_mints {
        info!(
            "  - Minted {} tokens to {} (new supply: {})",
            u128::from(mint_data.amount),
            mint_data.destination,
            u128::from(mint_data.new_total_supply)
        );
        info!("    Entity: {}", context.entity_id());
    }

    info!("Found {} BurnedEvent(s):", all_burns.len());
    for (context, burn_data) in &all_burns {
        info!(
            "  - Burned {} tokens by {}",
            u128::from(burn_data.amount_burned),
            burn_data.holder
        );
        info!("    Entity: {}", context.entity_id());
    }

    assert_eq!(all_mints.len(), 1, "Expected exactly 1 MintEvent");
    assert_eq!(
        u128::from(all_mints[0].1.amount),
        mint_amount,
        "Expected mint amount to match"
    );
    assert_eq!(all_burns.len(), 1, "Expected exactly 1 BurnedEvent");
    assert_eq!(
        u128::from(all_burns[0].1.amount_burned),
        burn_amount,
        "Expected burn amount to match"
    );

    // Verify unregister works
    assert!(event_parser.unregister_filter(mint_filter));
    assert!(!event_parser.unregister_filter(mint_filter));
    assert_eq!(event_parser.filter_count(), 1);

    info!("=== Multi-Filter Event Parsing Test PASSED ===");
}

// =============================================================================
// Test: Kernel event monitoring
// =============================================================================

/// Tracks counts of each kernel event variant seen during block scanning.
#[derive(Debug, Default)]
struct KernelEventCounts {
    async_entrypoint_call: u32,
    sync_entrypoint_call: u32,
    async_entrypoint_call_result: u32,
    sync_entrypoint_call_result: u32,
    call_routed: u32,
    execution_yield: u32,
}

impl KernelEventCounts {
    fn total(&self) -> u32 {
        self.async_entrypoint_call
            .saturating_add(self.sync_entrypoint_call)
            .saturating_add(self.async_entrypoint_call_result)
            .saturating_add(self.sync_entrypoint_call_result)
            .saturating_add(self.call_routed)
            .saturating_add(self.execution_yield)
    }
}

/// Processes a single kernel event: logs its details and increments the appropriate counter.
///
/// This function demonstrates exhaustive matching over all `KernelEvent` variants,
/// serving as a reference for explorers and indexers that need to handle every
/// kernel event type.
fn process_kernel_event(ke: &KernelEvent, counts: &mut KernelEventCounts) {
    match ke {
        KernelEvent::AsyncEntrypointCall(data) => {
            info!(
                "AsyncEntrypointCall: execution_id={}, entrypoint='{}', callee={}, caller={:?}",
                data.execution_id(),
                data.entrypoint_name(),
                data.callee(),
                data.caller(),
            );
            counts.async_entrypoint_call = counts.async_entrypoint_call.saturating_add(1);
        }
        KernelEvent::SyncEntrypointCall(data) => {
            info!(
                "SyncEntrypointCall: execution_id={}, entrypoint='{}', callee={}, caller={:?}",
                data.execution_id(),
                data.entrypoint_name(),
                data.callee(),
                data.caller(),
            );
            counts.sync_entrypoint_call = counts.sync_entrypoint_call.saturating_add(1);
        }
        KernelEvent::AsyncEntrypointCallResult(data) => {
            let result_str = if data.call_result().is_ok() {
                "Ok"
            } else {
                "Err"
            };
            info!(
                "AsyncEntrypointCallResult: execution_id={}, result={}",
                data.execution_id(),
                result_str,
            );
            counts.async_entrypoint_call_result =
                counts.async_entrypoint_call_result.saturating_add(1);
        }
        KernelEvent::SyncEntrypointCallResult(data) => {
            let result_str = if data.call_result().is_ok() {
                "Ok"
            } else {
                "Err"
            };
            info!(
                "SyncEntrypointCallResult: execution_id={}, result={}",
                data.execution_id(),
                result_str,
            );
            counts.sync_entrypoint_call_result =
                counts.sync_entrypoint_call_result.saturating_add(1);
        }
        KernelEvent::CallRouted(data) => {
            info!(
                "CallRouted: execution_id={}, endpoint='{}', original_callee={}, routed_to_index={:?}",
                data.execution_id(),
                data.endpoint_name(),
                data.original_callee(),
                data.routed_to_component_index(),
            );
            counts.call_routed = counts.call_routed.saturating_add(1);
        }
        KernelEvent::ExecutionYield(data) => {
            let finished = ke.is_execution_finished();
            info!(
                "ExecutionYield: execution_id={}, gas_used={:?}, next_step={:?}, finished={}",
                data.execution_id, data.gas_used, data.next_step, finished,
            );
            counts.execution_yield = counts.execution_yield.saturating_add(1);
        }
        // KernelEvent is #[non_exhaustive], so handle future variants gracefully
        _ => {
            info!("Unknown kernel event variant: {}", ke.event_name());
        }
    }
}

/// Tests monitoring kernel events from blocks.
///
/// This test demonstrates how an explorer or indexer can extract and process
/// kernel events from blocks. Kernel events are system-level events emitted
/// by the GVM runtime during contract execution. They provide execution context
/// such as:
///
/// - **AsyncEntrypointCall / SyncEntrypointCall**: A contract entrypoint was invoked,
///   includes the callee component ID, entrypoint name, and caller origin.
/// - **AsyncEntrypointCallResult / SyncEntrypointCallResult**: The result of a call,
///   with the execution ID and success/error outcome.
/// - **CallRouted**: A call was redirected via the default route mechanism to a
///   different component index within the same entity.
/// - **ExecutionYield**: Emitted on each execution yield with gas consumed and the
///   next step (Finish, AsyncRequest, SyncCall).
///
/// Kernel events always carry an `execution_id` that correlates related events
/// across operations and blocks.
#[ignore = "Requires a running validator and compiled contracts. Remove this #[ignore] once both are set up locally, or run with: cargo test -p gen-framework-test-examples --ignored"]
#[tokio::test]
#[rstest]
async fn kernel_event_monitoring_test(#[future] test_context: TestContext) {
    info!("=== Kernel Event Monitoring Test ===");

    let ctx = test_context.await;
    let setup = SimpleTokenSetup::new(&ctx).await;

    // Execute a mint and burn to generate kernel events from multiple entrypoints
    let mint_amount = tokens_to_subunits_u128(500, setup.deploy_params.decimals);
    let burn_amount = tokens_to_subunits_u128(100, setup.deploy_params.decimals);

    let mint_payload = setup
        .issuer
        .mint(
            setup.holder_component_id.into(),
            AmountInSubunits::new(mint_amount),
        )
        .expect("build mint payload");
    let mint_activation_id =
        submit_and_wait(&setup.gen_client, &setup.deployer_signer, &mint_payload).await;

    let burn_payload = setup
        .holder
        .burn(AmountInSubunits::new(burn_amount))
        .expect("build burn payload");
    let burn_activation_id =
        submit_and_wait(&setup.gen_client, &setup.holder_signer, &burn_payload).await;

    let start_block = compute_start_block(
        ctx.json_rpc_client(),
        &[mint_activation_id, burn_activation_id],
    )
    .await;

    // Scan blocks using extract_gvm_events_from_block and filter for kernel events
    let mut counts = KernelEventCounts::default();
    let mut unique_execution_ids: HashSet<String> = HashSet::new();
    let mut found_finished_execution = false;

    poll_blocks_until_satisfied(ctx.json_rpc_client(), start_block, |block| {
        let gvm_events = extract_gvm_events_from_block(block).expect("should extract GVM events");

        for (context, gvm_event) in &gvm_events {
            if !setup.test_entity_ids.contains(context.entity_id()) {
                continue;
            }

            match gvm_event {
                GvmEvent::Kernel(ke) => {
                    info!(
                        "[entity={}, activation={}] Kernel: {}",
                        context.entity_id(),
                        context.activation_id(),
                        ke.display_detail(),
                    );
                    // Track unique execution IDs to show correlation
                    unique_execution_ids.insert(ke.execution_id().to_string());

                    if ke.is_execution_finished() {
                        found_finished_execution = true;
                    }

                    process_kernel_event(ke, &mut counts);
                }
                GvmEvent::User(raw) => {
                    info!(
                        "[entity={}, activation={}] User event (skipped): {}",
                        context.entity_id(),
                        context.activation_id(),
                        raw.event_name(),
                    );
                }
            }
        }

        // We expect at least one ExecutionYield with Finish to know execution completed
        found_finished_execution && counts.total() > 0
    })
    .await;

    // Log summary
    info!("=== Kernel Event Summary ===");
    info!(
        "AsyncEntrypointCall:       {}",
        counts.async_entrypoint_call
    );
    info!("SyncEntrypointCall:        {}", counts.sync_entrypoint_call);
    info!(
        "AsyncEntrypointCallResult: {}",
        counts.async_entrypoint_call_result
    );
    info!(
        "SyncEntrypointCallResult:  {}",
        counts.sync_entrypoint_call_result
    );
    info!("CallRouted:                {}", counts.call_routed);
    info!("ExecutionYield:            {}", counts.execution_yield);
    info!("Total kernel events:       {}", counts.total());
    info!("Unique execution IDs:      {}", unique_execution_ids.len());

    // Validate: mint + burn should produce at least some entrypoint calls and yields
    assert!(
        counts.total() > 0,
        "Should have observed at least one kernel event"
    );
    assert!(
        counts.execution_yield > 0,
        "Should have at least one ExecutionYield event"
    );
    assert!(
        found_finished_execution,
        "Should have observed at least one ExecutionYield with Finish"
    );
    // Entrypoint calls: async or sync calls should be present from the mint/burn operations
    let total_entrypoint_calls = counts
        .async_entrypoint_call
        .saturating_add(counts.sync_entrypoint_call);
    assert!(
        total_entrypoint_calls > 0,
        "Should have at least one entrypoint call (async or sync)"
    );
    assert!(
        !unique_execution_ids.is_empty(),
        "Should have tracked at least one unique execution ID"
    );

    // Also verify kernel events are accessible via EventParser's enriched user events
    let mut event_parser = new_event_parser(setup.contract_code_id);
    let mut enriched_kernel_count: u32 = 0;

    poll_blocks_until_satisfied(ctx.json_rpc_client(), start_block, |block| {
        for parsed in event_parser.parse_block(block) {
            let entity_id = get_event_entity_id(&parsed);
            if !setup.test_entity_ids.contains(&entity_id) {
                continue;
            }
            // Every ParsedEvent carries associated kernel events
            let attached_kernel_events = parsed.kernel_events();
            for ke in attached_kernel_events {
                info!(
                    "  Enriched kernel event on {}: {}",
                    parsed.as_raw().map_or("user-event", |r| r.event_name()),
                    ke.display_detail(),
                );
                enriched_kernel_count = enriched_kernel_count.saturating_add(1);
            }
        }
        enriched_kernel_count > 0
    })
    .await;

    info!("Kernel events attached to parsed events: {enriched_kernel_count}");
    assert!(
        enriched_kernel_count > 0,
        "Enriched user events should carry associated kernel events"
    );

    info!("=== Kernel Event Monitoring Test PASSED ===");
}
