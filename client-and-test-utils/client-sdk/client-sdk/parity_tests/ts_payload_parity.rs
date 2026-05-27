use std::collections::BTreeMap;

use client_sdk::account::component_id_from_new_component_entity_id;
use client_sdk::contract_clients::genesis::fungible_token::{holder as ft_holder, self_refs};
use client_sdk::faucet::build_create_account_payload;
use client_sdk::payload::PushPayload;
use client_sdk::transfer::{TransferOptions, holder_account_alias};
use ecalls::types::NewComponent;
use gen_contract_metadata::abi::abi_v1::GasLimit;
use gen_contract_metadata::access_modifiers::AccessModifier;
use gen_contract_metadata::entry_point_configuration::{EntryPointConfiguration, GasConfiguration};
use gen_reserved_entities::{faucet, fungible_token};
use gen_riscv_artifact::RiscvCodeArtifact;
use gen_types::AmountInSubunits;
use serde::Serialize;
use vm_primitives::EntityId;
use vm_primitives::gvm::{
    ComponentOwner, ComponentTypeIndex, ContractVersion, DefaultGvmOrigin, GvmAccount,
    GvmComponentCodeId, GvmComponentId, GvmContract, GvmContractCodeId, GvmPushIndex,
};

#[derive(Serialize)]
struct PayloadParityPayload {
    component_id: String,
    function: String,
    args_hex: String,
}

#[derive(Serialize)]
struct PushPayloadParity {
    pusher_entity_id_hex: String,
    artifacts: Vec<PushPayloadArtifact>,
    payload: PayloadParityPayload,
    expected_artifact_count: usize,
    result_component_code_ids_hex: String,
    expected_component_code_ids: Vec<String>,
    expected_contract_code_id: String,
}

#[derive(Serialize)]
struct PushPayloadArtifact {
    name: String,
    elf_hex: String,
    abi: PayloadParityAbiContract,
}

#[derive(Clone, Serialize)]
struct PayloadParityAbiContract {
    contract_name: String,
    methods: Vec<PayloadParityAbiMethod>,
}

#[derive(Clone, Serialize)]
struct PayloadParityAbiMethod {
    name: String,
    access_modifier: String,
    is_async: bool,
    min_gas: Option<String>,
    max_gas: Option<String>,
}

#[derive(Serialize)]
struct DeployPayloadParity {
    account: String,
    contract_code_id: String,
    deploy_input_hex: String,
    payload: PayloadParityPayload,
    new_component_hex: String,
    expected_root: String,
    expected_component_id: String,
}

#[derive(Serialize)]
struct InstallPayloadParity {
    account: String,
    root: String,
    component_type_index: u32,
    install_input_hex: String,
    payload: PayloadParityPayload,
    new_component_hex: String,
    expected_component_id: String,
}

#[derive(Serialize)]
struct CreateAccountPayloadParity {
    target_account: String,
    payload: PayloadParityPayload,
}

#[derive(Serialize)]
struct ActivationCallPayloadParity {
    component_id: String,
    function: String,
    args_hex: String,
    payload: PayloadParityPayload,
}

#[derive(Serialize)]
struct FaucetTransferPayloadParity {
    recipient_account: String,
    amount: String,
    with_confirmation: bool,
    tag: u32,
    payload: PayloadParityPayload,
}

#[derive(Serialize)]
struct GenesisPayloadParity {
    faucet_entity_id: String,
    genesis_ft_entity_id: String,
    genesis_ft_contract: String,
    genesis_ft_code_id: String,
    faucet_ft_holder_component_id: String,
}

#[derive(Serialize)]
struct TsPayloadParitySnapshot {
    genesis: GenesisPayloadParity,
    push: PushPayloadParity,
    deploy: DeployPayloadParity,
    install: InstallPayloadParity,
    activation_call: ActivationCallPayloadParity,
    create_account: CreateAccountPayloadParity,
    faucet_transfer: FaucetTransferPayloadParity,
    faucet_transfer_with_confirmation: FaucetTransferPayloadParity,
}

struct SyntheticArtifactSpec {
    name: &'static str,
    elf_bytes: Vec<u8>,
    abi: PayloadParityAbiContract,
}

fn synthetic_push_artifact_specs() -> Vec<SyntheticArtifactSpec> {
    vec![
        SyntheticArtifactSpec {
            name: "root_counter",
            elf_bytes: vec![0x7f, b'E', b'L', b'F', 0x01, 0x23, 0x45, 0x67, 0x89],
            abi: PayloadParityAbiContract {
                contract_name: "root_counter".to_string(),
                methods: vec![PayloadParityAbiMethod {
                    name: "increment".to_string(),
                    access_modifier: "public".to_string(),
                    is_async: false,
                    min_gas: Some("5".to_string()),
                    max_gas: Some("50".to_string()),
                }],
            },
        },
        SyntheticArtifactSpec {
            name: "root_counter_worker",
            elf_bytes: vec![0x7f, b'E', b'L', b'F', 0x10, 0x20, 0x30, 0x40],
            abi: PayloadParityAbiContract {
                contract_name: "root_counter_worker".to_string(),
                methods: vec![PayloadParityAbiMethod {
                    name: "snapshot".to_string(),
                    access_modifier: "view".to_string(),
                    is_async: false,
                    min_gas: None,
                    max_gas: Some("25".to_string()),
                }],
            },
        },
    ]
}

fn access_modifier_from_str(value: &str) -> AccessModifier {
    match value {
        "public" => AccessModifier::Public,
        "view" => AccessModifier::View,
        "owner" => AccessModifier::Owner,
        "private" => AccessModifier::Private,
        "runtime_only" => AccessModifier::RuntimeOnly,
        other => panic!("unsupported access modifier in synthetic artifact spec: {other}"),
    }
}

fn parse_optional_gas_limit(value: &Option<String>) -> Option<GasLimit> {
    value
        .as_ref()
        .map(|gas| GasLimit::new(gas.parse().expect("valid synthetic gas limit")))
}

fn entry_point_from_method(method: &PayloadParityAbiMethod) -> EntryPointConfiguration {
    let gas_config = GasConfiguration::new(
        parse_optional_gas_limit(&method.min_gas),
        parse_optional_gas_limit(&method.max_gas),
    );

    EntryPointConfiguration::builder()
        .access_modifier(access_modifier_from_str(&method.access_modifier))
        .gas_config(gas_config)
        .is_async(method.is_async)
        .build()
}

fn entry_points_from_abi(
    abi: &PayloadParityAbiContract,
) -> BTreeMap<String, EntryPointConfiguration> {
    abi.methods
        .iter()
        .map(|method| (method.name.clone(), entry_point_from_method(method)))
        .collect()
}

fn synthetic_push_artifact_from_spec(spec: &SyntheticArtifactSpec) -> RiscvCodeArtifact {
    let mut artifact = RiscvCodeArtifact::from_bytes(
        spec.name.to_string(),
        spec.elf_bytes.clone(),
        entry_points_from_abi(&spec.abi),
    )
    .expect("synthetic artifact should encode");
    artifact
        .populate_digest()
        .expect("synthetic artifact digest should populate");
    artifact
}

fn synthetic_push_artifacts() -> Vec<RiscvCodeArtifact> {
    synthetic_push_artifact_specs()
        .iter()
        .map(synthetic_push_artifact_from_spec)
        .collect()
}

fn synthetic_push_payload_artifacts() -> Vec<PushPayloadArtifact> {
    synthetic_push_artifact_specs()
        .into_iter()
        .map(|spec| PushPayloadArtifact {
            name: spec.name.to_string(),
            elf_hex: hex::encode(spec.elf_bytes),
            abi: spec.abi,
        })
        .collect()
}

fn payload_parity_payload(
    payload: &client_sdk::payload::ActivationPayload,
) -> PayloadParityPayload {
    PayloadParityPayload {
        component_id: payload.component().to_string(),
        function: payload.func().to_owned(),
        args_hex: hex::encode(payload.args_bytes()),
    }
}

fn sample_new_component(
    new_component_index: u32,
    install_result: Vec<u8>,
    component_code_id: GvmComponentCodeId,
) -> NewComponent {
    NewComponent::builder()
        .new_component_index(new_component_index.into())
        .owner(ComponentOwner::Canonical)
        .install_result(install_result.into())
        .component_code_id(component_code_id)
        .build()
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let push_entity_id = EntityId::from_str_id("ts-sdk-pusher");
    let artifacts = synthetic_push_artifacts();
    let push_payload = PushPayload::from_code_artifacts(push_entity_id, artifacts.clone())?;
    let expected_push_index = GvmPushIndex::new(7);
    let expected_component_code_ids = (0..artifacts.len())
        .map(|component_type_index| {
            GvmComponentCodeId::new(
                push_entity_id,
                expected_push_index,
                ComponentTypeIndex::new(component_type_index as u32),
            )
        })
        .collect::<Vec<_>>();

    let deploy_entity_id = EntityId::from_str_id("ts-sdk-deployer");
    let deploy_account = GvmAccount::from(deploy_entity_id);
    let deploy_contract_code_id = GvmContractCodeId::new(push_entity_id, GvmPushIndex::new(3));
    let deploy_input = vec![0xde, 0xad, 0xbe, 0xef, 0x01];
    let deploy_args = borsh::to_vec(&(
        deploy_contract_code_id,
        None::<DefaultGvmOrigin>,
        deploy_input.clone(),
        ContractVersion::LATEST,
    ))?;
    let deploy_payload = client_sdk::payload::ActivationPayload::builder()
        .component_id(GvmComponentId::account_for(deploy_entity_id))
        .function("deploy")
        .args_bytes(deploy_args)
        .build();
    let deploy_new_component = sample_new_component(
        9,
        vec![0xaa, 0xbb, 0xcc],
        GvmComponentCodeId::new(
            push_entity_id,
            GvmPushIndex::new(3),
            ComponentTypeIndex::new(0),
        ),
    );
    let expected_root =
        GvmContract::new(deploy_entity_id, deploy_new_component.new_component_index);
    let expected_deploy_component_id = component_id_from_new_component_entity_id(
        deploy_entity_id,
        expected_root,
        &deploy_new_component,
    );

    let install_account = GvmAccount::from(EntityId::from_str_id("ts-sdk-install"));
    let install_root = GvmContract::new(push_entity_id, 4u32.into());
    let install_component_type_index = 2u32;
    let install_input = vec![0x10, 0x20, 0x30];
    let install_args = borsh::to_vec(&(
        install_root,
        ComponentTypeIndex::new(install_component_type_index),
        None::<DefaultGvmOrigin>,
        install_input.clone(),
    ))?;
    let install_payload = client_sdk::payload::ActivationPayload::builder()
        .component_id(GvmComponentId::account_for(install_account.entity_id()))
        .function("install")
        .args_bytes(install_args)
        .build();
    let install_new_component = sample_new_component(
        11,
        vec![0x44, 0x55],
        GvmComponentCodeId::new(
            push_entity_id,
            GvmPushIndex::new(3),
            ComponentTypeIndex::new(install_component_type_index),
        ),
    );
    let expected_install_component_id = component_id_from_new_component_entity_id(
        install_account.entity_id(),
        install_root,
        &install_new_component,
    );

    let target_account = GvmAccount::from(EntityId::from_str_id("ts-sdk-target"));
    let activation_call_component_id =
        GvmComponentId::account_for(EntityId::from_str_id("ts-sdk-mint-target"));
    let activation_call_function = "mint".to_string();
    let activation_call_args = vec![0xca, 0xfe, 0xba, 0xbe, 0x01];
    let activation_call_payload = client_sdk::payload::ActivationPayload::builder()
        .component_id(activation_call_component_id)
        .function(activation_call_function.clone())
        .args_bytes(activation_call_args.clone())
        .build();
    let create_account_payload = build_create_account_payload(target_account)?;

    let faucet_amount = AmountInSubunits::new(123);
    let transfer_options = TransferOptions::builder().build();
    let sender_alias = holder_account_alias(faucet::entity_id(), transfer_options.token_contract());
    let recipient_alias = holder_account_alias(
        target_account.entity_id(),
        transfer_options.token_contract(),
    );
    let holder = ft_holder::Holder::at(sender_alias);
    let destination = self_refs::Holder::new(recipient_alias);
    let faucet_transfer_payload = holder
        .transfer(faucet_amount, destination)?
        .into_activation();
    let faucet_transfer_with_confirmation_payload = holder
        .transfer_with_confirmation(faucet_amount, destination)?
        .into_activation();

    let snapshot = TsPayloadParitySnapshot {
        genesis: GenesisPayloadParity {
            faucet_entity_id: faucet::entity_id().to_string(),
            genesis_ft_entity_id: fungible_token::entity_id().to_string(),
            genesis_ft_contract: fungible_token::contract().to_string(),
            genesis_ft_code_id: fungible_token::code_id().to_string(),
            faucet_ft_holder_component_id: faucet::ft_holder_account().to_string(),
        },
        push: PushPayloadParity {
            pusher_entity_id_hex: push_entity_id.to_string(),
            artifacts: synthetic_push_payload_artifacts(),
            payload: payload_parity_payload(push_payload.activation()),
            expected_artifact_count: artifacts.len(),
            result_component_code_ids_hex: hex::encode(borsh::to_vec(
                &expected_component_code_ids,
            )?),
            expected_component_code_ids: expected_component_code_ids
                .iter()
                .map(ToString::to_string)
                .collect(),
            expected_contract_code_id: GvmContractCodeId::new(push_entity_id, expected_push_index)
                .to_string(),
        },
        deploy: DeployPayloadParity {
            account: deploy_account.to_string(),
            contract_code_id: deploy_contract_code_id.to_string(),
            deploy_input_hex: hex::encode(deploy_input),
            payload: payload_parity_payload(&deploy_payload),
            new_component_hex: hex::encode(borsh::to_vec(&deploy_new_component)?),
            expected_root: expected_root.to_string(),
            expected_component_id: expected_deploy_component_id.to_string(),
        },
        install: InstallPayloadParity {
            account: install_account.to_string(),
            root: install_root.to_string(),
            component_type_index: install_component_type_index,
            install_input_hex: hex::encode(install_input),
            payload: payload_parity_payload(&install_payload),
            new_component_hex: hex::encode(borsh::to_vec(&install_new_component)?),
            expected_component_id: expected_install_component_id.to_string(),
        },
        activation_call: ActivationCallPayloadParity {
            component_id: activation_call_component_id.to_string(),
            function: activation_call_function,
            args_hex: hex::encode(activation_call_args),
            payload: payload_parity_payload(&activation_call_payload),
        },
        create_account: CreateAccountPayloadParity {
            target_account: target_account.to_string(),
            payload: payload_parity_payload(&create_account_payload),
        },
        faucet_transfer: FaucetTransferPayloadParity {
            recipient_account: target_account.to_string(),
            amount: faucet_amount.to_string(),
            with_confirmation: false,
            tag: 0,
            payload: payload_parity_payload(&faucet_transfer_payload),
        },
        faucet_transfer_with_confirmation: FaucetTransferPayloadParity {
            recipient_account: target_account.to_string(),
            amount: faucet_amount.to_string(),
            with_confirmation: true,
            tag: 7,
            payload: payload_parity_payload(&faucet_transfer_with_confirmation_payload),
        },
    };

    println!("{}", serde_json::to_string_pretty(&snapshot)?);
    Ok(())
}
