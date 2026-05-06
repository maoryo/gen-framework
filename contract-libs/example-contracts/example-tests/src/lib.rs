//! Integration-test building blocks for the Gen example contracts.
//!
//! This crate is the client-side half of the 12-step Gen smart-contract
//! workshop. The contracts themselves live next to us in
//! `example-contracts/N-<topic>/`; each function below deploys one of those
//! contracts onto a live validator and exercises it through the auto-generated
//! client SDK so you can see the full round-trip — build → push → deploy →
//! call → read-back — as a single readable story.
//!
//! ## Why each step is a `pub async fn`, not a `#[test]`
//!
//! The workshop logic is exposed as plain `pub async fn step_0N_xxx(ctx: &TestContext)`
//! so any harness can drive it against its own [`TestContext`]. Inside this
//! crate, `tests/example_contracts_tests.rs` wraps each one in
//! `#[tokio::test] #[rstest] #[ignore]` so a developer can run a single
//! example manually against a validator they started themselves.
//!
//! ## What a "step" looks like, in code
//!
//! Every step follows roughly the same recipe and it's worth reading once
//! carefully — after that the rest of the file will feel familiar:
//!
//! 1. **Create signers and entities.** `ctx.new_signer()` gives you a fresh
//!    keypair; each signer has a corresponding on-chain `EntityId` you can
//!    deploy contracts onto. `ctx.create_accounts(&[...])` creates the
//!    on-chain accounts for those entities so they are ready to submit
//!    transactions.
//! 2. **Get a `gen_client`.** This is the RPC handle that actually talks to
//!    the validator.
//! 3. **Push the contract binary.** Uploads the compiled RISC-V binary and
//!    returns a `GvmContractCodeId` — a content-addressed reference to the
//!    code, not a running contract yet.
//! 4. **Deploy the contract.** Instantiates the code on an entity and runs
//!    `#[deploy]`. The return value is a typed `Root` client you can use to
//!    call methods on the running contract.
//! 5. **Call methods and assert.** Views take the calling `account`
//!    (`GvmAccount`); `#[public]`/`#[owner]`/`#[private]` transactions don't
//!    (the signer on `.execute(&client, &signer)` supplies identity).
//!
//! Each individual step's doc comment explains what's new compared to the
//! previous one so you can read them in order.

use client_sdk::ActivationOptions;
use client_sdk::activation_result::ActivationResultError;
use client_sdk::errors::SdkError;
use client_sdk::types::{AmountInSubunits, GvmAccount};
use client_sdk_macros::generate_contract_client;
use gen_test_tools::TestContext;
use tracing::info;
use vm_primitives::external_activation::ActivationTag;

// ============================================================================
// Contract client generation — one per example contract.
//
// `#[generate_contract_client]` reads a contract's ABI/modules JSON at compile
// time and produces a typed Rust module with:
//   - `push_contract(...)` and `deploy_contract(...)` free functions,
//   - `install_<component>(...)` free functions (one per non-root component),
//   - a `Root` (and any other) client struct whose methods mirror the
//     contract's `#[view]` / `#[public]` / `#[owner]` / `#[private]` methods.
//
// Paths are resolved relative to this crate's Cargo.toml so they keep working
// no matter which workspace depends on us.
// ============================================================================

#[generate_contract_client("../01-root-deployment/artifacts/root_deployment_modules.json")]
pub mod root_deployment {}

#[generate_contract_client("../02-root-counter/artifacts/root_counter_modules.json")]
pub mod root_counter {}

#[generate_contract_client("../03-multi-component/artifacts/multi_component_modules.json")]
pub mod multi_component {}

#[generate_contract_client(
    "../04-cross-contract-install/artifacts/cross_contract_install_modules.json"
)]
pub mod cross_contract_install {}

#[generate_contract_client("../05-custom-errors/artifacts/custom_errors_modules.json")]
pub mod custom_errors {}

#[generate_contract_client(
    "../06-async-error-handling/artifacts/async_error_handling_modules.json"
)]
pub mod async_error_handling {}

#[generate_contract_client("../07-events-and-context/artifacts/events_and_context_modules.json")]
pub mod events_and_context {}

#[generate_contract_client(
    "../08-collections-and-storage/artifacts/collections_and_storage_modules.json"
)]
pub mod collections_and_storage {}

#[generate_contract_client(
    "../09-entity-creation-and-callbacks/artifacts/entity_creation_and_callbacks_modules.json"
)]
pub mod entity_creation_and_callbacks {}

#[generate_contract_client(
    "../10-fungible-token-integration/artifacts/fungible_token_integration_modules.json"
)]
pub mod fungible_token_integration {}

#[generate_contract_client("../11-default-routes/artifacts/default_routes_modules.json")]
pub mod default_routes {}

#[generate_contract_client("../12-delegated-access/artifacts/delegated_access_modules.json")]
pub mod delegated_access {}

// Fungible token client — needed by step 10. The FT contract lives under
// `genesis-framework/` because it ships with Gen's genesis state.
#[generate_contract_client(
    "../../genesis-framework/fungible-token/artifacts/fungible_token_modules.json"
)]
pub mod fungible_token {}

// ============================================================================
// Step 1: Root Deployment — the absolute minimum contract
// ============================================================================

/// Deploys the bare-minimum Gen contract and verifies the full lifecycle works.
///
/// The contract in `01-root-deployment/` has no state and no methods — just a
/// single `#[deploy] async fn deploy() -> Result<Self>` returning `Self`. That
/// is literally the smallest valid Gen contract you can write.
///
/// Goal of the test: prove you can push + deploy a contract end-to-end with
/// the client SDK. Every other step builds on this exact shape.
pub async fn step_01_root_deployment(ctx: &TestContext) {
    // Fresh signer → fresh entity. The entity is the on-chain "account" that
    // will host the deployed contract's root component.
    let deployer = ctx.new_signer();
    let deployer_account = deployer.account();

    // Create/register the on-chain account so it can submit transactions.
    // If the scenario needs balance, call `ctx.faucet(...)` explicitly.
    ctx.create_accounts(&[deployer_account])
        .await
        .expect("create_accounts should succeed");

    // The RPC handle. Everything we do below flows through this client.
    let gen_client = ctx.gen_client().expect("gen client should be created");

    // PUSH: upload the compiled RISC-V binary. Returns a `GvmContractCodeId`
    // — a content hash, not a running contract. One push can be reused to
    // deploy many instances.
    let push_id = root_deployment::push_contract(deployer_account, tokio::fs::read)
        .await
        .expect("push payload should build")
        .execute(&gen_client, &deployer)
        .await
        .expect("push should succeed");

    // DEPLOY: instantiate the pushed code on `deployer_account` and run its
    // `#[deploy]` method. The returned handle would let us call methods — but
    // this contract has none, so we just drop it.
    let _root = root_deployment::deploy_contract(deployer_account, push_id)
        .expect("deploy payload should build")
        .execute(&gen_client, &deployer)
        .await
        .expect("deploy should succeed");

    info!("Step 1: Root deployment succeeded");
}

// ============================================================================
// Step 2: Root Counter — persistent state + access modifiers
// ============================================================================

/// Exercises a counter contract with persistent state and three access levels.
///
/// The contract in `02-root-counter/` adds a `counter: u64` struct field
/// (auto-persisted between calls) and three methods:
/// - `#[view] get_counter` — read-only, can be called by anyone,
/// - `#[public] increment` — anyone can mutate,
/// - `#[owner] reset` — only the entity owner (the signer who deployed it).
///
/// Goal of the test: show how the client SDK distinguishes views from
/// transactions, and that the contract really persists its state between
/// invocations (increment twice → counter is 2, not 1).
pub async fn step_02_root_counter(ctx: &TestContext) {
    // Same boilerplate as step 1. From here on each step reuses this pattern.
    let deployer = ctx.new_signer();
    let deployer_account = deployer.account();

    ctx.create_accounts(&[deployer_account])
        .await
        .expect("bootstrap should succeed");

    let gen_client = ctx.gen_client().expect("gen client should be created");

    let push_id = root_counter::push_contract(deployer_account, tokio::fs::read)
        .await
        .expect("push payload should build")
        .execute(&gen_client, &deployer)
        .await
        .expect("push should succeed");

    // `deploy_contract` returns a typed handle — `root_counter::root::Root` —
    // whose methods are the ones from the contract. That's what we'll call.
    let root_client = root_counter::deploy_contract(deployer_account, push_id)
        .expect("deploy payload should build")
        .execute(&gen_client, &deployer)
        .await
        .expect("deploy should succeed");

    // VIEW: `get_counter` takes a `caller: GvmAccount` because views need to
    // know *who is reading* (for gas / access checks). They use `.execute(&gen_client)`
    // — no signer — because no transaction is produced.
    assert_eq!(
        root_client
            .get_counter(deployer_account)
            .expect("get_counter payload should build")
            .execute(&gen_client)
            .await
            .expect("get_counter should succeed"),
        0,
        "Counter should start at 0",
    );

    // TRANSACTION: `increment` takes no `account` — the signer passed to
    // `.execute_with_options(...)` supplies the caller identity.
    //
    // We tag each increment with a distinct `ActivationTag` so that the two
    // back-to-back identical calls below produce distinct activation ids.
    // The activation id is `hash(header || tag || signer || target || payload)`;
    // without a varying tag the validator would reject the second one with
    // `Duplicate activation`.
    assert_eq!(
        root_client
            .increment()
            .expect("increment payload should build")
            .execute_with_options(
                &gen_client,
                &deployer,
                // tag=1: "first increment in this test".
                &ActivationOptions::builder()
                    .tag(ActivationTag::new(1))
                    .build(),
            )
            .await
            .expect("increment should succeed"),
        1,
        "Counter should be 1 after increment",
    );

    assert_eq!(
        root_client
            .increment()
            .expect("increment payload should build")
            .execute_with_options(
                &gen_client,
                &deployer,
                // tag=2: "second increment" — different from tag=1 so the
                // activation id differs.
                &ActivationOptions::builder()
                    .tag(ActivationTag::new(2))
                    .build(),
            )
            .await
            .expect("increment should succeed"),
        2,
        "Counter should be 2 after second increment",
    );

    // Read back via view — should agree with the last increment's return.
    assert_eq!(
        root_client
            .get_counter(deployer_account)
            .expect("get_counter payload should build")
            .execute(&gen_client)
            .await
            .expect("get_counter should succeed"),
        2,
    );

    // `#[owner]` method. Works here because `deployer` is the entity owner.
    // If a different signer tried this, the access check would reject it.
    assert_eq!(
        root_client
            .reset()
            .expect("reset payload should build")
            .execute(&gen_client, &deployer)
            .await
            .expect("reset should succeed"),
        0,
        "Counter should be 0 after reset",
    );

    info!("Step 2: Root counter test passed");
}

// ============================================================================
// Step 3: Multi-Component — root + resetter, same contract, cross-component call
// ============================================================================

/// Deploys a contract with two components living in the same contract instance:
/// a root counter and a resetter. The resetter, installed on a *different*
/// entity, calls back into the root's `#[private] reset` method.
///
/// Goal of the test: show how to install a non-root component
/// (`install_resetter`) and trigger a cross-component remote call. This is
/// the foundation for every "multi-piece" contract later in the workshop.
pub async fn step_03_multi_component(ctx: &TestContext) {
    // Two entities this time: one for the root (which owns the counter) and
    // one for the resetter sub-component.
    let deployer = ctx.new_signer();
    let resetter_owner = ctx.new_signer();
    let deployer_account = deployer.account();
    let resetter_account = resetter_owner.account();

    ctx.create_accounts(&[deployer_account, resetter_account])
        .await
        .expect("bootstrap should succeed");

    let gen_client = ctx.gen_client().expect("gen client should be created");

    // Push + deploy the root counter, exactly like step 2.
    let push_id = multi_component::push_contract(deployer_account, tokio::fs::read)
        .await
        .expect("push payload should build")
        .execute(&gen_client, &deployer)
        .await
        .expect("push should succeed");

    let root_client = multi_component::deploy_contract(deployer_account, push_id)
        .expect("deploy payload should build")
        .execute(&gen_client, &deployer)
        .await
        .expect("deploy should succeed");

    // `gvm_contract()` returns a handle that names "the contract this root
    // belongs to". We'll need it to install the resetter against the right
    // contract instance.
    let contract = root_client.gvm_contract();

    // Set up some state so we can check the resetter actually does something.
    assert_eq!(
        root_client
            .increment()
            .expect("increment payload should build")
            .execute(&gen_client, &deployer)
            .await
            .expect("increment should succeed"),
        1,
    );

    // INSTALL the resetter component on `resetter_account`, tied back to the
    // same contract instance as the root. The returned handle is a typed
    // client for that resetter.
    let resetter_client = multi_component::install_resetter(resetter_account, contract)
        .expect("install payload should build")
        .execute(&gen_client, &resetter_owner)
        .await
        .expect("resetter install should succeed");

    // Call the resetter as its owner. Internally the resetter makes a remote
    // call to the root's `#[private] reset()` — which only same-contract
    // components are allowed to invoke. Its return value is the pre-reset
    // counter.
    let pre_reset = resetter_client
        .reset()
        .expect("reset payload should build")
        .execute(&gen_client, &resetter_owner)
        .await
        .expect("reset via resetter should succeed");
    assert_eq!(pre_reset, 1, "Pre-reset value should be 1");

    // Confirm the root's state really did get mutated by the remote call.
    assert_eq!(
        root_client
            .get_counter(deployer_account)
            .expect("get_counter payload should build")
            .execute(&gen_client)
            .await
            .expect("get_counter should succeed"),
        0,
        "Counter should be 0 after resetter reset",
    );

    info!("Step 3: Multi-component test passed");
}

// ============================================================================
// Step 4: Cross-Contract Install — install step 3's component from a new contract
// ============================================================================

/// Deploys a *different* contract that, in its own `#[deploy]`, programmatically
/// installs step 3's resetter component on itself.
///
/// Where step 3 installed the resetter from the client side, step 4 shows the
/// contract-to-contract version of the same pattern — one contract composing
/// with another just by referring to its contract type.
///
/// Goal of the test: demonstrate "cross-contract install" and prove that a
/// deploy can do real on-chain work beyond just initializing state.
pub async fn step_04_cross_contract_install(ctx: &TestContext) {
    // Two entities: one hosts the multi-component contract (step 3), the
    // other hosts the new cross-contract-installer contract (step 4).
    let mc_deployer = ctx.new_signer();
    let cci_deployer = ctx.new_signer();
    let mc_account = mc_deployer.account();
    let cci_account = cci_deployer.account();

    ctx.create_accounts(&[mc_account, cci_account])
        .await
        .expect("bootstrap should succeed");

    let gen_client = ctx.gen_client().expect("gen client should be created");

    // === Stage 1: deploy step 3's multi-component contract. ===
    let mc_push = multi_component::push_contract(mc_account, tokio::fs::read)
        .await
        .expect("push mc payload")
        .execute(&gen_client, &mc_deployer)
        .await
        .expect("push mc should succeed");

    let mc_root = multi_component::deploy_contract(mc_account, mc_push)
        .expect("deploy mc payload")
        .execute(&gen_client, &mc_deployer)
        .await
        .expect("deploy mc should succeed");

    let mc_contract = mc_root.gvm_contract();

    // Give it some state so the resetter has something to clear. Both
    // `increment()` calls are identical (no args, same signer, same target),
    // so without a distinct `ActivationTag` on each the second would collide
    // with the first's activation id and get rejected as a duplicate.
    mc_root
        .increment()
        .expect("increment payload")
        .execute_with_options(
            &gen_client,
            &mc_deployer,
            // tag=1: "first increment".
            &ActivationOptions::builder()
                .tag(ActivationTag::new(1))
                .build(),
        )
        .await
        .expect("increment should succeed");
    mc_root
        .increment()
        .expect("increment payload")
        .execute_with_options(
            &gen_client,
            &mc_deployer,
            // tag=2: "second increment" — different from tag=1 to keep the
            // activation id unique.
            &ActivationOptions::builder()
                .tag(ActivationTag::new(2))
                .build(),
        )
        .await
        .expect("increment should succeed");

    // === Stage 2: deploy the cross-contract-install contract. ===
    let cci_push = cross_contract_install::push_contract(cci_account, tokio::fs::read)
        .await
        .expect("push cci payload")
        .execute(&gen_client, &cci_deployer)
        .await
        .expect("push cci should succeed");

    // We pass `mc_contract` as a deploy parameter. Inside its `#[deploy]`,
    // this contract uses the resetter installer API to put a resetter on
    // itself. If the installation succeeds, the deploy itself succeeds.
    let cci_root = cross_contract_install::deploy_contract(cci_account, cci_push, mc_contract)
        .expect("deploy cci payload")
        .execute(&gen_client, &cci_deployer)
        .await
        .expect("deploy cci should succeed — installs resetter on mc");

    // === Stage 3: drive the cross-contract reset path. ===
    //
    // This is what the whole step is selling: the cross-contract-install
    // contract holds a `GvmComponentId` for a resetter that lives on Step
    // 3's entity, and calling its `#[owner] reset()` route fires across
    // entities and clears Step 3's counter. We assert both halves: the
    // pre-reset return value (the resetter returns the value it cleared,
    // which should be 2 — the two increments above), and the post-reset
    // counter as observed directly on Step 3's contract (must be 0).
    assert_eq!(
        cci_root
            .reset()
            .expect("reset payload")
            .execute(&gen_client, &cci_deployer)
            .await
            .expect("reset should succeed"),
        2,
        "reset should return the pre-reset counter value",
    );
    assert_eq!(
        mc_root
            .get_counter(mc_account)
            .expect("get_counter payload")
            .execute(&gen_client)
            .await
            .expect("get_counter should succeed"),
        0,
        "the resetter installed by step 4 should have cleared step 3's counter",
    );

    info!("Step 4: Cross-contract install test passed");
}

// ============================================================================
// Step 5: Custom Errors — typed errors + deploy parameters
// ============================================================================

/// Exercises a bounded counter that returns a strongly-typed error when its
/// configured maximum is reached.
///
/// The contract in `05-custom-errors/` takes a `max: u64` in `#[deploy]`, and
/// the `increment` method returns `Err(CounterMaxError::MaxReached)` once the
/// counter hits that bound.
///
/// Goal of the test: show two things at once — passing parameters to
/// `#[deploy]`, and observing that a contract's strongly-typed error surfaces
/// as a client-side `Result::Err` when a transaction is rejected.
pub async fn step_05_custom_errors(ctx: &TestContext) {
    let deployer = ctx.new_signer();
    let deployer_account = deployer.account();

    ctx.create_accounts(&[deployer_account])
        .await
        .expect("bootstrap should succeed");

    let gen_client = ctx.gen_client().expect("gen client should be created");

    let push_id = custom_errors::push_contract(deployer_account, tokio::fs::read)
        .await
        .expect("push payload should build")
        .execute(&gen_client, &deployer)
        .await
        .expect("push should succeed");

    // Deploy parameters live right after `push_id`. Here `3` is `max`.
    let root_client = custom_errors::deploy_contract(deployer_account, push_id, 3)
        .expect("deploy payload should build")
        .execute(&gen_client, &deployer)
        .await
        .expect("deploy should succeed");

    // The view confirms the deploy parameter is actually in state.
    let max = root_client
        .get_max(deployer_account)
        .expect("get_max payload")
        .execute(&gen_client)
        .await
        .expect("get_max should succeed");
    assert_eq!(max, 3);

    // Three successful increments take us right up to the limit. The four
    // `increment()` calls in this test (three here + one expected failure
    // below) are all identical payloads from the same signer, so each
    // needs its own `ActivationTag` to keep the activation ids distinct
    // and avoid `Duplicate activation` rejections.
    for expected in 1..=3 {
        let counter = root_client
            .increment()
            .expect("increment payload")
            .execute_with_options(
                &gen_client,
                &deployer,
                // tag = 1-based index of the attempt: "first increment",
                // "second increment", "third increment".
                &ActivationOptions::builder()
                    .tag(ActivationTag::new(expected as u32))
                    .build(),
            )
            .await
            .expect("increment should succeed");
        assert_eq!(counter, expected);
    }

    // The fourth must fail with the typed `CounterMaxError::MaxReached`
    // variant. We deliberately don't `.expect` — we want to inspect the
    // `Result` and prove the typed-error path is wired all the way through:
    // a regression in error mapping (e.g. some other failure mode taking the
    // place of `MaxReached`) would still produce *an* error, but would no
    // longer match this variant, so this assertion catches it.
    let result = root_client
        .increment()
        .expect("increment payload")
        .execute_with_options(
            &gen_client,
            &deployer,
            // tag=4: "fourth increment, the one we expect to overflow".
            &ActivationOptions::builder()
                .tag(ActivationTag::new(4))
                .build(),
        )
        .await;
    let sdk_err = result.expect_err("increment past max should return an error");
    let SdkError::ActivationResult(activation_err) = sdk_err else {
        panic!("expected an activation-result error, got: {sdk_err:?}");
    };
    let ActivationResultError::ExecutionFailed { error: gvm_err } = activation_err else {
        panic!("expected execution-failed error, got: {activation_err:?}");
    };
    let typed = gvm_err
        .try_as::<custom_errors::root::errors::CounterMaxError>()
        .expect("expected typed CounterMaxError, got something else");
    assert!(
        matches!(
            typed,
            custom_errors::root::errors::CounterMaxError::MaxReached { .. }
        ),
        "expected MaxReached variant, got: {typed:?}",
    );

    info!("Step 5: Custom errors test passed");
}

// ============================================================================
// Step 6: Async Error Handling — cyclic counter wrapping step 5's max-counter
// ============================================================================

/// Deploys step 5's `custom_errors` counter with a small max, then step 6's
/// `async_error_handling` contract pointing at it, and drives the outer
/// `increment()` enough times to cycle: three successful increments, a fourth
/// that triggers the inner `MaxReached`, and a fifth to confirm the wrapper
/// auto-reset and kept going.
///
/// Goal of the test: show that the cyclic counter handles the typed inner
/// error transparently — the caller just sees a smooth sequence of values
/// climbing up to the max, falling to 0, and climbing again.
pub async fn step_06_async_error_handling(ctx: &TestContext) {
    let inner_deployer = ctx.new_signer();
    let outer_deployer = ctx.new_signer();
    let inner_account = inner_deployer.account();
    let outer_account = outer_deployer.account();

    ctx.create_accounts(&[inner_account, outer_account])
        .await
        .expect("bootstrap should succeed");

    let gen_client = ctx.gen_client().expect("gen client should be created");

    // === Stage 1: deploy step 5's counter with max=3. ===
    let inner_push = custom_errors::push_contract(inner_account, tokio::fs::read)
        .await
        .expect("push inner payload")
        .execute(&gen_client, &inner_deployer)
        .await
        .expect("push inner should succeed");

    let inner_root = custom_errors::deploy_contract(inner_account, inner_push, 3)
        .expect("deploy inner payload")
        .execute(&gen_client, &inner_deployer)
        .await
        .expect("deploy inner should succeed");

    let inner_contract = inner_root.gvm_contract();

    // === Stage 2: deploy step 6's cyclic counter pointing at the inner. ===
    let outer_push = async_error_handling::push_contract(outer_account, tokio::fs::read)
        .await
        .expect("push outer payload")
        .execute(&gen_client, &outer_deployer)
        .await
        .expect("push outer should succeed");

    let outer_root =
        async_error_handling::deploy_contract(outer_account, outer_push, inner_contract)
            .expect("deploy outer payload")
            .execute(&gen_client, &outer_deployer)
            .await
            .expect("deploy outer should succeed — installs resetter on inner");

    // Drive the outer counter through a full cycle: 1, 2, 3, then the fourth
    // call hits `MaxReached` inside the wrapper, which auto-resets and
    // returns 0 to the caller. Each call needs its own `ActivationTag`
    // since they're identical transactions from the same signer.
    let expected_values: [u64; 5] = [1, 2, 3, 0, 1];
    for (i, expected) in expected_values.iter().enumerate() {
        assert_eq!(
            outer_root
                .increment()
                .expect("outer increment payload")
                .execute_with_options(
                    &gen_client,
                    &outer_deployer,
                    // tag = 1-based attempt index so each call's activation id is distinct.
                    &ActivationOptions::builder()
                        .tag(ActivationTag::new((i + 1) as u32))
                        .build(),
                )
                .await
                .expect("outer increment should succeed"),
            *expected,
            "Cyclic counter step {}: expected {expected}",
            i + 1,
        );
    }

    // === Exercise the spawn-callback path. ===
    //
    // `increment_without_waiting()` is the second public route on the outer:
    // it spawns the inner `increment` and returns immediately. Inner state
    // moves only after the spawned activation lands on the leader, so we can
    // observe success/failure by polling the inner counter — not by the
    // outer call's return value. After the loop above the inner counter is
    // at 1, so a single `increment_without_waiting` should eventually push
    // it to 2.
    outer_root
        .increment_without_waiting()
        .expect("outer increment_without_waiting payload")
        .execute_with_options(
            &gen_client,
            &outer_deployer,
            // tag=10 to keep the activation id distinct from the loop above.
            &ActivationOptions::builder()
                .tag(ActivationTag::new(10))
                .build(),
        )
        .await
        .expect("increment_without_waiting should accept the spawn");

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        let observed = inner_root
            .get_counter(inner_account)
            .expect("get_counter payload")
            .execute(&gen_client)
            .await
            .expect("get_counter should succeed");
        if observed == 2 {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "spawned increment_without_waiting never advanced inner counter past 1; \
             last observed value was {observed}",
        );
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }

    info!("Step 6: Async error handling test passed");
}

// ============================================================================
// Step 7: Events & Context — parameterized transactions, events, caller identity
// ============================================================================

/// Deploys an events-emitting counter and exercises it at several parameter
/// values, confirming both the happy path and the post-reset state.
///
/// The contract in `07-events-and-context/` shows off three things at once:
/// - methods with parameters (`increment(amount: u64)`),
/// - events emitted via the auto-generated event types,
/// - `Self::context()` reading the caller's identity inside the contract.
///
/// Goal of the test: drive the method with different amounts and prove the
/// counter accumulates correctly, then verify `reset` returns the old value
/// before clearing it (a small detail that trips up people new to the pattern).
pub async fn step_07_events_and_context(ctx: &TestContext) {
    let deployer = ctx.new_signer();
    let deployer_account = deployer.account();

    ctx.create_accounts(&[deployer_account])
        .await
        .expect("bootstrap should succeed");

    let gen_client = ctx.gen_client().expect("gen client should be created");

    let push_id = events_and_context::push_contract(deployer_account, tokio::fs::read)
        .await
        .expect("push payload should build")
        .execute(&gen_client, &deployer)
        .await
        .expect("push should succeed");

    // Deploy parameter: `max_increment = 100`. Any single `increment` call
    // above that will be rejected by the contract.
    let root_client = events_and_context::deploy_contract(deployer_account, push_id, 100)
        .expect("deploy payload should build")
        .execute(&gen_client, &deployer)
        .await
        .expect("deploy should succeed");

    // Sanity check: counter begins empty.
    assert_eq!(
        root_client
            .get_counter(deployer_account)
            .expect("get_counter payload")
            .execute(&gen_client)
            .await
            .expect("get_counter should succeed"),
        0,
    );

    // Now increment with actual arguments — `5` and `10` below fit under
    // `max_increment=100`, so they're accepted and accumulate.
    assert_eq!(
        root_client
            .increment(5)
            .expect("increment payload")
            .execute(&gen_client, &deployer)
            .await
            .expect("increment should succeed"),
        5,
    );

    assert_eq!(
        root_client
            .increment(10)
            .expect("increment payload")
            .execute(&gen_client, &deployer)
            .await
            .expect("increment should succeed"),
        15,
    );

    // `reset` returns the value it *replaced* (15), not the new value (0).
    // That's a common convention so callers don't lose info on reset.
    assert_eq!(
        root_client
            .reset()
            .expect("reset payload")
            .execute(&gen_client, &deployer)
            .await
            .expect("reset should succeed"),
        15,
        "Reset should return old value",
    );

    // Confirm post-reset state via the view.
    assert_eq!(
        root_client
            .get_counter(deployer_account)
            .expect("get_counter payload")
            .execute(&gen_client)
            .await
            .expect("get_counter should succeed"),
        0,
        "Counter should be 0 after reset",
    );

    info!("Step 7: Events and context test passed");
}

// ============================================================================
// Step 8: Collections & Storage — IndexMap + manual storage
// ============================================================================

/// Drives a scoreboard contract that tracks per-player scores and a global
/// counter of updates, exercising both `IndexMap` struct fields and the
/// manual storage API.
///
/// The contract in `08-collections-and-storage/` keeps the scoreboard as a
/// `IndexMap<String, u64>` (auto-persisted) and writes each score update to a
/// separate storage key via `Storage::save_by_key` (manual, for per-player
/// audit-log patterns).
///
/// Goal of the test: show a multi-user flow (Alice, Bob), test accumulation,
/// removal, and the admin-only nature of `remove_player`.
pub async fn step_08_collections_and_storage(ctx: &TestContext) {
    let deployer = ctx.new_signer();
    let deployer_account = deployer.account();

    ctx.create_accounts(&[deployer_account])
        .await
        .expect("bootstrap should succeed");

    let gen_client = ctx.gen_client().expect("gen client should be created");

    let push_id = collections_and_storage::push_contract(deployer_account, tokio::fs::read)
        .await
        .expect("push payload should build")
        .execute(&gen_client, &deployer)
        .await
        .expect("push should succeed");

    let root_client = collections_and_storage::deploy_contract(deployer_account, push_id)
        .expect("deploy payload should build")
        .execute(&gen_client, &deployer)
        .await
        .expect("deploy should succeed");

    // Empty scoreboard to start.
    assert_eq!(
        root_client
            .get_player_count(deployer_account)
            .expect("get_player_count payload")
            .execute(&gen_client)
            .await
            .expect("get_player_count should succeed"),
        0,
    );

    // Alice's first entry: her running total becomes her first score.
    assert_eq!(
        root_client
            .add_score("Alice".to_owned(), 100)
            .expect("add_score payload")
            .execute(&gen_client, &deployer)
            .await
            .expect("add_score should succeed"),
        100,
    );

    // Adding more for Alice should *accumulate*, not replace. This is the
    // key behaviour to verify for `IndexMap` update semantics.
    assert_eq!(
        root_client
            .add_score("Alice".to_owned(), 50)
            .expect("add_score payload")
            .execute(&gen_client, &deployer)
            .await
            .expect("add_score should succeed"),
        150,
        "Alice's score should accumulate",
    );

    // A second, independent player to exercise the map having >1 entry.
    assert_eq!(
        root_client
            .add_score("Bob".to_owned(), 200)
            .expect("add_score payload")
            .execute(&gen_client, &deployer)
            .await
            .expect("add_score should succeed"),
        200,
    );

    // Two views confirm both storage strategies at once: the IndexMap size
    // and the standalone `total_updates` counter.
    assert_eq!(
        root_client
            .get_player_count(deployer_account)
            .expect("get_player_count payload")
            .execute(&gen_client)
            .await
            .expect("get_player_count should succeed"),
        2,
        "Should have 2 players",
    );

    assert_eq!(
        root_client
            .get_total_updates(deployer_account)
            .expect("get_total_updates payload")
            .execute(&gen_client)
            .await
            .expect("get_total_updates should succeed"),
        3,
        "Should have 3 total updates",
    );

    // `get_score` takes two arguments: the view caller (`account: GvmAccount`),
    // then the contract-level `player` name. Views can take any parameters
    // they need on top of the caller account.
    assert_eq!(
        root_client
            .get_score(deployer_account, "Alice".to_owned())
            .expect("get_score payload")
            .execute(&gen_client)
            .await
            .expect("get_score should succeed"),
        Some(150),
    );

    // `remove_player` is `#[owner]` — only the deployer can call it. It
    // returns the removed value, which makes the test neat: we assert the
    // return and can also re-read the count to confirm the state change.
    assert_eq!(
        root_client
            .remove_player("Alice".to_owned())
            .expect("remove_player payload")
            .execute(&gen_client, &deployer)
            .await
            .expect("remove_player should succeed"),
        Some(150),
    );

    assert_eq!(
        root_client
            .get_player_count(deployer_account)
            .expect("get_player_count payload")
            .execute(&gen_client)
            .await
            .expect("get_player_count should succeed"),
        1,
        "Should have 1 player after removal",
    );

    info!("Step 8: Collections and storage test passed");
}

// ============================================================================
// Step 9: Entity Creation & Callbacks — create entities from inside a contract
// ============================================================================

/// Runs a contract that creates a brand-new on-chain entity, installs a
/// worker component on it, and then fires an async ping that completes via
/// a callback.
///
/// The contract in `09-entity-creation-and-callbacks/` shows the
/// create-entity + install-on-new-entity + callback trio all in one place —
/// the building block for factory-style contracts (DEX pools, token
/// factories, per-user inboxes, …).
///
/// Goal of the test: walk the whole flow end-to-end so a reader can see how
/// to drive it from a client. We assert that stats move from `(0, 0)` to
/// `(1, 1)` between creation and installation and that the async ping fires
/// without error.
pub async fn step_09_entity_creation_and_callbacks(ctx: &TestContext) {
    let deployer = ctx.new_signer();
    let deployer_account = deployer.account();

    ctx.create_accounts(&[deployer_account])
        .await
        .expect("bootstrap should succeed");

    let gen_client = ctx.gen_client().expect("gen client should be created");

    let push_id = entity_creation_and_callbacks::push_contract(deployer_account, tokio::fs::read)
        .await
        .expect("push payload should build")
        .execute(&gen_client, &deployer)
        .await
        .expect("push should succeed");

    let root_client = entity_creation_and_callbacks::deploy_contract(deployer_account, push_id)
        .expect("deploy payload should build")
        .execute(&gen_client, &deployer)
        .await
        .expect("deploy should succeed");

    // Stats is a tuple `(created_entities, installed_workers)`. Both start
    // at zero — nothing has happened yet.
    assert_eq!(
        root_client
            .get_stats(deployer_account)
            .expect("get_stats payload")
            .execute(&gen_client)
            .await
            .expect("get_stats should succeed"),
        (0, 0),
        "Should start with 0 entities and 0 workers",
    );

    // `create_entity` is a transaction that returns an `EntityId`. Under the
    // hood the contract itself is the owner of the new entity — the client
    // never signs for it directly.
    let new_entity = root_client
        .create_entity()
        .expect("create_entity payload")
        .execute(&gen_client, &deployer)
        .await
        .expect("create_entity should succeed");

    // Install a worker component on the new entity and capture its id. Real
    // applications would store this id to address the worker later.
    let worker_id = root_client
        .install_worker(new_entity)
        .expect("install_worker payload")
        .execute(&gen_client, &deployer)
        .await
        .expect("install_worker should succeed");

    // Stats should now reflect both operations.
    assert_eq!(
        root_client
            .get_stats(deployer_account)
            .expect("get_stats payload")
            .execute(&gen_client)
            .await
            .expect("get_stats should succeed"),
        (1, 1),
        "Should have 1 entity and 1 worker",
    );

    // Fire-and-forget ping. The contract issues an async call that resolves
    // via an `on_success` callback internally. The activation accepting the
    // submission only proves the *outer* call landed — the spawned ping +
    // callback may still fail later on the leader. To confirm the spawned
    // path actually reaches the worker and bumps its `ping_count`, we poll
    // the worker's `get_ping_count` view directly.
    root_client
        .ping_worker_async(worker_id)
        .expect("ping_worker_async payload")
        .execute(&gen_client, &deployer)
        .await
        .expect("ping_worker_async should accept the spawn");

    let worker_client = entity_creation_and_callbacks::worker::Worker::at(worker_id);
    let worker_account: GvmAccount = (*worker_id.component_entity_id()).into();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        let observed = worker_client
            .get_ping_count(worker_account)
            .expect("get_ping_count payload")
            .execute(&gen_client)
            .await
            .expect("get_ping_count should succeed");
        if observed >= 1 {
            assert_eq!(observed, 1, "exactly one ping was fired");
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "spawned ping_worker_async never advanced worker.ping_count past 0; \
             on_success callback never fired",
        );
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }

    info!("Step 9: Entity creation and callbacks test passed");
}

// ============================================================================
// Step 10: Fungible Token Integration — calling another live contract
// ============================================================================

/// Deploys the genesis fungible token contract and a treasury contract that
/// installs its own holder on the FT and remembers the reference.
///
/// The contract in `10-fungible-token-integration/` is the first that calls
/// into a foreign contract (the FT). Its `#[deploy]` receives a
/// `GvmContract` pointing at an already-deployed FT and uses it to
/// pre-install a holder component on itself.
///
/// Goal of the test: prove the two-contract setup actually wires up — the
/// treasury stores a valid holder id and the FT contract ref it was built
/// against.
pub async fn step_10_fungible_token_integration(ctx: &TestContext) {
    // Two entities: one deploys the FT contract itself, the other deploys
    // the treasury on top of that FT. Splitting them models the real world
    // where the FT is deployed by a different actor than the consumers.
    let ft_deployer = ctx.new_signer();
    let treasury_deployer = ctx.new_signer();
    let ft_account = ft_deployer.account();
    let treasury_account = treasury_deployer.account();

    ctx.create_accounts(&[ft_account, treasury_account])
        .await
        .expect("bootstrap should succeed");

    let gen_client = ctx.gen_client().expect("gen client should be created");

    // === Stage 1: deploy the fungible token contract. ===
    let ft_push = fungible_token::push_contract(ft_account, tokio::fs::read)
        .await
        .expect("push ft payload")
        .execute(&gen_client, &ft_deployer)
        .await
        .expect("push ft should succeed");

    // The FT's `#[deploy]` takes a long parameter list — name, symbol,
    // decimals, URIs, max supply, creation metadata. We give it a 9-decimal
    // token with a large supply cap; none of these values is asserted
    // against later, they're just enough to make the deploy valid.
    let ft_root = fungible_token::deploy_contract(
        ft_account,
        ft_push,
        "Test Token".to_owned(),
        "TST".to_owned(),
        fungible_token::root::Decimals(9),
        fungible_token::root::Uris {
            icon_uri: None,
            website_uri: None,
        },
        Some(AmountInSubunits::new(1_000_000_000_000_000_000)),
        None,
    )
    .expect("deploy ft payload")
    .execute(&gen_client, &ft_deployer)
    .await
    .expect("deploy ft should succeed");

    // Grab the FT's contract reference so we can pass it into the treasury.
    let ft_contract = ft_root.gvm_contract();

    // === Stage 2: deploy the treasury on top of the FT. ===
    let treasury_push =
        fungible_token_integration::push_contract(treasury_account, tokio::fs::read)
            .await
            .expect("push treasury payload")
            .execute(&gen_client, &treasury_deployer)
            .await
            .expect("push treasury should succeed");

    // Treasury's `#[deploy]` takes the FT's contract ref. Inside that deploy
    // the treasury installs a holder of the FT on itself. If anything goes
    // wrong in that chain, this call will fail.
    let treasury_root =
        fungible_token_integration::deploy_contract(treasury_account, treasury_push, ft_contract)
            .expect("deploy treasury payload")
            .execute(&gen_client, &treasury_deployer)
            .await
            .expect("deploy treasury should succeed — installs FT holder");

    // Read back the holder id the treasury stored during deploy. We don't
    // assert a specific value (it's generated), but we log it so a failing
    // run has something useful in the output.
    let holder_id = treasury_root
        .get_holder_id(treasury_account)
        .expect("get_holder_id payload")
        .execute(&gen_client)
        .await
        .expect("get_holder_id should succeed");
    info!("Treasury FT holder ID: {holder_id:?}");

    // The FT contract ref, on the other hand, *is* deterministic — we gave
    // it to deploy, and reading it back should yield the same value.
    let stored_ft = treasury_root
        .get_ft_contract(treasury_account)
        .expect("get_ft_contract payload")
        .execute(&gen_client)
        .await
        .expect("get_ft_contract should succeed");
    assert_eq!(
        stored_ft, ft_contract,
        "Treasury should store the FT contract ref"
    );

    info!("Step 10: Fungible token integration test passed");
}

// ============================================================================
// Step 11: Default Routes — a proxy that forwards calls to another contract
// ============================================================================

/// Drives a proxy contract that routes incoming calls to step 5's
/// `custom_errors` counter on a different entity.
///
/// The contract in `11-default-routes/` shows how one contract can make
/// itself stand in for another — callers see the proxy's address but their
/// transactions land on the real target. That is the basic building block
/// for upgradability, ACLs, telemetry shims, etc.
///
/// Goal of the test: exercise the proxy's passthrough path end-to-end and
/// confirm the proxy's own metadata (call count) is bookkeeping on top of
/// the forwarded call.
pub async fn step_11_default_routes(ctx: &TestContext) {
    // Two entities again — one for the counter being proxied, one for the
    // proxy itself.
    let counter_deployer = ctx.new_signer();
    let proxy_deployer = ctx.new_signer();
    let counter_account = counter_deployer.account();
    let proxy_account = proxy_deployer.account();

    ctx.create_accounts(&[counter_account, proxy_account])
        .await
        .expect("bootstrap should succeed");

    let gen_client = ctx.gen_client().expect("gen client should be created");

    // === Stage 1: deploy the target counter (reusing step 5's contract). ===
    let counter_push = custom_errors::push_contract(counter_account, tokio::fs::read)
        .await
        .expect("push counter payload")
        .execute(&gen_client, &counter_deployer)
        .await
        .expect("push counter should succeed");

    // `max=100` so we have lots of room to increment without tripping the
    // `MaxReached` error from step 5.
    let counter_root = custom_errors::deploy_contract(counter_account, counter_push, 100)
        .expect("deploy counter payload")
        .execute(&gen_client, &counter_deployer)
        .await
        .expect("deploy counter should succeed");

    let counter_contract = counter_root.gvm_contract();

    // === Stage 2: deploy the proxy, pointing at the counter. ===
    let proxy_push = default_routes::push_contract(proxy_account, tokio::fs::read)
        .await
        .expect("push proxy payload")
        .execute(&gen_client, &proxy_deployer)
        .await
        .expect("push proxy should succeed");

    let proxy_root = default_routes::deploy_contract(proxy_account, proxy_push, counter_contract)
        .expect("deploy proxy payload")
        .execute(&gen_client, &proxy_deployer)
        .await
        .expect("deploy proxy should succeed");

    // Calling `proxy_increment` goes to the proxy's entity; the proxy
    // records the call and forwards to the underlying counter, which returns
    // the post-increment value (1).
    assert_eq!(
        proxy_root
            .proxy_increment()
            .expect("proxy_increment payload")
            .execute(&gen_client, &proxy_deployer)
            .await
            .expect("proxy_increment should succeed"),
        1,
    );

    // Reading *through the proxy* should show the same value — if routing
    // is broken we'd see `0` (or an error), not `1`. `get_target_counter`
    // is a `#[public]` transaction (not a view) because it does an async
    // cross-contract read, so we pass a signer.
    assert_eq!(
        proxy_root
            .get_target_counter()
            .expect("get_target_counter payload")
            .execute(&gen_client, &proxy_deployer)
            .await
            .expect("get_target_counter should succeed"),
        1,
    );

    // And the proxy's own tally should have recorded exactly one call.
    let proxy_calls = proxy_root
        .get_proxy_calls(proxy_account)
        .expect("get_proxy_calls payload")
        .execute(&gen_client)
        .await
        .expect("get_proxy_calls should succeed");
    assert_eq!(proxy_calls, 1);

    info!("Step 11: Default routes test passed");
}

// ============================================================================
// Step 12: Delegated Access — granting owner authority to another component
// ============================================================================

/// Deposits into a vault and installs a manager component that exposes the
/// delegated-owner withdraw paths.
///
/// The contract in `12-delegated-access/` pairs a vault (`deposit`, `withdraw`
/// — both `#[owner]`) with a manager whose `managed_withdraw` /
/// `managed_withdraw_explicit` methods try to call the vault's `withdraw` with
/// a delegated-owner grant attached. When the *caller* of the manager method
/// is itself a component that already has Owner authority on the vault, the
/// runtime accepts the grant and the underlying `#[owner]` check passes.
///
/// What this test verifies and what it does NOT:
///
/// - **Verified end-to-end:** the full deploy + install lifecycle for the
///   delegated-access surface — the contract code with `#[owner]` + grant
///   builders compiles, the manager component installs onto the vault's
///   entity, and the entity-owner `deposit` / `withdraw` paths still work.
/// - **NOT exercised here:** the signer-driven `managed_withdraw` round-trip.
///   Delegation requires the *calling component* to already hold authority
///   it can delegate forward; a raw signer is not a component, so the
///   deployer signing into `manager.managed_withdraw(...)` cannot delegate
///   their entity-owner rights and the runtime returns `AccessDenied`. The
///   canonical worker-to-worker delegation shape is covered by
///   `test-contracts/delegated-access-test/` in the gvm-integration-tests
///   harness; this workshop step is the API/install demo, not the full
///   delegated round-trip.
pub async fn step_12_delegated_access(ctx: &TestContext) {
    // Delegated access in Gen works when the caller already has authority
    // that can be delegated. The manager is installed on the SAME entity as
    // the vault: the entity owner (`deployer`) therefore has Owner rights
    // on both components, and when the deployer calls into the manager, the
    // manager can in turn call vault's `#[owner]` methods with a delegated
    // grant that the runtime accepts.
    //
    // (Cross-entity delegation is a separate, more advanced pattern — see
    // the Gen docs — and is deliberately out of scope for this step.)
    let deployer = ctx.new_signer();
    let deployer_account = deployer.account();

    ctx.create_accounts(&[deployer_account])
        .await
        .expect("bootstrap should succeed");

    let gen_client = ctx.gen_client().expect("gen client should be created");

    // === Stage 1: deploy the vault. ===
    let push_id = delegated_access::push_contract(deployer_account, tokio::fs::read)
        .await
        .expect("push payload should build")
        .execute(&gen_client, &deployer)
        .await
        .expect("push should succeed");

    let vault_root = delegated_access::deploy_contract(deployer_account, push_id)
        .expect("deploy payload should build")
        .execute(&gen_client, &deployer)
        .await
        .expect("deploy should succeed");

    let vault_contract = vault_root.gvm_contract();

    // Seed the vault. `deposit` is `#[owner]` — this succeeds because the
    // signer is `deployer`, which IS the vault's owner.
    assert_eq!(
        vault_root
            .deposit(1000)
            .expect("deposit payload")
            .execute(&gen_client, &deployer)
            .await
            .expect("deposit should succeed"),
        1000,
    );

    // === Stage 2: install the manager on the SAME entity as the vault. ===
    //
    // The `managed_withdraw` / `managed_withdraw_explicit` methods on the
    // manager try to call the vault's `#[owner]` withdraw with a delegated
    // grant. That flow works only when the *caller* of the manager method
    // already has authority it can delegate — in Gen, that means the
    // calling component itself must have Owner on the vault. A signer is
    // not a component, so `deployer` calling `managed_withdraw` can't
    // delegate their entity-owner authority to the manager, and the
    // runtime rejects the forwarded call with `AccessDenied`. Exercising
    // the full delegated-owner roundtrip requires a longer worker-to-worker
    // chain (see `test-contracts/delegated-access-test/` for the canonical
    // shape). For this workshop step we install the manager to prove the
    // API surface compiles and deploys; the full delegated round-trip is
    // covered separately.
    let _manager_client = delegated_access::install_manager(deployer_account, vault_contract)
        .expect("install manager payload")
        .execute(&gen_client, &deployer)
        .await
        .expect("manager install should succeed");

    // Deposit still works via the direct entity-owner path.
    assert_eq!(
        vault_root
            .deposit(500)
            .expect("deposit payload")
            .execute(&gen_client, &deployer)
            .await
            .expect("second deposit should succeed"),
        1500,
        "Balance should accumulate across deposits",
    );

    // Read back via the vault itself to confirm state.
    assert_eq!(
        vault_root
            .get_balance(deployer_account)
            .expect("get_balance payload")
            .execute(&gen_client)
            .await
            .expect("get_balance should succeed"),
        1500,
    );

    info!("Step 12: Delegated access test passed");
}
