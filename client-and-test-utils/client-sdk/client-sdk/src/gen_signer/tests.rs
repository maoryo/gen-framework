use super::conversions::crypto_signature_to_wire;
use super::{EddsaSigner, GenPublicKey, GenSigner, SignerError};
use crate::gen_client::ActivationPayload;
use crate::test_utils::MockEddsaSigner;
use gen_activation_wire::decode_gvm_external_operations_payload;
use gen_crypto::eddsa::{
    Bip44Account, Bip44AddressIndex, Bip44Change, Bip44CoinType, Bip44Path,
    DEFAULT_BIP44_DERIVATION_PATH, EddsaPrivateKey as CryptoEddsaPrivateKey,
};
use gen_crypto::seed::{SEED_LENGTH_IN_BYTES, Seed};
use gen_rpc_wire::{
    ActivationTag, ChainId, EXTERNAL_ACTIVATION_PAYLOAD_ENCODING_VERSION,
    EXTERNAL_ACTIVATION_VERSION, ExternalActivationHeader, ExternalActivationOperationsPayload,
    SignableGenExternalActivation,
};
use vm_primitives::{BlockIndex, EddsaPublicKey as WireEddsaPublicKey, EntityId};
use zeroize::Zeroizing;

const TEST_CHAIN_ID: ChainId = ChainId::new(1);
const TEST_MNEMONIC: &str =
    "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";

fn bip44_path(account: u32, change: u32, address_index: u32) -> Bip44Path {
    Bip44Path::new(
        Bip44CoinType::GEN,
        Bip44Account::new(account).expect("valid account"),
        Bip44Change::new(change).expect("valid change"),
        Bip44AddressIndex::new(address_index).expect("valid address index"),
    )
}

fn test_header() -> ExternalActivationHeader {
    ExternalActivationHeader::builder()
        .version(EXTERNAL_ACTIVATION_VERSION)
        .chain_id(TEST_CHAIN_ID)
        .valid_until_block(BlockIndex::new(100))
        .payload_encoding_version(EXTERNAL_ACTIVATION_PAYLOAD_ENCODING_VERSION)
        .build()
}

fn assert_sign_activation_round_trip(
    signer: &GenSigner,
    activation: &SignableGenExternalActivation,
) {
    let signed_activation = signer.sign(activation).expect("activation signer matches");
    let buf = activation.signable_buffer();
    GenSigner::verify(
        signer.public_key(),
        buf.as_ref(),
        signed_activation.signature(),
    )
    .expect("verify should pass");
}

fn test_signable_activation(
    to: Option<EntityId>,
    signer_public_key: WireEddsaPublicKey,
) -> SignableGenExternalActivation {
    match to {
        Some(explicit_to) => SignableGenExternalActivation::builder()
            .header(test_header())
            .to(explicit_to)
            .signer(signer_public_key)
            .operations_payload(ExternalActivationOperationsPayload::new(vec![1, 2, 3]))
            .build(),
        None => SignableGenExternalActivation::builder()
            .header(test_header())
            .signer(signer_public_key)
            .operations_payload(ExternalActivationOperationsPayload::new(vec![1, 2, 3]))
            .build(),
    }
}

fn test_activation_payload() -> ActivationPayload {
    ActivationPayload::builder()
        .component_id(crate::test_utils::test_component_id())
        .function("mint")
        .args_bytes(vec![1, 2, 3])
        .build()
}

#[test]
fn from_private_key_bytes_derives_correct_public_key() {
    let bytes: [u8; 32] = [
        0x9d, 0x61, 0xb1, 0x9d, 0xef, 0xfd, 0x5a, 0x60, 0xba, 0x84, 0x4a, 0xf4, 0x92, 0xec, 0x2c,
        0xc4, 0x44, 0x49, 0xc5, 0x69, 0x7b, 0x32, 0x69, 0x19, 0x70, 0x3b, 0xac, 0x03, 0x1c, 0xae,
        0x7f, 0x60,
    ];
    let signer = GenSigner::from_private_key_bytes(&bytes).expect("valid key");
    let signer2 = GenSigner::from_private_key_bytes(&bytes).expect("valid key");
    assert_eq!(
        signer.public_key().to_bytes(),
        signer2.public_key().to_bytes()
    );
}

#[test]
fn from_private_key_hex_derives_same_as_bytes() {
    let bytes: [u8; 32] = [
        0x9d, 0x61, 0xb1, 0x9d, 0xef, 0xfd, 0x5a, 0x60, 0xba, 0x84, 0x4a, 0xf4, 0x92, 0xec, 0x2c,
        0xc4, 0x44, 0x49, 0xc5, 0x69, 0x7b, 0x32, 0x69, 0x19, 0x70, 0x3b, 0xac, 0x03, 0x1c, 0xae,
        0x7f, 0x60,
    ];
    let hex_str = hex::encode(bytes);
    let from_bytes = GenSigner::from_private_key_bytes(&bytes).expect("from bytes");
    let from_hex = GenSigner::from_private_key_hex(&hex_str).expect("from hex");
    assert_eq!(
        from_bytes.public_key().to_bytes(),
        from_hex.public_key().to_bytes()
    );
}

#[test]
fn from_private_key_hex_with_0x_prefix() {
    let bytes: [u8; 32] = [
        0x9d, 0x61, 0xb1, 0x9d, 0xef, 0xfd, 0x5a, 0x60, 0xba, 0x84, 0x4a, 0xf4, 0x92, 0xec, 0x2c,
        0xc4, 0x44, 0x49, 0xc5, 0x69, 0x7b, 0x32, 0x69, 0x19, 0x70, 0x3b, 0xac, 0x03, 0x1c, 0xae,
        0x7f, 0x60,
    ];
    let hex_str = format!("0x{}", hex::encode(bytes));
    let signer = GenSigner::from_private_key_hex(&hex_str).expect("from hex with 0x");
    let from_bytes = GenSigner::from_private_key_bytes(&bytes).expect("from bytes");
    assert_eq!(
        signer.public_key().to_bytes(),
        from_bytes.public_key().to_bytes()
    );
}

#[test]
fn from_private_key_hex_secret_accepts_secret_wrappers() {
    struct TestSecret(Zeroizing<String>);

    impl AsRef<str> for TestSecret {
        fn as_ref(&self) -> &str {
            self.0.as_str()
        }
    }

    let bytes: [u8; 32] = [
        0x9d, 0x61, 0xb1, 0x9d, 0xef, 0xfd, 0x5a, 0x60, 0xba, 0x84, 0x4a, 0xf4, 0x92, 0xec, 0x2c,
        0xc4, 0x44, 0x49, 0xc5, 0x69, 0x7b, 0x32, 0x69, 0x19, 0x70, 0x3b, 0xac, 0x03, 0x1c, 0xae,
        0x7f, 0x60,
    ];
    let secret = TestSecret(Zeroizing::new(hex::encode(bytes)));
    let from_secret = GenSigner::from_private_key_hex_secret(secret).expect("from secret");
    let from_bytes = GenSigner::from_private_key_bytes(&bytes).expect("from bytes");

    assert_eq!(
        from_secret.public_key().to_bytes(),
        from_bytes.public_key().to_bytes()
    );
}

#[test]
fn from_mnemonic_matches_explicit_default_path() {
    let from_default = GenSigner::from_mnemonic(TEST_MNEMONIC).expect("default path");
    let from_explicit =
        GenSigner::from_mnemonic_with_path(TEST_MNEMONIC, &DEFAULT_BIP44_DERIVATION_PATH)
            .expect("explicit default path");

    assert_eq!(
        from_default.public_key().to_bytes(),
        from_explicit.public_key().to_bytes()
    );
}

#[test]
fn from_mnemonic_with_passphrase_matches_explicit_default_path() {
    let from_default = GenSigner::from_mnemonic_with_passphrase(TEST_MNEMONIC, "gen-passphrase")
        .expect("default path with passphrase");
    let from_explicit = GenSigner::from_mnemonic_with_passphrase_and_path(
        TEST_MNEMONIC,
        "gen-passphrase",
        &DEFAULT_BIP44_DERIVATION_PATH,
    )
    .expect("explicit default path with passphrase");

    assert_eq!(
        from_default.public_key().to_bytes(),
        from_explicit.public_key().to_bytes()
    );
}

#[test]
fn from_mnemonic_with_path_changes_public_key_for_different_address_index() {
    let signer0 =
        GenSigner::from_mnemonic_with_path(TEST_MNEMONIC, &bip44_path(0, 0, 0)).expect("path 0");
    let signer1 =
        GenSigner::from_mnemonic_with_path(TEST_MNEMONIC, &bip44_path(0, 0, 1)).expect("path 1");

    assert_ne!(
        signer0.public_key().to_bytes(),
        signer1.public_key().to_bytes()
    );
}

#[test]
fn from_slip10_seed_matches_explicit_default_path() {
    let seed_bytes = Seed::new([0x42u8; SEED_LENGTH_IN_BYTES]);
    let from_default = GenSigner::from_slip10_seed(&seed_bytes).expect("default path");
    let from_explicit =
        GenSigner::from_slip10_seed_with_path(&seed_bytes, &DEFAULT_BIP44_DERIVATION_PATH)
            .expect("explicit default path");

    assert_eq!(
        from_default.public_key().to_bytes(),
        from_explicit.public_key().to_bytes()
    );
}

#[test]
fn from_slip10_seed_with_path_changes_public_key_for_different_address_index() {
    let seed_bytes = Seed::new([0x42u8; SEED_LENGTH_IN_BYTES]);
    let signer0 =
        GenSigner::from_slip10_seed_with_path(&seed_bytes, &bip44_path(0, 0, 0)).expect("path 0");
    let signer1 =
        GenSigner::from_slip10_seed_with_path(&seed_bytes, &bip44_path(0, 0, 1)).expect("path 1");

    assert_ne!(
        signer0.public_key().to_bytes(),
        signer1.public_key().to_bytes()
    );
}

#[test]
fn from_mnemonic_with_passphrase_and_path_changes_public_key_for_passphrase() {
    let without_passphrase =
        GenSigner::from_mnemonic_with_passphrase_and_path(TEST_MNEMONIC, "", &bip44_path(0, 0, 0))
            .expect("without passphrase");
    let with_passphrase = GenSigner::from_mnemonic_with_passphrase_and_path(
        TEST_MNEMONIC,
        "gen-passphrase",
        &bip44_path(0, 0, 0),
    )
    .expect("with passphrase");

    assert_ne!(
        without_passphrase.public_key().to_bytes(),
        with_passphrase.public_key().to_bytes()
    );
}

#[test]
fn entity_id_derivation_is_deterministic_and_wire_compatible() {
    let bytes: [u8; 32] = [42; 32];
    let s1 = GenSigner::from_private_key_bytes(&bytes).expect("valid key");
    let s2 = GenSigner::from_private_key_bytes(&bytes).expect("valid key");
    assert_eq!(s1.entity_id(), s2.entity_id());
    assert_eq!(
        s1.entity_id(),
        s1.public_key().to_wire_public_key().to_entity_id()
    );
}

#[test]
fn account_is_derived_from_the_signer_entity_id() {
    let signer = GenSigner::generate();

    assert_eq!(signer.account(), signer.entity_id().into());
}

#[test]
fn entity_id_signer_wraps_entity_id() {
    let signer = GenSigner::generate();
    let eid_signer = signer.entity_id_signer();
    assert_eq!(eid_signer.as_array(), signer.entity_id().as_array());
    assert_eq!(
        eid_signer.as_array(),
        signer
            .public_key()
            .to_wire_public_key()
            .to_entity_id()
            .as_array()
    );
}

#[test]
fn debug_display_never_expose_private_key() {
    let bytes: [u8; 32] = [
        0x9d, 0x61, 0xb1, 0x9d, 0xef, 0xfd, 0x5a, 0x60, 0xba, 0x84, 0x4a, 0xf4, 0x92, 0xec, 0x2c,
        0xc4, 0x44, 0x49, 0xc5, 0x69, 0x7b, 0x32, 0x69, 0x19, 0x70, 0x3b, 0xac, 0x03, 0x1c, 0xae,
        0x7f, 0x60,
    ];
    let signer = GenSigner::from_private_key_bytes(&bytes).expect("valid key");
    let private_hex = hex::encode(bytes);
    let debug_str = format!("{signer:?}");
    let display_str = format!("{signer}");
    assert!(
        !debug_str.contains(&private_hex),
        "Debug must not expose private key"
    );
    assert!(
        !display_str.contains(&private_hex),
        "Display must not expose private key"
    );
}

#[test]
fn gen_public_key_round_trip() {
    let signer = GenSigner::generate();
    let pk_bytes = signer.public_key().to_bytes();
    let pk_hex = signer.public_key().to_hex();
    let from_bytes = GenPublicKey::from_bytes(&pk_bytes).expect("from bytes");
    let from_hex = GenPublicKey::from_hex(&pk_hex).expect("from hex");
    assert_eq!(from_bytes, from_hex);
    assert_eq!(from_bytes.entity_id(), signer.entity_id());
}

#[test]
fn sign_round_trip_with_explicit_to() {
    let signer = GenSigner::generate();
    let explicit_to = EntityId::from_u64(17);
    let activation =
        test_signable_activation(Some(explicit_to), signer.public_key().to_wire_public_key());

    assert_eq!(activation.to(), explicit_to);
    assert_sign_activation_round_trip(&signer, &activation);
}

#[test]
fn sign_round_trip_without_explicit_to_uses_signer_entity_id() {
    let signer = GenSigner::generate();
    let activation = test_signable_activation(None, signer.public_key().to_wire_public_key());

    assert_eq!(activation.to(), signer.entity_id());
    assert_sign_activation_round_trip(&signer, &activation);
}

#[test]
fn sign_activation_returns_detached_signature() {
    let signer = GenSigner::generate();
    let activation = test_signable_activation(None, signer.public_key().to_wire_public_key());

    let detached_signature = signer
        .sign_activation(&activation)
        .expect("activation signer matches");
    let signed_activation = signer.sign(&activation).expect("signed activation");

    assert_eq!(signed_activation.signature(), &detached_signature);
}

#[test]
fn signature_conversion_round_trip_preserves_raw_bytes() {
    use super::conversions::wire_signature_to_crypto;

    let private_key_bytes = [7u8; CryptoEddsaPrivateKey::KEY_LENGTH_IN_BYTES];
    let private_key =
        CryptoEddsaPrivateKey::from_bytes(&private_key_bytes).expect("valid private key");
    let crypto_signature = private_key.sign(b"gen-signature-conversion");
    let wire_signature = crypto_signature_to_wire(&crypto_signature);
    let round_trip_signature = wire_signature_to_crypto(&wire_signature);

    assert_eq!(crypto_signature.to_bytes(), round_trip_signature.to_bytes());
}

#[test]
fn pinned_vector_private_key_to_public_key_and_signature() {
    // RFC 8032 Test Vector 1 seed
    let private_key_bytes: [u8; 32] = [
        0x9d, 0x61, 0xb1, 0x9d, 0xef, 0xfd, 0x5a, 0x60, 0xba, 0x84, 0x4a, 0xf4, 0x92, 0xec, 0x2c,
        0xc4, 0x44, 0x49, 0xc5, 0x69, 0x7b, 0x32, 0x69, 0x19, 0x70, 0x3b, 0xac, 0x03, 0x1c, 0xae,
        0x7f, 0x60,
    ];
    let signer = GenSigner::from_private_key_bytes(&private_key_bytes).expect("valid key");

    // Pinned public key (RFC 8032 Test Vector 1)
    assert_eq!(
        signer.public_key().to_hex(),
        "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a"
    );

    // Pinned raw signature over a fixed message
    let message = b"gen-pinned-test-vector";
    let signature = signer.sign_raw(message);
    assert_eq!(
        hex::encode(signature.to_bytes()),
        "9e63733b3ca31100162d67d64f43afa9aaa21433a2b0821a7cb43e346850648752941756db7c145c3af554844522f6b12a913812714ad548e3f1f31d14e76a0d"
    );

    // Verification must pass with the pinned public key
    GenSigner::verify(signer.public_key(), message, &signature)
        .expect("pinned signature must verify");
}

#[test]
fn sign_raw_and_verify_accept_owned_byte_buffers() {
    let signer = GenSigner::generate();
    let message = b"owned-message-buffer".to_vec();

    let signature = signer.sign_raw(message.clone());

    GenSigner::verify(signer.public_key(), message, &signature)
        .expect("owned message buffer must verify");
}

#[test]
fn sign_rejects_mismatched_signer_public_key() {
    let signer = GenSigner::generate();
    let mismatched_signer = GenSigner::generate();
    let activation = SignableGenExternalActivation::builder()
        .header(test_header())
        .to(EntityId::from_u64(8))
        .signer(mismatched_signer.public_key().to_wire_public_key())
        .operations_payload(ExternalActivationOperationsPayload::new(vec![1, 2, 3]))
        .build();

    let result = signer.sign(&activation);

    assert!(matches!(
        result,
        Err(SignerError::ActivationSignerMismatch { .. })
    ));
}

#[test]
fn build_signable_activation_uses_payload_and_signer_public_key() {
    let signer = GenSigner::generate();
    let header = test_header();
    let payload = test_activation_payload();

    let activation = signer
        .build_signable_activation(&payload, header.clone())
        .expect("build signable activation");

    assert_eq!(activation.header(), &header);
    assert_eq!(activation.to(), payload.target_entity_id());
    assert_eq!(
        activation.signer(),
        signer.public_key().to_wire_public_key()
    );
    assert_eq!(
        decode_gvm_external_operations_payload(activation.operations_payload())
            .expect("decode canonical external operations"),
        vec![gen_rpc_wire::GvmWireExternalOperation::from_component_call(
            payload.component_call().clone()
        )]
    );
}

#[test]
fn payload_to_signable_matches_signer_builder() {
    let signer = GenSigner::generate();
    let header = test_header();
    let payload = test_activation_payload();

    let activation_from_payload = payload
        .to_signable(signer.public_key(), header.clone(), ActivationTag::ZERO)
        .expect("build signable from payload");
    let activation_from_signer = signer
        .build_signable_activation(&payload, header)
        .expect("build signable activation from signer");

    assert_eq!(activation_from_payload, activation_from_signer);
}

#[test]
fn sign_activation_payload_builds_signed_activation_from_payload() {
    let signer = GenSigner::generate();
    let header = test_header();
    let payload = test_activation_payload();
    let expected_signable_activation = signer
        .build_signable_activation(&payload, header.clone())
        .expect("build signable activation");

    let activation = signer
        .sign_activation_payload(&payload, header)
        .expect("sign activation payload");

    assert_eq!(activation.header(), expected_signable_activation.header());
    assert_eq!(activation.to(), expected_signable_activation.to());
    assert_eq!(activation.signer(), expected_signable_activation.signer());
    assert_eq!(
        activation.operations_payload(),
        expected_signable_activation.operations_payload()
    );
    assert_eq!(
        activation.payload_hash(),
        expected_signable_activation.payload_hash()
    );
    assert_eq!(
        activation.activation_id(),
        expected_signable_activation.activation_id()
    );
    GenSigner::verify(
        signer.public_key(),
        expected_signable_activation.signable_buffer().as_ref(),
        activation.signature(),
    )
    .expect("verify should pass");
}

#[test]
fn pinned_detached_signing_vector_matches_expected_bytes() {
    const EXPECTED_SIGNABLE_BUFFER_HEX: &str = "01010000007b00000000000000000000000000000000000000000000000000000000000000640000000000000001000000001ec088a34e71ccc806438a6e56c281268785135af880fda7d779f06fc48e7cc3";
    const EXPECTED_SIGNATURE_HEX: &str = "46d9e9e2f3a5e4867a685faf94659d124364e2b10673d7e6efd265c8db8aa1e41f6add8d970d1cb30a7c4a02fbdfdf11b899ac4a022ff219563254879001e901";

    let private_key_bytes: [u8; 32] = [
        0x9d, 0x61, 0xb1, 0x9d, 0xef, 0xfd, 0x5a, 0x60, 0xba, 0x84, 0x4a, 0xf4, 0x92, 0xec, 0x2c,
        0xc4, 0x44, 0x49, 0xc5, 0x69, 0x7b, 0x32, 0x69, 0x19, 0x70, 0x3b, 0xac, 0x03, 0x1c, 0xae,
        0x7f, 0x60,
    ];
    let signer = GenSigner::from_private_key_bytes(&private_key_bytes).expect("valid key");
    let header = test_header();
    let payload = test_activation_payload();

    let activation_from_payload = payload
        .to_signable(signer.public_key(), header.clone(), ActivationTag::ZERO)
        .expect("build signable from payload");
    let activation_from_signer = signer
        .build_signable_activation(&payload, header.clone())
        .expect("build signable activation from signer");
    let signed_activation = signer
        .sign_activation_payload(&payload, header)
        .expect("sign activation payload");

    assert_eq!(activation_from_payload, activation_from_signer);

    let signable_buffer = activation_from_signer.signable_buffer();
    let signature = signed_activation.signature();

    assert_eq!(
        hex::encode(signable_buffer.as_ref()),
        EXPECTED_SIGNABLE_BUFFER_HEX
    );
    assert_eq!(hex::encode(signature.to_bytes()), EXPECTED_SIGNATURE_HEX);
}

#[test]
fn mnemonic_derived_signer_signs_activation_deterministically() {
    let signer_a = GenSigner::from_mnemonic(TEST_MNEMONIC).expect("mnemonic signer");
    let signer_b = GenSigner::from_mnemonic(TEST_MNEMONIC).expect("mnemonic signer");
    let payload = test_activation_payload();
    let header = test_header();

    let activation_a = signer_a
        .sign_activation_payload(&payload, header.clone())
        .expect("sign activation payload");
    let activation_b = signer_b
        .sign_activation_payload(&payload, header)
        .expect("sign activation payload");

    assert_eq!(signer_a.public_key(), signer_b.public_key());
    assert_eq!(activation_a, activation_b);
}

#[tokio::test]
async fn eddsa_signer_trait_matches_inherent_signing() {
    let signer = GenSigner::generate();
    let activation = test_signable_activation(None, signer.public_key().to_wire_public_key());

    let inherent = signer.sign(&activation).expect("inherent sign");
    let trait_signed = EddsaSigner::sign_activation(&signer, activation)
        .await
        .expect("trait sign_activation");

    assert_eq!(trait_signed, inherent);
}

#[tokio::test]
async fn pinned_byo_test_vector_matches_canonical_pre_image_and_signature() {
    const EXPECTED_SIGNABLE_BUFFER_HEX: &str = "01010000007b00000000000000000000000000000000000000000000000000000000000000640000000000000001000000001ec088a34e71ccc806438a6e56c281268785135af880fda7d779f06fc48e7cc3";
    const EXPECTED_SIGNATURE_HEX: &str = "46d9e9e2f3a5e4867a685faf94659d124364e2b10673d7e6efd265c8db8aa1e41f6add8d970d1cb30a7c4a02fbdfdf11b899ac4a022ff219563254879001e901";

    let private_key_bytes: [u8; 32] = [
        0x9d, 0x61, 0xb1, 0x9d, 0xef, 0xfd, 0x5a, 0x60, 0xba, 0x84, 0x4a, 0xf4, 0x92, 0xec, 0x2c,
        0xc4, 0x44, 0x49, 0xc5, 0x69, 0x7b, 0x32, 0x69, 0x19, 0x70, 0x3b, 0xac, 0x03, 0x1c, 0xae,
        0x7f, 0x60,
    ];
    let signer = GenSigner::from_private_key_bytes(&private_key_bytes).expect("valid key");
    let pubkey =
        GenPublicKey::from_bytes(&signer.public_key().to_bytes()).expect("pubkey from bytes");

    let signable = test_activation_payload()
        .to_signable(&pubkey, test_header(), ActivationTag::ZERO)
        .expect("build signable from pubkey");
    let buffer = signable.signable_buffer();
    assert_eq!(hex::encode(buffer.as_ref()), EXPECTED_SIGNABLE_BUFFER_HEX);

    let signature = signer
        .sign_bytes(buffer.as_ref())
        .await
        .expect("sign canonical pre-image");
    assert_eq!(hex::encode(signature.to_bytes()), EXPECTED_SIGNATURE_HEX);
}

#[tokio::test]
async fn mock_eddsa_signer_signature_verifies_and_matches_gen_signer() {
    let secret = [73u8; 32];
    let mock = MockEddsaSigner::from_secret_bytes(&secret);
    let gen_signer = GenSigner::from_private_key_bytes(&secret).expect("valid key");
    let activation = test_signable_activation(None, mock.public_key().to_wire_public_key());

    let mock_signed = EddsaSigner::sign_activation(&mock, activation.clone())
        .await
        .expect("mock sign_activation");
    let gen_signed = gen_signer.sign(&activation).expect("gen sign");

    assert_eq!(mock_signed.signature(), gen_signed.signature());
    GenSigner::verify(
        mock.public_key(),
        activation.signable_buffer().as_ref(),
        mock_signed.signature(),
    )
    .expect("dalek-produced signature must verify via SDK");
}
