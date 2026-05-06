use super::conversions::{crypto_signature_to_wire, wire_signature_to_crypto};
use crate::gen_client::ActivationPayload;
use gen_activation_wire::{GvmWirePayloadError, encode_gvm_external_operations_payload};
use gen_crypto::eddsa::{
    Bip44Path, DEFAULT_BIP44_DERIVATION_PATH, EddsaDerivationError, EddsaError as CryptoEddsaError,
    EddsaKeyPair as CryptoEddsaKeyPair, EddsaPrivateKey as CryptoEddsaPrivateKey,
    EddsaPublicKey as CryptoEddsaPublicKey, EddsaSignature as CryptoEddsaSignature,
};
use gen_crypto::keygen_seed::KeyGenSeed;
use gen_crypto::seed_identity::SeedIdentity;
use gen_rpc_wire::{
    ActivationTag, ExternalActivationHeader, ExternalActivationOperationsPayload,
    GenExternalActivation, GvmWireExternalOperation, SignableGenExternalActivation,
};
use std::fmt;
use std::io;
use thiserror::Error;
use vm_primitives::gvm::GvmAccount;
use vm_primitives::{
    EddsaPublicKey as WireEddsaPublicKey, EddsaSignature, EntityId, EntityIdSigner,
};
use zeroize::Zeroizing;

#[derive(Error, Debug)]
pub enum SignerError {
    #[error(transparent)]
    Crypto(#[from] CryptoEddsaError),
    #[error(transparent)]
    Derivation(#[from] EddsaDerivationError),
    #[error("activation signer mismatch: expected {expected:?}, got {actual:?}")]
    ActivationSignerMismatch {
        expected: WireEddsaPublicKey,
        actual: WireEddsaPublicKey,
    },
    #[error("failed to encode activation payload")]
    ActivationPayloadEncoding(#[source] GvmWirePayloadError),
    #[error("failed to serialize canonical activation wire")]
    ActivationWireSerialize(#[source] io::Error),
}

/// Thin wrapper around `gen_crypto::eddsa::EddsaPublicKey` with hex display,
/// canonical signer entity-id derivation, and convenient conversions.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct GenPublicKey(CryptoEddsaPublicKey);

impl GenPublicKey {
    /// Length of an Ed25519 public key in bytes (32).
    pub const KEY_LEN_IN_BYTES: usize = CryptoEddsaPublicKey::KEY_LENGTH_IN_BYTES;

    pub(crate) fn from_crypto_public_key(public_key: CryptoEddsaPublicKey) -> Self {
        Self(public_key)
    }

    /// Construct from raw 32-byte public key.
    pub fn from_bytes(bytes: &[u8; Self::KEY_LEN_IN_BYTES]) -> Result<Self, SignerError> {
        Ok(Self(CryptoEddsaPublicKey::from_bytes(bytes)?))
    }

    /// Construct from hex-encoded public key (with optional `0x` prefix).
    pub fn from_hex(hex_str: &str) -> Result<Self, SignerError> {
        Ok(Self(CryptoEddsaPublicKey::from_hex_string(hex_str)?))
    }

    /// Returns the raw 32-byte public key.
    pub fn to_bytes(&self) -> [u8; Self::KEY_LEN_IN_BYTES] {
        self.0.to_bytes()
    }

    /// Returns the hex-encoded public key.
    pub fn to_hex(&self) -> String {
        self.0.to_hex_string()
    }

    /// Derives the signer's entity ID from the canonical key-typed public-key hash.
    pub fn entity_id(&self) -> EntityId {
        self.to_wire_public_key().to_entity_id()
    }

    /// Converts to the wire-format public key type used in activation signers and entity ID derivation.
    pub fn to_wire_public_key(&self) -> WireEddsaPublicKey {
        self.to_bytes().into()
    }

    pub(crate) fn verify_signature<T: AsRef<[u8]>>(
        &self,
        message: T,
        signature: &CryptoEddsaSignature,
    ) -> Result<(), CryptoEddsaError> {
        self.0.verify(message.as_ref(), signature)
    }
}

impl fmt::Debug for GenPublicKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "GenPublicKey({})", self.to_hex())
    }
}

impl fmt::Display for GenPublicKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.to_hex())
    }
}

/// Ed25519 signer for Gen external activations.
///
/// Holds private key material and provides signing, verification, and
/// entity-id derivation.
///
/// # Security
///
/// All secret material is zeroized on drop:
/// - Transient data (hex decoding buffers, mnemonic seeds, SLIP-0010
///   intermediate keys) is zeroized inside `gen-crypto`.
/// - The long-lived private key is zeroized automatically because
///   `fastcrypto::Ed25519PrivateKey` derives `ZeroizeOnDrop`.
pub struct GenSigner {
    private_key: CryptoEddsaPrivateKey,
    public_key: GenPublicKey,
}

impl Clone for GenSigner {
    fn clone(&self) -> Self {
        let private_key_bytes = Zeroizing::new(self.private_key.to_bytes());
        let private_key = match CryptoEddsaPrivateKey::from_bytes(&private_key_bytes) {
            Ok(private_key) => private_key,
            Err(_error) => unreachable!("existing private key bytes must remain valid"),
        };
        Self {
            private_key,
            public_key: self.public_key.clone(),
        }
    }
}

impl GenSigner {
    /// Generate a new random key pair.
    pub fn generate() -> Self {
        let (private_key, public_key): (CryptoEddsaPrivateKey, CryptoEddsaPublicKey) =
            CryptoEddsaKeyPair::generate().into();
        Self {
            private_key,
            public_key: GenPublicKey::from_crypto_public_key(public_key),
        }
    }

    /// Construct from a BIP-39 mnemonic with a custom SLIP-0010 derivation
    /// path. The [`Bip44Path`] must be assembled from the typed BIP-44 segment
    /// new-types or use [`DEFAULT_BIP44_DERIVATION_PATH`].
    ///
    /// Use different account / address indices to derive multiple signers
    /// from the same mnemonic:
    /// ```ignore
    /// use gen_crypto::eddsa::{
    ///     Bip44Account, Bip44AddressIndex, Bip44Change, Bip44CoinType,
    ///     DEFAULT_BIP44_DERIVATION_PATH,
    /// };
    ///
    /// let p1 = Bip44Path::new(
    ///     Bip44CoinType::GEN,
    ///     Bip44Account::ZERO,
    ///     Bip44Change::EXTERNAL,
    ///     Bip44AddressIndex::new(1)?,
    /// );
    /// let s0 = GenSigner::from_mnemonic_with_path(phrase, &DEFAULT_BIP44_DERIVATION_PATH)?;
    /// let s1 = GenSigner::from_mnemonic_with_path(phrase, &p1)?;
    /// ```
    pub fn from_mnemonic_with_path(phrase: &str, path: &Bip44Path) -> Result<Self, SignerError> {
        Self::from_mnemonic_with_passphrase_and_path(phrase, "", path)
    }

    /// Construct from a BIP-39 mnemonic using the default Gen BIP-44-style
    /// path [`DEFAULT_BIP44_DERIVATION_PATH`] via SLIP-0010.
    pub fn from_mnemonic(phrase: &str) -> Result<Self, SignerError> {
        Self::from_mnemonic_with_path(phrase, &DEFAULT_BIP44_DERIVATION_PATH)
    }

    /// Construct from raw 32-byte SLIP-0010 seed material using a custom
    /// SLIP-0010 derivation path.
    pub fn from_slip10_seed_with_path(
        seed_bytes: &KeyGenSeed,
        path: &Bip44Path,
    ) -> Result<Self, SignerError> {
        let private_key = CryptoEddsaPrivateKey::from_keygen_seed_with_path(seed_bytes, path)?;
        Ok(Self::from_crypto_private_key(private_key))
    }

    /// Construct from raw 32-byte SLIP-0010 seed material using the default Gen
    /// BIP-44-style path.
    pub fn from_slip10_seed(seed_bytes: &KeyGenSeed) -> Result<Self, SignerError> {
        Self::from_slip10_seed_with_path(seed_bytes, &DEFAULT_BIP44_DERIVATION_PATH)
    }

    /// Construct from raw 32-byte private key.
    pub fn from_private_key_bytes(
        bytes: &[u8; CryptoEddsaPrivateKey::KEY_LENGTH_IN_BYTES],
    ) -> Result<Self, SignerError> {
        let private_key = CryptoEddsaPrivateKey::from_bytes(bytes)?;
        Ok(Self::from_crypto_private_key(private_key))
    }

    /// Construct from deterministic seed bytes.
    ///
    /// The private key bytes are derived via `SHA-256(seed)`.
    pub fn from_seed(seed: &[u8]) -> Result<Self, SignerError> {
        let identity = SeedIdentity::new(seed)?;
        Self::from_private_key_bytes(&identity.private_key().to_bytes())
    }

    /// Construct from deterministic `(seed, index)` material.
    ///
    /// This is useful for test allocation helpers that need stable sequences
    /// without reimplementing signer derivation.
    pub fn from_seed_and_index(seed: &[u8], index: u32) -> Result<Self, SignerError> {
        let mut indexed_seed = Zeroizing::new(Vec::with_capacity(
            seed.len()
                .checked_add(size_of::<u32>())
                .expect("seed length should fit in usize"),
        ));
        indexed_seed.extend_from_slice(seed);
        indexed_seed.extend_from_slice(&index.to_le_bytes());
        Self::from_seed(indexed_seed.as_slice())
    }

    /// Construct from hex-encoded private key (with optional `0x` prefix).
    pub fn from_private_key_hex(hex_str: &str) -> Result<Self, SignerError> {
        let private_key = CryptoEddsaPrivateKey::from_hex_string(hex_str)?;
        Ok(Self::from_crypto_private_key(private_key))
    }

    /// Construct from a secret wrapper containing a hex-encoded private key.
    pub fn from_private_key_hex_secret<T>(private_key_hex: T) -> Result<Self, SignerError>
    where
        T: AsRef<str>,
    {
        Self::from_private_key_hex(private_key_hex.as_ref())
    }

    /// Construct from a BIP-39 mnemonic and passphrase using the default Gen derivation path.
    pub fn from_mnemonic_with_passphrase(
        phrase: &str,
        passphrase: &str,
    ) -> Result<Self, SignerError> {
        Self::from_mnemonic_with_passphrase_and_path(
            phrase,
            passphrase,
            &DEFAULT_BIP44_DERIVATION_PATH,
        )
    }

    /// Construct from a BIP-39 mnemonic with a passphrase and custom SLIP-0010 path.
    pub fn from_mnemonic_with_passphrase_and_path(
        phrase: &str,
        passphrase: &str,
        path: &Bip44Path,
    ) -> Result<Self, SignerError> {
        let private_key = CryptoEddsaPrivateKey::from_mnemonic_with_passphrase_and_path(
            phrase, passphrase, path,
        )?;
        Ok(Self::from_crypto_private_key(private_key))
    }

    /// Returns a reference to the signer's public key.
    pub fn public_key(&self) -> &GenPublicKey {
        &self.public_key
    }

    /// Returns the raw private key bytes, wrapped in a zeroizing container.
    pub fn to_private_key_bytes(
        &self,
    ) -> Zeroizing<[u8; CryptoEddsaPrivateKey::KEY_LENGTH_IN_BYTES]> {
        Zeroizing::new(self.private_key.to_bytes())
    }

    /// Returns the hex-encoded private key.
    pub fn to_private_key_hex(&self) -> Zeroizing<String> {
        Zeroizing::new(self.private_key.to_hex_string())
    }

    /// Convenience: derive the canonical signer entity ID from the public key.
    pub fn entity_id(&self) -> EntityId {
        self.public_key.entity_id()
    }

    /// Convenience: returns this signer's `GvmAccount`, derived from its
    /// canonical entity ID. Useful for passing to faucet / create-account
    /// flows that take a `GvmAccount` recipient.
    pub fn account(&self) -> GvmAccount {
        self.entity_id().into()
    }

    /// Returns the `EntityIdSigner` that wraps this signer's entity ID,
    /// suitable for inclusion in canonical wire `GenExternalActivation`.
    pub fn entity_id_signer(&self) -> EntityIdSigner {
        EntityIdSigner::new(self.entity_id())
    }

    /// Sign arbitrary bytes (raw Ed25519).
    pub fn sign_raw<T: AsRef<[u8]>>(&self, message: T) -> EddsaSignature {
        let signature = self.private_key.sign(message.as_ref());
        crypto_signature_to_wire(&signature)
    }

    /// Signs an activation and returns the detached Ed25519 signature.
    /// Validates that the activation's signer matches this key pair.
    pub fn sign_activation(
        &self,
        activation: &SignableGenExternalActivation,
    ) -> Result<EddsaSignature, SignerError> {
        let expected_signer = self.public_key.to_wire_public_key();
        let actual_signer = activation.signer();
        if actual_signer != expected_signer {
            return Err(SignerError::ActivationSignerMismatch {
                expected: expected_signer,
                actual: actual_signer,
            });
        }
        let signable_buffer = activation.signable_buffer();
        Ok(self.sign_raw(signable_buffer.as_ref()))
    }

    /// Signs a canonical unsigned activation and returns the signed activation.
    pub fn sign(
        &self,
        activation: &SignableGenExternalActivation,
    ) -> Result<GenExternalActivation, SignerError> {
        let signature = self.sign_activation(activation)?;
        activation
            .clone()
            .into_signed(signature)
            .map_err(SignerError::ActivationWireSerialize)
    }

    /// Builds the canonical unsigned activation for this signer.
    pub fn build_signable_activation(
        &self,
        payload: &ActivationPayload,
        header: ExternalActivationHeader,
    ) -> Result<SignableGenExternalActivation, SignerError> {
        self.build_signable_activation_with_tag(payload, header, ActivationTag::ZERO)
    }

    /// Builds the canonical unsigned activation for this signer with an explicit tag.
    pub fn build_signable_activation_with_tag(
        &self,
        payload: &ActivationPayload,
        header: ExternalActivationHeader,
        tag: ActivationTag,
    ) -> Result<SignableGenExternalActivation, SignerError> {
        Self::build_signable_activation_from_public_key(payload, header, tag, self.public_key())
    }

    /// Builds and signs a canonical external activation from an unsigned payload.
    pub fn sign_activation_payload(
        &self,
        payload: &ActivationPayload,
        header: ExternalActivationHeader,
    ) -> Result<GenExternalActivation, SignerError> {
        self.sign_activation_payload_with_tag(payload, header, ActivationTag::ZERO)
    }

    /// Builds and signs a canonical external activation from an unsigned payload with an explicit tag.
    pub fn sign_activation_payload_with_tag(
        &self,
        payload: &ActivationPayload,
        header: ExternalActivationHeader,
        tag: ActivationTag,
    ) -> Result<GenExternalActivation, SignerError> {
        let signable_activation = self.build_signable_activation_with_tag(payload, header, tag)?;
        self.sign(&signable_activation)
    }

    /// Verify a signature against arbitrary bytes using the given public key.
    pub fn verify<T: AsRef<[u8]>>(
        public_key: &GenPublicKey,
        message: T,
        signature: &EddsaSignature,
    ) -> Result<(), SignerError> {
        let crypto_signature = wire_signature_to_crypto(signature);
        public_key.verify_signature(message, &crypto_signature)?;
        Ok(())
    }

    fn activation_operations_payload(
        payload: &ActivationPayload,
    ) -> Result<ExternalActivationOperationsPayload, SignerError> {
        let wire_operation =
            GvmWireExternalOperation::from_component_call(payload.component_call().clone());
        let encoded_payload = encode_gvm_external_operations_payload(&[wire_operation])
            .map_err(SignerError::ActivationPayloadEncoding)?;
        Ok(ExternalActivationOperationsPayload::new(encoded_payload))
    }

    /// Builds the canonical unsigned activation from a payload, header, and public key.
    pub fn build_signable_activation_from_public_key(
        payload: &ActivationPayload,
        header: ExternalActivationHeader,
        tag: ActivationTag,
        signer_public_key: &GenPublicKey,
    ) -> Result<SignableGenExternalActivation, SignerError> {
        let operations_payload = Self::activation_operations_payload(payload)?;
        Ok(SignableGenExternalActivation::builder()
            .header(header)
            .tag(tag)
            .to(payload.target_entity_id())
            .signer(signer_public_key.to_wire_public_key())
            .operations_payload(operations_payload)
            .build())
    }

    fn from_crypto_private_key(private_key: CryptoEddsaPrivateKey) -> Self {
        let public_key = GenPublicKey::from_crypto_public_key(
            CryptoEddsaPublicKey::from_private_key(&private_key),
        );
        Self {
            private_key,
            public_key,
        }
    }
}

impl fmt::Debug for GenSigner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GenSigner")
            .field("public_key", &self.public_key)
            .field("entity_id", &self.entity_id())
            .finish_non_exhaustive()
    }
}

impl fmt::Display for GenSigner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "GenSigner({})", self.public_key)
    }
}
