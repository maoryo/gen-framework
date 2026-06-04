use std::fs;
use std::path::PathBuf;
use std::str::FromStr;

use borsh::to_vec;
use client_sdk::payload::{ActivationPayload, ViewPayload};
use client_sdk::{
    Bip44Path, DEFAULT_BIP44_DERIVATION_PATH, ExternalActivationHeader, GenExternalActivation,
    GenSigner, SignableGenExternalActivation,
};
use gen_activation_wire::encode_gvm_read_only_operations_payload;
use gen_rpc_wire::{
    ChainId, EXTERNAL_ACTIVATION_PAYLOAD_ENCODING_VERSION, EXTERNAL_ACTIVATION_VERSION,
    GenReadOnlyActivation, GvmWireReadOnlyOperation,
};
use serde::{Deserialize, Serialize};
use vm_primitives::{BlockIndex, EntityId, gvm::GvmComponentId};

#[derive(Deserialize)]
struct SignerVectorFixture {
    default_bip44_derivation_path: String,
    payload: PayloadFixture,
    private_key: PrivateKeyFixture,
    mnemonic: MnemonicFixture,
}

#[derive(Deserialize)]
struct PayloadFixture {
    component_id: String,
    function: String,
    args_hex: String,
}

#[derive(Deserialize)]
struct PrivateKeyFixture {
    private_key_hex: String,
}

#[derive(Deserialize)]
struct MnemonicFixture {
    phrase: String,
}

#[derive(Serialize)]
struct SigningParitySnapshot {
    private_key: SigningParityVector,
    mnemonic: SigningParityVector,
    view: ViewParityVector,
}

#[derive(Serialize)]
struct SigningParityVector {
    public_key_hex: String,
    entity_id_hex: String,
    signable_buffer_hex: String,
    activation_id: String,
    signature_hex: String,
    signed_activation_hex: String,
}

#[derive(Serialize)]
struct ViewParityVector {
    sender_entity_id_hex: String,
    read_only_activation_hex: String,
}

fn fixture_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../test-vectors/gen_signer_vectors.json")
}

fn load_fixture() -> Result<SignerVectorFixture, Box<dyn std::error::Error>> {
    let fixture_json = fs::read_to_string(fixture_path())?;
    Ok(serde_json::from_str(&fixture_json)?)
}

fn test_header() -> ExternalActivationHeader {
    ExternalActivationHeader::builder()
        .version(EXTERNAL_ACTIVATION_VERSION)
        .chain_id(ChainId::new(1))
        .valid_until_block(BlockIndex::new(100))
        .payload_encoding_version(EXTERNAL_ACTIVATION_PAYLOAD_ENCODING_VERSION)
        .build()
}

fn test_payload(
    fixture: &SignerVectorFixture,
) -> Result<ActivationPayload, Box<dyn std::error::Error>> {
    Ok(ActivationPayload::builder()
        .component_id(GvmComponentId::from_str(&fixture.payload.component_id)?)
        .function(fixture.payload.function.clone())
        .args_bytes(hex::decode(&fixture.payload.args_hex)?)
        .build())
}

fn vector_for_signer(
    signer: &GenSigner,
    payload: &ActivationPayload,
) -> Result<SigningParityVector, Box<dyn std::error::Error>> {
    let header = test_header();
    let signable: SignableGenExternalActivation =
        signer.build_signable_activation(payload, header.clone())?;
    let signed: GenExternalActivation = signer.sign_activation_payload(payload, header)?;

    Ok(SigningParityVector {
        public_key_hex: signer.public_key().to_hex(),
        entity_id_hex: signer
            .entity_id()
            .to_string()
            .trim_start_matches("0x")
            .to_owned(),
        signable_buffer_hex: hex::encode(signable.signable_buffer().as_ref()),
        activation_id: signed.activation_id().to_string(),
        signature_hex: hex::encode(signed.signature().to_bytes()),
        signed_activation_hex: hex::encode(to_vec(&signed)?),
    })
}

fn build_view_vector(
    fixture: &SignerVectorFixture,
    sender_entity_id: EntityId,
) -> Result<ViewParityVector, Box<dyn std::error::Error>> {
    let component_id = GvmComponentId::from_str(&fixture.payload.component_id)?;
    let view_payload = ViewPayload::builder()
        .component_id(component_id)
        .function(fixture.payload.function.clone())
        .args_bytes(hex::decode(&fixture.payload.args_hex)?)
        .sender_account(vm_primitives::gvm::GvmAccount::from(sender_entity_id))
        .build();
    let wire_operation =
        GvmWireReadOnlyOperation::from_component_call(view_payload.component_call().clone());
    let operations_payload = encode_gvm_read_only_operations_payload(&[wire_operation])?;
    let read_only = GenReadOnlyActivation::new(
        *view_payload.component().component_entity_id(),
        operations_payload.into(),
    );

    Ok(ViewParityVector {
        sender_entity_id_hex: sender_entity_id
            .to_string()
            .trim_start_matches("0x")
            .to_owned(),
        read_only_activation_hex: hex::encode(to_vec(&read_only)?),
    })
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let fixture = load_fixture()?;
    let fixture_path = Bip44Path::from_str(&fixture.default_bip44_derivation_path)?;
    if fixture_path != DEFAULT_BIP44_DERIVATION_PATH {
        return Err(format!(
            "fixture derivation path {} did not match Rust default path {}",
            fixture.default_bip44_derivation_path, DEFAULT_BIP44_DERIVATION_PATH
        )
        .into());
    }

    let payload = test_payload(&fixture)?;
    let private_key_signer = GenSigner::from_private_key_hex(&fixture.private_key.private_key_hex)?;
    let mnemonic_signer =
        GenSigner::from_mnemonic_with_path(&fixture.mnemonic.phrase, &fixture_path)?;

    let snapshot = SigningParitySnapshot {
        private_key: vector_for_signer(&private_key_signer, &payload)?,
        mnemonic: vector_for_signer(&mnemonic_signer, &payload)?,
        view: build_view_vector(&fixture, private_key_signer.entity_id())?,
    };

    println!("{}", serde_json::to_string_pretty(&snapshot)?);
    Ok(())
}
