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
#[ignore]
async fn install_local_escrow_with_validator_cli() {
    info!("Running escrow client-sdk example against a validator");

    let ctx = create_test_context(ValidatorMode::from_env()).await;

    let token_deployer_entity = ctx.new_entity();
    let escrow_root_deployer_entity = ctx.new_entity();
    let escrow_installer_entity = ctx.new_entity();

    ctx.bootstrap_entities(&[
        token_deployer_entity,
        escrow_root_deployer_entity,
        escrow_installer_entity,
    ])
    .await
    .expect("bootstrap should succeed");

    let token_deployer_client = ctx.sdk_client(token_deployer_entity);
    let escrow_root_deployer_client = ctx.sdk_client(escrow_root_deployer_entity);
    let escrow_installer_client = ctx.sdk_client(escrow_installer_entity);

    let ft_push_id = fungible_token::push_contract(
        token_deployer_entity,
        &token_deployer_client,
        tokio::fs::read,
    )
    .await
    .expect("fungible token push should succeed");
    let ft_deployed = fungible_token::deploy_contract(
        token_deployer_entity,
        &token_deployer_client,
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
    .await
    .expect("fungible token deploy should succeed");
    let holder_root_component = *ft_deployed.component().contract().component_id();
    let holder_contract = ft_deployed.component().gvm_contract();

    let escrow_push_id = escrow::push_contract(
        escrow_root_deployer_entity,
        &escrow_root_deployer_client,
        tokio::fs::read,
    )
    .await
    .expect("escrow push should succeed");
    let holder_root_ref: escrow::fungible_token::GenToken =
        holder_root_component.try_into().expect("valid root");
    let escrow_deployed = escrow::deploy_contract(
        escrow_root_deployer_entity,
        &escrow_root_deployer_client,
        escrow_push_id,
        holder_root_ref,
    )
    .await
    .expect("escrow deploy should succeed");
    let escrow_contract = escrow_deployed.component().gvm_contract();

    let escrow_client = escrow::install_local_escrow(
        escrow_installer_entity,
        &escrow_installer_client,
        escrow_contract,
    )
    .await
    .expect("escrow install should succeed")
    .into_component();

    let balance = escrow_client
        .escrow_balance()
        .await
        .expect("escrow balance view should succeed");
    assert_eq!(
        balance,
        AmountInSubunits::new(0),
        "Freshly installed escrow should start with zero balance"
    );

    let reported_holder_system = escrow_client
        .my_holders_system()
        .await
        .expect("my_holders_system view should succeed");
    assert_eq!(
        reported_holder_system, holder_contract,
        "Escrow should reference the fungible token system it was initialized with"
    );
}
