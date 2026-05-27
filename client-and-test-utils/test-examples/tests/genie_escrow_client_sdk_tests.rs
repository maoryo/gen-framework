//! Escrow client-sdk example running against a validator managed by `gen-cli`.

use client_sdk::types::AmountInSubunits;
use client_sdk_macros::generate_contract_client;
use gen_test_tools::{ValidatorMode, create_test_context};
use tracing::info;

#[generate_contract_client(
    "../../contract-libs/genesis-framework/fungible-token/artifacts/fungible_token_modules.json"
)]
pub mod fungible_token {}

#[generate_contract_client(
    "../../contract-libs/test-contracts/escrow/artifacts/escrow_modules.json"
)]
pub mod escrow {}

#[tokio::test]
#[ignore = "Requires a running validator and compiled contracts. Remove this #[ignore] once both are set up locally, or run with: cargo test -p gen-framework-test-examples --ignored"]
async fn install_local_escrow_with_validator_cli() {
    info!("Running escrow client-sdk example against a validator");

    let ctx = create_test_context(ValidatorMode::from_env()).await;

    let token_deployer_signer = ctx.new_signer();
    let escrow_root_deployer_signer = ctx.new_signer();
    let escrow_installer_signer = ctx.new_signer();
    let token_deployer_entity = token_deployer_signer.entity_id();
    let escrow_root_deployer_entity = escrow_root_deployer_signer.entity_id();
    let escrow_installer_entity = escrow_installer_signer.entity_id();

    ctx.create_accounts(&[
        token_deployer_signer.account(),
        escrow_root_deployer_signer.account(),
        escrow_installer_signer.account(),
    ])
    .await
    .expect("bootstrap should succeed");

    let gen_client = ctx
        .gen_client()
        .expect("gen client creation should succeed");

    let ft_push_id = fungible_token::push_contract(token_deployer_entity.into(), tokio::fs::read)
        .await
        .expect("build fungible token push payload")
        .execute(&gen_client, &token_deployer_signer)
        .await
        .expect("fungible token push should succeed");
    let ft_root = fungible_token::deploy_contract(
        token_deployer_entity.into(),
        ft_push_id,
        "Gen Token".to_owned(),
        "GEN".to_owned(),
        fungible_token::root::Decimals(9),
        fungible_token::root::Uris {
            icon_uri: Some("https://gen.com/icon.png".to_owned()),
            website_uri: Some("https://gen.com".to_owned()),
        },
        Some(AmountInSubunits::new(1_000_000_000_000_000_000)),
        None,
    )
    .expect("build fungible token deploy payload")
    .execute(&gen_client, &token_deployer_signer)
    .await
    .expect("fungible token deploy should succeed");
    let holder_contract = ft_root.gvm_contract();

    let escrow_push_id = escrow::push_contract(escrow_root_deployer_entity.into(), tokio::fs::read)
        .await
        .expect("build escrow push payload")
        .execute(&gen_client, &escrow_root_deployer_signer)
        .await
        .expect("escrow push should succeed");
    let escrow_root = escrow::deploy_contract(
        escrow_root_deployer_entity.into(),
        escrow_push_id,
        holder_contract,
    )
    .expect("build escrow deploy payload")
    .execute(&gen_client, &escrow_root_deployer_signer)
    .await
    .expect("escrow deploy should succeed");
    let escrow_contract = escrow_root.gvm_contract();

    let escrow_client =
        escrow::install_local_escrow(escrow_installer_entity.into(), escrow_contract)
            .expect("build escrow install payload")
            .execute(&gen_client, &escrow_installer_signer)
            .await
            .expect("escrow install should succeed");

    let balance = escrow_client
        .escrow_balance(escrow_installer_entity.into())
        .expect("build escrow balance payload")
        .execute(&gen_client)
        .await
        .expect("escrow balance view should succeed");
    assert_eq!(
        balance,
        AmountInSubunits::new(0),
        "Freshly installed escrow should start with zero balance"
    );

    let reported_holder_system = escrow_client
        .my_holders_system(escrow_installer_entity.into())
        .expect("build my_holders_system payload")
        .execute(&gen_client)
        .await
        .expect("my_holders_system view should succeed");
    assert_eq!(
        reported_holder_system, holder_contract,
        "Escrow should reference the fungible token system it was initialized with"
    );
}
