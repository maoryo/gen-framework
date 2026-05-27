mod derivation;

use crate::seed::Seed;
use borsh::{BorshDeserialize, BorshSerialize};
use fastcrypto::ed25519::{Ed25519KeyPair, Ed25519PrivateKey, Ed25519PublicKey, Ed25519Signature};
use fastcrypto::error::FastCryptoError;
use fastcrypto::traits::{KeyPair, ToFromBytes, VerifyingKey};
use std::fmt::{self, Debug, Display, Formatter};
use thiserror::Error;
use zeroize::Zeroizing;

pub use derivation::{
    Bip44Account, Bip44AddressIndex, Bip44Change, Bip44CoinType, Bip44Path, Bip44Purpose,
    DEFAULT_BIP44_DERIVATION_PATH, EddsaDerivationError,
};

/// Errors that can occur during EdDSA operations.
#[derive(Error, Debug)]
pub enum EddsaError {
    #[error("Serialization error: {0}")]
    SerializationError(#[source] borsh::io::Error),
    #[error("Deserialization error: {0}")]
    DeserializationError(#[source] FastCryptoError),
    #[error("Verification error: {0}")]
    VerificationError(#[source] FastCryptoError),
    #[error("Invalid key bytes: {0}")]
    InvalidKeyBytes(#[source] FastCryptoError),
    #[error("Hex decode failed: {0}")]
    HexDecodeFailed(#[source] hex::FromHexError),
}

/// `defmt::Format` is gated behind the optional `defmt` feature so the
/// no_std / smart-contract paths through gen-framework do not pull
/// `defmt` in. The wrapped sources (`borsh::io::Error`, `FastCryptoError`,
/// `hex::FromHexError`) are external open-Display types with no
/// closed-set extractor, so each variant emits its message through
/// `defmt::Display2Format`.
#[cfg(feature = "defmt")]
impl defmt::Format for EddsaError {
    fn format(&self, f: defmt::Formatter<'_>) {
        match self {
            Self::SerializationError(e) => {
                defmt::write!(f, "Serialization error: {}", defmt::Display2Format(e))
            }
            Self::DeserializationError(e) => {
                defmt::write!(f, "Deserialization error: {}", defmt::Display2Format(e))
            }
            Self::VerificationError(e) => {
                defmt::write!(f, "Verification error: {}", defmt::Display2Format(e))
            }
            Self::InvalidKeyBytes(e) => {
                defmt::write!(f, "Invalid key bytes: {}", defmt::Display2Format(e))
            }
            Self::HexDecodeFailed(e) => {
                defmt::write!(f, "Hex decode failed: {}", defmt::Display2Format(e))
            }
        }
    }
}

/// A wrapper around an Ed25519 key pair that contains a public and private key.
pub struct EddsaKeyPair {
    public: EddsaPublicKey,
    private: EddsaPrivateKey,
}

impl EddsaKeyPair {
    /// Generates a new random Ed25519 key pair using the process RNG.
    pub fn generate() -> Self {
        let mut rng = secp256k1::rand::thread_rng();
        let ed25519_key_pair = Ed25519KeyPair::generate(&mut rng);
        EddsaKeyPair {
            public: EddsaPublicKey(ed25519_key_pair.public().clone()),
            private: EddsaPrivateKey(ed25519_key_pair.private()),
        }
    }

    /// Returns the private key of the key pair.
    pub fn private(&self) -> &EddsaPrivateKey {
        &self.private
    }

    /// Returns the public key of the key pair.
    pub fn public(&self) -> &EddsaPublicKey {
        &self.public
    }
}

/// Converts an `EddsaPrivateKey` into an `EddsaKeyPair`.
impl From<EddsaPrivateKey> for EddsaKeyPair {
    /// Creates an `EddsaKeyPair` from an `EddsaPrivateKey` by deriving
    /// the corresponding public key.
    ///
    /// # Arguments
    /// * `private` – The `EddsaPrivateKey` to convert into an `EddsaKeyPair`.
    ///
    /// # Returns
    /// An `EddsaKeyPair` containing the public and private keys.
    fn from(private: EddsaPrivateKey) -> Self {
        let public = Ed25519PublicKey::from(&private.0);
        EddsaKeyPair {
            public: EddsaPublicKey(public),
            private: EddsaPrivateKey(private.0),
        }
    }
}

/// Converts an `EddsaKeyPair` into its constituent `(EddsaPrivateKey, EddsaPublicKey)` tuple.
impl From<EddsaKeyPair> for (EddsaPrivateKey, EddsaPublicKey) {
    fn from(keypair: EddsaKeyPair) -> Self {
        (keypair.private, keypair.public)
    }
}

/// A wrapper around a 64-byte EdDSA (Ed25519) signature.
/// Consists of two 32-byte components:
/// - `R`: the compressed Edwards point (nonce)
/// - `s`: the scalar value
///
/// These components are concatenated to form a `[u8; 64]` signature as specified
/// by the Ed25519 standard.
///
/// Typically created by signing a message with a private key, and it can be
/// verified using the corresponding public key.
///
/// # Layout
/// - `0..32` bytes: `R`
/// - `32..64` bytes: `s`
#[derive(Clone, Debug, PartialEq, Eq, Hash, BorshSerialize, BorshDeserialize)]
pub struct EddsaSignature([u8; Self::SIGNATURE_LENGTH_IN_BYTES]);

impl EddsaSignature {
    /// The length in bytes of the `R` & 's' components.
    pub const COMPONENT_LENGTH_IN_BYTES: usize = 32;

    /// The total length in bytes of an Ed25519 signature.
    pub const SIGNATURE_LENGTH_IN_BYTES: usize = Self::COMPONENT_LENGTH_IN_BYTES * 2;

    /// Constructs a signature from its raw 64-byte representation.
    pub fn new(bytes: [u8; Self::SIGNATURE_LENGTH_IN_BYTES]) -> Self {
        Self(bytes)
    }

    /// Returns the signature as a raw 64-byte array.
    pub fn to_bytes(&self) -> [u8; Self::SIGNATURE_LENGTH_IN_BYTES] {
        self.0
    }

    /// Returns the signature as a raw 64-byte array reference.
    pub fn as_bytes(&self) -> &[u8; Self::SIGNATURE_LENGTH_IN_BYTES] {
        &self.0
    }

    /// Returns the `R` component of the EdDSA signature as a [u8; 32] array.
    ///
    /// The `R` value is the first 32 bytes of the signature and represents
    /// the compressed Edwards curve point (nonce) in the Ed25519 signature format.
    ///
    /// # Returns
    /// A `[u8; 32]` array containing the `R` component of the signature.
    pub fn r(&self) -> [u8; EddsaSignature::COMPONENT_LENGTH_IN_BYTES] {
        let mut r = [0u8; EddsaSignature::COMPONENT_LENGTH_IN_BYTES];
        r.copy_from_slice(&self.0[0..EddsaSignature::COMPONENT_LENGTH_IN_BYTES]);
        r
    }

    /// Returns the `s` component of the EdDSA signature as a [u8; 32] array.
    ///
    /// The `s` value is the last 32 bytes of the signature and represents
    /// the scalar part of the Ed25519 signature.
    ///
    /// # Returns
    /// A `[u8; 32]` array containing the `s` component of the signature.
    pub fn s(&self) -> [u8; EddsaSignature::COMPONENT_LENGTH_IN_BYTES] {
        let mut s = [0u8; EddsaSignature::COMPONENT_LENGTH_IN_BYTES];
        s.copy_from_slice(&self.0[EddsaSignature::COMPONENT_LENGTH_IN_BYTES..]);
        s
    }
}

/// A wrapper around an Ed25519 private key for EdDSA signatures.
///
/// Provides a simplified and consistent interface for signing messages and managing
/// key material in EdDSA-based cryptographic operations.
/// It ensures that only properly-sized (32-byte) private keys are used, and it
/// exposes high-level methods like `sign()` and `from_bytes()` for safe usage.
pub struct EddsaPrivateKey(Ed25519PrivateKey);

impl EddsaPrivateKey {
    /// The length of the PrivateKey
    pub const KEY_LENGTH_IN_BYTES: usize = 32;

    /// Generates a new random Ed25519 private key using the process RNG.
    pub fn generate() -> Self {
        EddsaKeyPair::generate().private
    }

    /// Constructs an `EddsaPrivateKey` from a 32-byte array.
    ///
    /// Creates a new `EddsaPrivateKey` by parsing the input byte array as an Ed25519 private
    /// key. The input must be exactly 32 bytes long, corresponding to the expected size of
    /// an Ed25519 private key - otherwise, returns an error.
    ///
    /// # Arguments
    /// * `bytes` – A reference to a `[u8; EddsaPrivateKey::KEY_LENGTH_IN_BYTES]` array containing the raw
    ///   32-byte private key data.
    ///
    /// # Returns
    /// * `Ok(EddsaPrivateKey)` if the bytes are a valid Ed25519 private key.
    /// * `Err(EddsaError)` if the bytes are not exactly 32 bytes or fail validation.
    pub fn from_bytes(
        bytes: &[u8; EddsaPrivateKey::KEY_LENGTH_IN_BYTES],
    ) -> Result<Self, EddsaError> {
        Ok(EddsaPrivateKey(
            Ed25519PrivateKey::from_bytes(bytes).map_err(EddsaError::InvalidKeyBytes)?,
        ))
    }

    /// Converts the `EddsaPrivateKey` to a byte array.
    ///
    /// # Returns
    /// A `[u8; EddsaPrivateKey::KEY_LENGTH_IN_BYTES]` array containing the raw
    /// 32-byte private key data.
    pub fn to_bytes(&self) -> [u8; EddsaPrivateKey::KEY_LENGTH_IN_BYTES] {
        self.0.0.to_bytes()
    }

    /// Returns a reference to the private key as a byte array.
    ///
    /// # Returns
    /// A reference to a `[u8; EddsaPrivateKey::KEY_LENGTH_IN_BYTES]` array containing the raw
    /// 32-byte private key data.
    pub fn as_bytes(&self) -> &[u8; EddsaPrivateKey::KEY_LENGTH_IN_BYTES] {
        self.0.0.as_bytes()
    }

    /// Constructs an `EddsaPrivateKey` from a hex string.
    ///
    /// Creates a new `EddsaPrivateKey` by parsing the input hex string as an Ed25519 private
    /// key.
    ///
    /// # Arguments
    /// * `hex_string` – A reference to a `String` containing the hex encoded private key data.
    ///
    /// # Returns
    /// * `Ok(EddsaPrivateKey)` if the hex string is a valid Ed25519 private key.
    /// * `Err(EddsaError)` if the hex string is not exactly 64 hex characters (32 bytes) or fails validation.
    ///
    /// # Errors
    /// This method can return:
    /// - An error if the hex string is not a valid Ed25519 private key
    pub fn from_hex_string(hex_string: &str) -> Result<Self, EddsaError> {
        let bytes = Zeroizing::new(
            hex::decode(hex_string.trim_start_matches("0x"))
                .map_err(EddsaError::HexDecodeFailed)?,
        );
        Ok(EddsaPrivateKey(
            Ed25519PrivateKey::from_bytes(bytes.as_slice()).map_err(EddsaError::InvalidKeyBytes)?,
        ))
    }

    /// Constructs an `EddsaPrivateKey` from a BIP-39 mnemonic using the default
    /// Gen BIP-44-style path.
    ///
    /// This is the simplest entry point when you want the standard Gen
    /// derivation path [`DEFAULT_BIP44_DERIVATION_PATH`].
    ///
    /// The mnemonic sentence is BIP-39. The default path is BIP-44-style.
    ///
    /// ```ignore
    /// use gen_crypto::eddsa::EddsaPrivateKey;
    ///
    /// let private_key = EddsaPrivateKey::from_mnemonic(
    ///     "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about",
    /// )
    /// .expect("valid mnemonic");
    /// ```
    pub fn from_mnemonic(phrase: &str) -> Result<Self, EddsaDerivationError> {
        Self::from_mnemonic_with_path(phrase, &DEFAULT_BIP44_DERIVATION_PATH)
    }

    /// Constructs an `EddsaPrivateKey` from a BIP-39 mnemonic and a validated
    /// [`Bip44Path`].
    ///
    /// The path must be assembled from the typed BIP-44 segment new-types or use
    /// [`DEFAULT_BIP44_DERIVATION_PATH`].
    pub fn from_mnemonic_with_path(
        phrase: &str,
        path: &Bip44Path,
    ) -> Result<Self, EddsaDerivationError> {
        Self::from_mnemonic_with_passphrase_and_path(phrase, "", path)
    }

    /// Constructs an `EddsaPrivateKey` from raw SLIP-0010 seed bytes and a validated
    /// [`Bip44Path`].
    ///
    /// The seed bytes are passed directly into the SLIP-0010 Ed25519
    /// derivation flow. Callers are responsible for generating these bytes
    /// with a cryptographically secure random source.
    pub fn from_seed_with_path(
        seed_bytes: &Seed,
        path: &Bip44Path,
    ) -> Result<Self, EddsaDerivationError> {
        let path_segments = path.segments();
        let key_bytes = Zeroizing::new(slip10_ed25519::derive_ed25519_private_key(
            seed_bytes.as_bytes().as_slice(),
            &path_segments,
        ));
        Self::from_bytes(&key_bytes).map_err(EddsaDerivationError::InvalidDerivedKey)
    }

    /// Constructs an `EddsaPrivateKey` from a BIP-39 mnemonic, BIP-39
    /// passphrase, and a validated [`Bip44Path`].
    ///
    /// `phrase` must be a full BIP-39 mnemonic sentence.
    ///
    /// `passphrase` is the optional BIP-39 passphrase. Pass `""` when you do not
    /// want to use one.
    ///
    /// The path segments are raw unhardened values; the hardened bit is applied
    /// internally for Ed25519.
    ///
    /// If you want the default Gen derivation path, prefer
    /// [`EddsaPrivateKey::from_mnemonic`] or pass [`DEFAULT_BIP44_DERIVATION_PATH`].
    ///
    /// ```ignore
    /// use gen_crypto::eddsa::{EddsaPrivateKey, DEFAULT_BIP44_DERIVATION_PATH};
    ///
    /// let private_key = EddsaPrivateKey::from_mnemonic_with_passphrase_and_path(
    ///     "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about",
    ///     "my-wallet-passphrase",
    ///     &DEFAULT_BIP44_DERIVATION_PATH,
    /// )
    /// .expect("valid mnemonic");
    /// ```
    ///
    /// ```ignore
    /// use gen_crypto::eddsa::{
    ///     Bip44Account, Bip44AddressIndex, Bip44Change, Bip44CoinType, Bip44Path,
    ///     EddsaPrivateKey,
    /// };
    ///
    /// // Prefer `DEFAULT_BIP44_DERIVATION_PATH` unless you need a non-default path.
    /// let path = Bip44Path::new(
    ///     Bip44CoinType::GEN,
    ///     Bip44Account::ZERO,
    ///     Bip44Change::EXTERNAL,
    ///     Bip44AddressIndex::new(7).expect("valid address index"),
    /// );
    /// let private_key = EddsaPrivateKey::from_mnemonic_with_passphrase_and_path(
    ///     "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about",
    ///     "",
    ///     &path,
    /// )
    /// .expect("valid mnemonic");
    /// ```
    pub fn from_mnemonic_with_passphrase_and_path(
        phrase: &str,
        passphrase: &str,
        path: &Bip44Path,
    ) -> Result<Self, EddsaDerivationError> {
        // TODO(SEC-66): Verify the full EdDSA derivation flow end-to-end.
        let mnemonic =
            bip39::Mnemonic::parse(phrase).map_err(EddsaDerivationError::InvalidMnemonic)?;
        let seed = Zeroizing::new(mnemonic.to_seed(passphrase));
        let path_segments = path.segments();
        let key_bytes = slip10_ed25519::derive_ed25519_private_key(seed.as_slice(), &path_segments);
        Self::from_bytes(&key_bytes).map_err(EddsaDerivationError::InvalidDerivedKey)
    }

    /// Converts the `EddsaPrivateKey` to a hex string.
    ///
    /// # Returns
    /// A `String` containing the hex encoded private key data.
    pub fn to_hex_string(&self) -> String {
        hex::encode(self.to_bytes())
    }

    /// Signs a message using the Ed25519 private key.
    ///
    /// Produces a deterministic EdDSA (Ed25519) signature over the provided message using the
    /// private key encapsulated in this `EddsaPrivateKey`. The result is returned as a 64-byte
    /// `EddsaSignature`, consisting of the concatenated `R` and `s` components.
    ///
    /// # Arguments
    /// * `message_bytes` – A byte slice representing the message to be signed. This message
    ///   can be of any length and will be hashed internally according to the Ed25519 specification.
    ///
    /// # Returns
    /// * An `EddsaSignature` containing the 64-byte signature of the message.
    pub fn sign(&self, message_bytes: &[u8]) -> EddsaSignature {
        let key = &self.0;
        let signature = key.0.sign(message_bytes);
        EddsaSignature::new(signature.to_bytes())
    }

    /// Serializes a value and signs the resulting bytes.
    ///
    /// This method first serializes the provided value using Borsh serialization, then signs
    /// the serialized bytes using the Ed25519 private key.
    ///
    /// # Arguments
    /// * `value` – A reference to a value that implements `BorshSerialize` to be serialized and signed.
    ///
    /// # Returns
    /// * `Ok(EddsaSignature)` containing the 64-byte signature of the serialized value.
    /// * `Err(EddsaError::SerializationError)` if serialization fails.
    ///
    /// # Errors
    /// Returns `EddsaError::SerializationError` if the value cannot be serialized.
    pub fn serialize_and_sign<T: BorshSerialize>(
        &self,
        value: &T,
    ) -> Result<EddsaSignature, EddsaError> {
        let serialized_bytes = borsh::to_vec(value).map_err(EddsaError::SerializationError)?;
        Ok(self.sign(&serialized_bytes))
    }
}

/// A wrapper around an Ed25519 public key for EdDSA signature verification.
///
/// Provides a simplified interface for verifying EdDSA (Ed25519) signatures.
/// It is typically paired with `EddsaPrivateKey` for signing and verifying messages.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct EddsaPublicKey(Ed25519PublicKey);

impl EddsaPublicKey {
    /// The length of the PublicKey
    pub const KEY_LENGTH_IN_BYTES: usize = 32;

    /// Derives an `EddsaPublicKey` from a corresponding `EddsaPrivateKey`.
    ///
    /// Computes and derives the public key associated with the given Ed25519 private key according
    /// to the Ed25519 specification.
    ///
    /// # Arguments
    /// * `private_key` – A reference to the `EddsaPrivateKey` from which to derive the public key.
    ///
    /// # Returns
    /// An `EddsaPublicKey` corresponding to the given private key.
    pub fn from_private_key(private_key: &EddsaPrivateKey) -> Self {
        EddsaPublicKey(Ed25519PublicKey::from(&private_key.0))
    }

    /// Converts the `EddsaPublicKey` to a byte array.
    ///
    /// # Returns
    /// A `[u8; EddsaPublicKey::KEY_LENGTH_IN_BYTES]` array containing the raw
    /// 32-byte public key data.
    pub fn to_bytes(&self) -> [u8; EddsaPublicKey::KEY_LENGTH_IN_BYTES] {
        self.0.0.to_bytes()
    }

    /// Returns a reference to the public key as a byte array.
    ///
    /// # Returns
    /// A reference to a `[u8; EddsaPublicKey::KEY_LENGTH_IN_BYTES]` array containing the raw
    /// 32-byte public key data.
    pub fn as_bytes(&self) -> &[u8; EddsaPublicKey::KEY_LENGTH_IN_BYTES] {
        self.0.0.as_bytes()
    }

    /// Constructs an `EddsaPublicKey` from raw bytes.
    ///
    /// Creates a new `EddsaPublicKey` by parsing the input byte array as an Ed25519 public key.
    ///
    /// # Arguments
    /// * `bytes` – A reference to a `[u8; EddsaPublicKey::KEY_LENGTH_IN_BYTES]` array containing the raw
    ///   32-byte public key data.
    ///
    /// # Returns
    /// * `Ok(EddsaPublicKey)` if the bytes represent a valid Ed25519 public key.
    /// * `Err(EddsaError)` if the bytes fail Ed25519 validation.
    ///
    /// # Errors
    /// This method can return:
    /// - An error if the bytes are not a valid Ed25519 public key
    pub fn from_bytes(
        bytes: &[u8; EddsaPublicKey::KEY_LENGTH_IN_BYTES],
    ) -> Result<Self, EddsaError> {
        Ok(EddsaPublicKey(
            Ed25519PublicKey::from_bytes(bytes).map_err(EddsaError::InvalidKeyBytes)?,
        ))
    }

    /// Constructs an `EddsaPublicKey` from a hex string.
    ///
    /// Creates a new `EddsaPublicKey` by parsing the input hex string as an Ed25519 public
    /// key.
    ///
    /// # Arguments
    /// * `hex_string` – A reference to a `String` containing the hex encoded public key data.
    ///
    /// # Returns
    /// * `Ok(EddsaPublicKey)` if the hex string is a valid Ed25519 public key.
    /// * `Err(EddsaError)` if the hex string is not exactly 64 hex characters (32 bytes) or fails validation.
    ///
    /// # Errors
    /// This method can return:
    /// - An error if the hex string is not a valid Ed25519 public key
    pub fn from_hex_string(hex_string: &str) -> Result<Self, EddsaError> {
        let bytes = hex::decode(hex_string.trim_start_matches("0x"))
            .map_err(EddsaError::HexDecodeFailed)?;
        Ok(EddsaPublicKey(
            Ed25519PublicKey::from_bytes(&bytes).map_err(EddsaError::InvalidKeyBytes)?,
        ))
    }

    /// Converts the `EddsaPublicKey` to a hex string.
    ///
    /// # Returns
    /// A `String` containing the hex encoded public key data.
    pub fn to_hex_string(&self) -> String {
        hex::encode(self.to_bytes())
    }

    /// Verifies an EdDSA (Ed25519) signature against a message using the public key.
    ///
    /// Checks whether the provided `EddsaSignature` is valid for the given `message` using
    /// the `EddsaPublicKey`.
    ///
    /// # Arguments
    /// * `message` - The original message that was signed, as a byte slice.
    /// * `signature` - The `EddsaSignature` to verify against the message and this public key.
    ///
    /// # Returns
    /// * `Ok(())` if the signature is valid.
    /// * `Err(EddsaError::DeserializationError)` if deserialization fails.
    /// * `Err(EddsaError::VerificationError)` if the signature is invalid.
    ///
    /// # Errors
    /// This method can return:
    /// - `EddsaError::DeserializationError` if code fails to deserialize signature byte array into underlying cryptography library abstraction.
    /// - `EddsaError::VerificationError` if the signature is different from the output of applying the private key corresponding to this public key to the message.
    pub fn verify(&self, message: &[u8], signature: &EddsaSignature) -> Result<(), EddsaError> {
        let ed25519_signature = Ed25519Signature::from_bytes(signature.as_bytes())
            .map_err(EddsaError::DeserializationError)?;
        self.0
            .verify(message, &ed25519_signature)
            .map_err(EddsaError::VerificationError)?;
        Ok(())
    }

    /// Serializes a value and verifies the signature against the resulting bytes.
    ///
    /// This method first serializes the provided value using Borsh serialization, then verifies
    /// the signature against the serialized bytes using the Ed25519 public key.
    ///
    /// # Arguments
    /// * `value` – A reference to a value that implements `BorshSerialize` to be serialized and verified.
    /// * `signature` – The signature to verify against the serialized value.
    ///
    /// # Returns
    /// * `Ok(())` if the signature is valid for the serialized value.
    /// * `Err(EddsaError::SerializationError)` if serialization fails.
    /// * `Err(EddsaError::DeserializationError)` if code fails to deserialize signature byte array into underlying cryptography library abstraction.
    /// * `Err(EddsaError::VerificationError)` if the signature is different from the output of applying the private key corresponding to this public key to the message.
    ///
    /// # Errors
    /// Returns `EddsaError::SerializationError` if the value cannot be serialized.
    /// Returns `EddsaError::DeserializationError` if code fails to deserialize signature byte array into underlying cryptography library abstraction.
    /// Returns `EddsaError::VerificationError` if the signature is different from the output of applying the private key corresponding to this public key to the message.
    pub fn serialize_and_verify<T: BorshSerialize>(
        &self,
        value: &T,
        signature: &EddsaSignature,
    ) -> Result<(), EddsaError> {
        let serialized_bytes = borsh::to_vec(value).map_err(EddsaError::SerializationError)?;
        self.verify(&serialized_bytes, signature)
    }
}

impl Debug for EddsaPublicKey {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.debug_struct("EddsaPublicKey")
            .field("eddsa_public_key", &self.to_hex_string())
            .finish()
    }
}

impl Display for EddsaPublicKey {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.to_hex_string())
    }
}

impl BorshSerialize for EddsaPublicKey {
    fn serialize<W: std::io::Write>(&self, writer: &mut W) -> std::io::Result<()> {
        let bytes = self.to_bytes();
        BorshSerialize::serialize(&bytes, writer)
    }
}

impl BorshDeserialize for EddsaPublicKey {
    fn deserialize_reader<R: std::io::Read>(reader: &mut R) -> std::io::Result<Self> {
        let bytes: [u8; EddsaPublicKey::KEY_LENGTH_IN_BYTES] =
            BorshDeserialize::deserialize_reader(reader)?;
        EddsaPublicKey::from_bytes(&bytes)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::seed::SEED_LENGTH_IN_BYTES;
    use ed25519_dalek::{Signature, SigningKey, ed25519::signature::SignerMut};
    use googletest::prelude::*;
    use rand::{RngCore, SeedableRng, rngs::StdRng};
    use rstest::rstest;

    #[derive(BorshSerialize)]
    struct TestStruct {
        number: u64,
        text: String,
    }

    impl TestStruct {
        fn create_with_hardcoded_values() -> Self {
            Self {
                number: 42,
                text: "Hello, world!".to_string(),
            }
        }
    }

    const TEST_MNEMONIC: &str = "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";

    fn bip44_path(account: u32, change: u32, address_index: u32) -> Bip44Path {
        Bip44Path::new(
            Bip44CoinType::GEN,
            Bip44Account::new(account).expect("valid account"),
            Bip44Change::new(change).expect("valid change"),
            Bip44AddressIndex::new(address_index).expect("valid address index"),
        )
    }

    #[test]
    fn test_eddsa_sign_and_verify_success() {
        let mut rng = StdRng::seed_from_u64(836);

        // generate random key pair
        let mut random_eddsa_private_key_bytes = [0u8; EddsaPrivateKey::KEY_LENGTH_IN_BYTES];
        rng.fill_bytes(&mut random_eddsa_private_key_bytes);
        let private_key = EddsaPrivateKey::from_bytes(&random_eddsa_private_key_bytes).unwrap();
        let public_key = EddsaPublicKey::from_private_key(&private_key);

        // generated random message (of length 200 bytes)
        let mut random_message_bytes = [0u8; 200];
        rng.fill_bytes(&mut random_message_bytes);

        // sign the random message
        let signature = private_key.sign(&random_message_bytes);

        // verify the message with the public key & signature
        let verified = public_key.verify(&random_message_bytes, &signature);
        assert!(verified.is_ok());
    }

    #[test]
    fn test_eddsa_sign_and_verify_fail_on_unmatched_message() {
        let mut rng = StdRng::seed_from_u64(836);

        // generate random key pair
        let mut random_eddsa_private_key_bytes = [0u8; EddsaPrivateKey::KEY_LENGTH_IN_BYTES];
        rng.fill_bytes(&mut random_eddsa_private_key_bytes);
        let private_key = EddsaPrivateKey::from_bytes(&random_eddsa_private_key_bytes).unwrap();
        let public_key = EddsaPublicKey::from_private_key(&private_key);

        // generated random message (of length 200 bytes)
        let mut signed_message_bytes = [0u8; 200];
        rng.fill_bytes(&mut signed_message_bytes);

        // sign the random message
        let signature = private_key.sign(&signed_message_bytes);

        // make sure the verification fails on a different message, same signature
        let mut different_message_bytes = [0u8; 200];
        rng.fill_bytes(&mut different_message_bytes);
        let failed_different_message = public_key.verify(&different_message_bytes, &signature);
        assert!(failed_different_message.is_err());
    }

    #[test]
    fn test_eddsa_sign_and_verify_fail_on_different_private_key() {
        let mut rng = StdRng::seed_from_u64(836);

        // generate random key pair
        let mut random_eddsa_private_key_bytes = [0u8; EddsaPrivateKey::KEY_LENGTH_IN_BYTES];
        rng.fill_bytes(&mut random_eddsa_private_key_bytes);
        let private_key = EddsaPrivateKey::from_bytes(&random_eddsa_private_key_bytes).unwrap();
        let public_key = EddsaPublicKey::from_private_key(&private_key);

        // generated random message (of length 200 bytes)
        let mut random_message_bytes = [0u8; 200];
        rng.fill_bytes(&mut random_message_bytes);

        // make sure the verification fails on a not-matching pair (different private key)
        let mut different_private_key_bytes = [0u8; EddsaPrivateKey::KEY_LENGTH_IN_BYTES];
        rng.fill_bytes(&mut different_private_key_bytes);
        let different_private_key =
            EddsaPrivateKey::from_bytes(&different_private_key_bytes).unwrap();
        let different_private_key_signature = different_private_key.sign(&random_message_bytes);
        let failed_on_different_private_key_sign =
            public_key.verify(&random_message_bytes, &different_private_key_signature);
        assert!(failed_on_different_private_key_sign.is_err());
    }

    #[test]
    fn test_eddsa_sign_and_verify_fail_on_different_public_key() {
        let mut rng = StdRng::seed_from_u64(836);

        // generate random key pair
        let mut random_eddsa_private_key_bytes = [0u8; EddsaPrivateKey::KEY_LENGTH_IN_BYTES];
        rng.fill_bytes(&mut random_eddsa_private_key_bytes);
        let private_key = EddsaPrivateKey::from_bytes(&random_eddsa_private_key_bytes).unwrap();

        // generated random message (of length 200 bytes)
        let mut random_message_bytes = [0u8; 200];
        rng.fill_bytes(&mut random_message_bytes);

        // sign the random message
        let signature = private_key.sign(&random_message_bytes);

        // make sure the verification fails on a not-matching pair (different public key)
        let mut different_private_key_for_different_public_key_bytes =
            [0u8; EddsaPrivateKey::KEY_LENGTH_IN_BYTES];
        rng.fill_bytes(&mut different_private_key_for_different_public_key_bytes);
        let different_public_key = EddsaPublicKey::from_private_key(
            &EddsaPrivateKey::from_bytes(&different_private_key_for_different_public_key_bytes)
                .unwrap(),
        );
        let failed_on_different_public_key_verify =
            different_public_key.verify(&random_message_bytes, &signature);
        assert!(failed_on_different_public_key_verify.is_err());
    }

    #[test]
    fn test_r_and_s_extraction() {
        // Define clear, separate byte values for R and s
        let r_bytes = [0xAAu8; EddsaSignature::COMPONENT_LENGTH_IN_BYTES]; // e.g., all 0xAA
        let s_bytes = [0xBBu8; EddsaSignature::COMPONENT_LENGTH_IN_BYTES]; // e.g., all 0xBB

        // Concatenate R and s into a single signature
        let mut signature_bytes = [0u8; EddsaSignature::SIGNATURE_LENGTH_IN_BYTES];
        signature_bytes[..EddsaSignature::COMPONENT_LENGTH_IN_BYTES].copy_from_slice(&r_bytes);
        signature_bytes[EddsaSignature::COMPONENT_LENGTH_IN_BYTES..].copy_from_slice(&s_bytes);

        // Create the EddsaSignature instance
        let signature = EddsaSignature::new(signature_bytes);

        // Verify r() and s()
        assert_eq!(
            signature.r(),
            r_bytes,
            "R component does not match expected value"
        );
        assert_eq!(
            signature.s(),
            s_bytes,
            "s component does not match expected value"
        );
    }

    #[test]
    fn test_eddsa_fastcrypto_vs_ed25519_dalek() {
        let mut rng = StdRng::seed_from_u64(836);

        // generated random message (of length 200 bytes) for both scenarios
        let mut random_message_bytes = [0u8; 200];
        rng.fill_bytes(&mut random_message_bytes);

        // and the same random bytes to be used as private key bytes in a raw form for both scenarios
        let mut random_eddsa_private_key_bytes = [0u8; EddsaPrivateKey::KEY_LENGTH_IN_BYTES];
        rng.fill_bytes(&mut random_eddsa_private_key_bytes);

        // generate our own (fastcrypto crate wrapped) private key and sign the random message
        let our_private_key = EddsaPrivateKey::from_bytes(&random_eddsa_private_key_bytes).unwrap();
        let our_signature = our_private_key.sign(&random_message_bytes);

        // generate other crate (ed25519-dalek) private key from the same raw bytes and sign the same random message
        let mut other_keypair: SigningKey = SigningKey::from_bytes(&random_eddsa_private_key_bytes);
        let other_signature: Signature = other_keypair.sign(&random_message_bytes);

        // compare both signature output as raw bytes and expect equality
        assert_eq!(our_signature.to_bytes(), other_signature.to_bytes());
    }

    #[test]
    fn from_mnemonic_uses_default_bip44_derivation_path() {
        let derived_with_default = EddsaPrivateKey::from_mnemonic(TEST_MNEMONIC).expect("default");
        let derived_with_explicit =
            EddsaPrivateKey::from_mnemonic_with_path(TEST_MNEMONIC, &DEFAULT_BIP44_DERIVATION_PATH)
                .expect("explicit default");

        assert_eq!(
            derived_with_default.to_bytes(),
            derived_with_explicit.to_bytes()
        );
    }

    #[test]
    fn different_paths_yield_different_keys() {
        let key0 = EddsaPrivateKey::from_mnemonic_with_path(TEST_MNEMONIC, &bip44_path(0, 0, 0))
            .expect("path 0");
        let key1 = EddsaPrivateKey::from_mnemonic_with_path(TEST_MNEMONIC, &bip44_path(0, 0, 1))
            .expect("path 1");
        let key2 = EddsaPrivateKey::from_mnemonic_with_path(TEST_MNEMONIC, &bip44_path(1, 0, 0))
            .expect("path 2");

        assert_ne!(key0.to_bytes(), key1.to_bytes());
        assert_ne!(key0.to_bytes(), key2.to_bytes());
        assert_ne!(key1.to_bytes(), key2.to_bytes());
    }

    #[test]
    fn same_mnemonic_same_path_is_deterministic() {
        let path = bip44_path(0, 0, 0);
        let key1 = EddsaPrivateKey::from_mnemonic_with_path(TEST_MNEMONIC, &path)
            .expect("first derivation");
        let key2 = EddsaPrivateKey::from_mnemonic_with_path(TEST_MNEMONIC, &path)
            .expect("second derivation");

        assert_eq!(key1.to_bytes(), key2.to_bytes());
    }

    #[test]
    fn same_slip10_seed_same_path_is_deterministic() {
        let seed_bytes = Seed::new([0x42u8; SEED_LENGTH_IN_BYTES]);
        let path = bip44_path(0, 0, 0);
        let key1 =
            EddsaPrivateKey::from_seed_with_path(&seed_bytes, &path).expect("first derivation");
        let key2 =
            EddsaPrivateKey::from_seed_with_path(&seed_bytes, &path).expect("second derivation");

        assert_eq!(key1.to_bytes(), key2.to_bytes());
    }

    #[test]
    fn slip10_seed_path_changes_derived_key_material() {
        let seed_bytes = Seed::new([0x42u8; SEED_LENGTH_IN_BYTES]);
        let key0 = EddsaPrivateKey::from_seed_with_path(&seed_bytes, &bip44_path(0, 0, 0))
            .expect("path 0");
        let key1 = EddsaPrivateKey::from_seed_with_path(&seed_bytes, &bip44_path(0, 0, 1))
            .expect("path 1");

        assert_ne!(key0.to_bytes(), key1.to_bytes());
    }

    #[test]
    fn passphrase_changes_derived_key_material() {
        let without_passphrase = EddsaPrivateKey::from_mnemonic_with_passphrase_and_path(
            TEST_MNEMONIC,
            "",
            &DEFAULT_BIP44_DERIVATION_PATH,
        )
        .expect("without passphrase");
        let with_passphrase = EddsaPrivateKey::from_mnemonic_with_passphrase_and_path(
            TEST_MNEMONIC,
            "gen-passphrase",
            &DEFAULT_BIP44_DERIVATION_PATH,
        )
        .expect("with passphrase");

        assert_ne!(without_passphrase.to_bytes(), with_passphrase.to_bytes());
    }

    #[rstest]
    #[case(TEST_MNEMONIC, "", bip44_path(0, 0, 0))]
    #[case(TEST_MNEMONIC, "", bip44_path(0, 0, 1))]
    #[case(TEST_MNEMONIC, "", bip44_path(1, 0, 0))]
    #[case(TEST_MNEMONIC, "gen-passphrase", bip44_path(0, 0, 0))]
    #[case(
        "zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo wrong",
        "",
        bip44_path(0, 0, 0)
    )]
    #[case(
        "zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo wrong",
        "secret",
        bip44_path(0, 0, 0)
    )]
    fn from_mnemonic_with_passphrase_and_path_matches_standalone_derivation(
        #[case] mnemonic: &str,
        #[case] passphrase: &str,
        #[case] path: Bip44Path,
    ) {
        let standalone_seed = bip39::Mnemonic::parse(mnemonic)
            .expect("valid mnemonic")
            .to_seed(passphrase);
        let path_segments = path.segments();
        let standalone_key_bytes =
            slip10_ed25519::derive_ed25519_private_key(&standalone_seed, &path_segments);
        let standalone_key =
            EddsaPrivateKey::from_bytes(&standalone_key_bytes).expect("valid key bytes");

        let api_key =
            EddsaPrivateKey::from_mnemonic_with_passphrase_and_path(mnemonic, passphrase, &path)
                .expect("derivation failed");

        assert_eq!(
            standalone_key.to_bytes(),
            api_key.to_bytes(),
            "mismatch for passphrase={passphrase:?}, path={path:?}"
        );
    }

    #[test]
    fn pinned_bip39_seed_and_default_path_derivation() {
        let expected_seed = "5eb00bbddcf069084889a8ab9155568165f5c453ccb85e70811aaed6f6da5fc19a5ac40b389cd370d086206dec8aa6c43daea6690f20ad3d8d48b2d2ce9e38e4";
        let seed = bip39::Mnemonic::parse(TEST_MNEMONIC)
            .expect("valid mnemonic")
            .to_seed("");
        assert_eq!(hex::encode(seed), expected_seed, "BIP-39 seed mismatch");

        let expected_private_key =
            "6a90cfe7cbca0d933cd40822d3377ed9977183cd2659cfe3cd13c8497028d308";
        let api_key =
            EddsaPrivateKey::from_mnemonic_with_path(TEST_MNEMONIC, &DEFAULT_BIP44_DERIVATION_PATH)
                .expect("derivation failed");

        assert_eq!(
            hex::encode(api_key.to_bytes()),
            expected_private_key,
            "default-path private key mismatch"
        );
    }

    // --- EddsaPrivateKey tests ---
    #[rstest]
    #[case([0x12, 0x34, 0x56, 0x78, 0x9A, 0xBC, 0xDE, 0xF0, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xAA, 0xBB, 0xCC, 0xDD, 0xEE, 0xFF, 0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08], "123456789abcdef0112233445566778899aabbccddeeff000102030405060708")]
    fn test_privatekey_from_hex_string_and_to_hex_string(
        #[case] bytes: [u8; EddsaPrivateKey::KEY_LENGTH_IN_BYTES],
        #[case] expected_hex: &str,
    ) {
        let key = EddsaPrivateKey::from_hex_string(expected_hex).unwrap();
        assert_eq!(key.to_bytes(), bytes);
        assert_eq!(key.to_hex_string(), expected_hex);
    }

    #[rstest]
    #[case(
        "123456789abcdef0112233445566778899aabbccddeeff000102030405060708",
        true
    )] // valid without 0x
    #[case(
        "0x123456789abcdef0112233445566778899aabbccddeeff000102030405060708",
        true
    )] // valid with 0x
    #[case("deadbeef", false)] // too short without 0x
    #[case("0xdeadbeef", false)] // too short with 0x
    #[case("", false)] // empty
    #[case("0x", false)] // empty with 0x
    #[case(
        "123456789abcdef0112233445566778899aabbccddeeff0001020304050607",
        false
    )] // 63 chars without 0x
    #[case(
        "0x123456789abcdef0112233445566778899aabbccddeeff0001020304050607",
        false
    )] // 63 chars with 0x
    #[case(
        "123456789abcdef0112233445566778899aabbccddeeff0001020304050607011",
        false
    )] // 66 chars without 0x
    #[case(
        "0x123456789abcdef0112233445566778899aabbccddeeff0001020304050607011",
        false
    )] // 66 chars with 0x
    #[case("invalid_hex_string_with_non_hex_chars", false)] // invalid chars without 0x
    #[case(
        "0X123456789abcdef0112233445566778899aabbccddeeff000102030405060708",
        false
    )] // uppercase 0X
    fn test_privatekey_from_hex_string_with_prefix(
        #[case] hex: &str,
        #[case] should_succeed: bool,
    ) {
        let result = EddsaPrivateKey::from_hex_string(hex);
        if should_succeed {
            assert!(result.is_ok(), "Expected success for hex: {hex}");
        } else {
            assert!(result.is_err(), "Expected error for hex: {hex}");
        }
    }

    #[rstest]
    #[case([0xCDu8; EddsaPrivateKey::KEY_LENGTH_IN_BYTES])]
    fn test_privatekey_to_bytes_and_as_bytes(
        #[case] bytes: [u8; EddsaPrivateKey::KEY_LENGTH_IN_BYTES],
    ) {
        let key = EddsaPrivateKey::from_bytes(&bytes).unwrap();
        assert_eq!(key.to_bytes(), bytes);
        assert_eq!(key.as_bytes(), &bytes);
    }

    // --- EddsaPublicKey tests ---
    #[rstest]
    #[case([0x11u8; EddsaPrivateKey::KEY_LENGTH_IN_BYTES])]
    fn test_public_key_from_hex_string_and_to_hex_string(
        #[case] priv_bytes: [u8; EddsaPrivateKey::KEY_LENGTH_IN_BYTES],
    ) {
        let priv_key = EddsaPrivateKey::from_bytes(&priv_bytes).unwrap();
        let pub_key_from_private = EddsaPublicKey::from_private_key(&priv_key);
        let pub_key_hex = pub_key_from_private.to_hex_string();
        let pub_key_from_hex = EddsaPublicKey::from_hex_string(&pub_key_hex).unwrap();
        assert_eq!(pub_key_from_private.to_bytes(), pub_key_from_hex.to_bytes());
        assert_eq!(pub_key_from_hex.to_hex_string(), pub_key_hex);
    }

    #[rstest]
    #[case(
        "d04ab232742bb4ab3a1368bd4615e4e6d0224ab71a016baf8520a332c9778737",
        true
    )] // valid without 0x
    #[case(
        "0xd04ab232742bb4ab3a1368bd4615e4e6d0224ab71a016baf8520a332c9778737",
        true
    )] // valid with 0x
    #[case("cafebabe", false)] // too short without 0x
    #[case("0xcafebabe", false)] // too short with 0x
    #[case("", false)] // empty
    #[case("0x", false)] // empty with 0x
    #[case(
        "123456789abcdef0112233445566778899aabbccddeeff0001020304050607",
        false
    )] // 63 chars without 0x
    #[case(
        "0x123456789abcdef0112233445566778899aabbccddeeff0001020304050607",
        false
    )] // 63 chars with 0x
    #[case(
        "123456789abcdef0112233445566778899aabbccddeeff000102030405060709",
        false
    )] // 65 chars without 0x
    #[case(
        "0x123456789abcdef0112233445566778899aabbccddeeff000102030405060709",
        false
    )] // 65 chars with 0x
    #[case("invalid_hex_string_with_non_hex_chars", false)] // invalid chars without 0x
    #[case(
        "0Xd04ab232742bb4ab3a1368bd4615e4e6d0224ab71a016baf8520a332c9778737",
        false
    )] // uppercase 0X
    fn test_public_key_from_hex_string_with_prefix(
        #[case] hex: &str,
        #[case] should_succeed: bool,
    ) {
        let result = EddsaPublicKey::from_hex_string(hex);
        if should_succeed {
            assert!(result.is_ok(), "Expected success for hex: {hex}");
        } else {
            assert!(result.is_err(), "Expected error for hex: {hex}");
        }
    }

    #[rstest]
    #[case([0x22u8; EddsaPrivateKey::KEY_LENGTH_IN_BYTES])]
    fn test_public_key_to_bytes_and_as_bytes(
        #[case] priv_bytes: [u8; EddsaPrivateKey::KEY_LENGTH_IN_BYTES],
    ) {
        let priv_key = EddsaPrivateKey::from_bytes(&priv_bytes).unwrap();
        let pub_key = EddsaPublicKey::from_private_key(&priv_key);
        let bytes = pub_key.to_bytes();
        assert_eq!(pub_key.as_bytes(), &bytes);
    }

    #[rstest]
    #[case([0x33u8; EddsaPrivateKey::KEY_LENGTH_IN_BYTES])]
    fn test_public_key_from_bytes_sanity(
        #[case] priv_bytes: [u8; EddsaPrivateKey::KEY_LENGTH_IN_BYTES],
    ) {
        // Generate a public key from private key
        let priv_key = EddsaPrivateKey::from_bytes(&priv_bytes).unwrap();
        let pub_key_from_private = EddsaPublicKey::from_private_key(&priv_key);
        let pub_key_bytes = pub_key_from_private.to_bytes();

        // Test from_bytes method
        let pub_key_from_bytes = EddsaPublicKey::from_bytes(&pub_key_bytes).unwrap();

        // Verify round-trip consistency
        assert_eq!(
            pub_key_from_private.to_bytes(),
            pub_key_from_bytes.to_bytes()
        );

        // Test that both keys can verify the same signature
        let test_message = b"test message for from_bytes sanity";
        let signature = priv_key.sign(test_message);

        let verify_from_private = pub_key_from_private.verify(test_message, &signature);
        let verify_from_bytes = pub_key_from_bytes.verify(test_message, &signature);

        assert!(
            verify_from_private.is_ok(),
            "Public key from private should verify signature"
        );
        assert!(
            verify_from_bytes.is_ok(),
            "Public key from bytes should verify signature"
        );
    }

    // --- EddsaKeyPair tests ---
    #[test]
    fn test_keypair_generate() {
        let keypair = EddsaKeyPair::generate();
        assert_eq!(
            keypair.public().to_bytes().len(),
            EddsaPublicKey::KEY_LENGTH_IN_BYTES
        );
        assert_eq!(
            keypair.private().to_bytes().len(),
            EddsaPrivateKey::KEY_LENGTH_IN_BYTES
        );
    }

    #[rstest]
    #[case([0x33u8; EddsaPrivateKey::KEY_LENGTH_IN_BYTES])]
    fn test_keypair_from_privatekey(
        #[case] priv_bytes: [u8; EddsaPrivateKey::KEY_LENGTH_IN_BYTES],
    ) {
        let priv_key = EddsaPrivateKey::from_bytes(&priv_bytes).unwrap();
        let expected_pub = EddsaPublicKey::from_private_key(&priv_key);
        let keypair: EddsaKeyPair = priv_key.into();

        assert_eq!(keypair.private().to_bytes(), priv_bytes);
        assert_eq!(keypair.public().to_bytes(), expected_pub.to_bytes());
    }

    #[test]
    fn test_keypair_into_private_public_tuple() {
        let keypair = EddsaKeyPair::generate();
        let original_private_bytes = keypair.private().to_bytes();
        let original_public_bytes = keypair.public().to_bytes();

        let message = b"I am constant as the Northern Star";
        let signature_before = keypair.private().sign(message);

        let (private_key, public_key): (EddsaPrivateKey, EddsaPublicKey) = keypair.into();

        assert_eq!(private_key.to_bytes(), original_private_bytes);
        assert_eq!(public_key.to_bytes(), original_public_bytes);

        let signature_after = private_key.sign(message);

        assert_eq!(signature_before.r(), signature_after.r());
        assert_eq!(signature_before.s(), signature_after.s());

        assert!(public_key.verify(message, &signature_after).is_ok());
    }

    #[test]
    fn test_keypair_serialization_deserialization() {
        // Generate a random keypair
        let original_keypair = EddsaKeyPair::generate();

        // Serialize components using to_hex_string
        let private_key_hex = original_keypair.private().to_hex_string();
        let public_key_hex = original_keypair.public().to_hex_string();

        // Deserialize components using from_hex_string
        let deserialized_private_key = EddsaPrivateKey::from_hex_string(&private_key_hex).unwrap();
        let deserialized_public_key = EddsaPublicKey::from_hex_string(&public_key_hex).unwrap();

        // Create a new keypair from the deserialized components
        let deserialized_keypair = EddsaKeyPair {
            public: deserialized_public_key,
            private: deserialized_private_key,
        };

        // Verify that the original and deserialized key-pairs are identical
        assert_eq!(
            original_keypair.private().to_bytes(),
            deserialized_keypair.private().to_bytes(),
            "Private keys should be identical after serialization/deserialization"
        );
        assert_eq!(
            original_keypair.public().to_bytes(),
            deserialized_keypair.public().to_bytes(),
            "Public keys should be identical after serialization/deserialization"
        );

        // Test that the deserialized keypair can still verify messages signed by the original keypair
        let test_message = b"test message for verification";
        let signature = original_keypair.private().sign(test_message);
        let verification_result = deserialized_keypair
            .public()
            .verify(test_message, &signature);
        assert!(
            verification_result.is_ok(),
            "Deserialized keypair should still be able to sign and verify"
        );
    }

    #[test]
    fn test_serialize_and_sign_serialize_and_verify() {
        let keypair = EddsaKeyPair::generate();
        let test_data = TestStruct::create_with_hardcoded_values();

        // Sign the struct using serialize_and_sign
        let signature = keypair.private().serialize_and_sign(&test_data).unwrap();

        // Verify the signature using serialize_and_verify
        let actual = keypair
            .public()
            .serialize_and_verify(&test_data, &signature)
            .is_ok();
        assert!(actual);
    }

    #[test]
    fn test_serialize_and_verify_with_corrupted_signature() {
        let keypair = EddsaKeyPair::generate();
        let test_data = TestStruct::create_with_hardcoded_values();

        let signature = keypair.private().serialize_and_sign(&test_data).unwrap();

        let mut signature_bytes = borsh::to_vec(&signature).unwrap();
        signature_bytes[0] ^= 0xFF; // Corrupt the first byte
        let corrupted_signature: EddsaSignature = borsh::from_slice(&signature_bytes).unwrap();

        // Verify with the corrupted signature - should return VerificationError
        let result = keypair
            .public()
            .serialize_and_verify(&test_data, &corrupted_signature);

        assert_that!(result, err(pat!(EddsaError::VerificationError(_))));
    }

    #[test]
    fn test_serialize_and_sign_produces_different_signatures_for_different_keys() {
        let keypair1 = EddsaKeyPair::generate();
        let keypair2 = EddsaKeyPair::generate();
        let test_data = TestStruct::create_with_hardcoded_values();

        let signature1 = keypair1.private().serialize_and_sign(&test_data).unwrap();
        let signature2 = keypair2.private().serialize_and_sign(&test_data).unwrap();

        assert_ne!(signature1.r(), signature2.r());
        assert_ne!(signature1.s(), signature2.s());
    }

    #[test]
    fn test_serialize_and_verify_with_different_public_key() {
        let keypair1 = EddsaKeyPair::generate();
        let keypair2 = EddsaKeyPair::generate();
        let test_data = TestStruct::create_with_hardcoded_values();

        let signature = keypair1.private().serialize_and_sign(&test_data).unwrap();

        let result1 = keypair1
            .public()
            .serialize_and_verify(&test_data, &signature);
        assert!(result1.is_ok());

        let result2 = keypair2
            .public()
            .serialize_and_verify(&test_data, &signature);
        assert_that!(result2, err(pat!(EddsaError::VerificationError(_))));
    }

    // --- Error variant tests ---

    #[test]
    fn private_key_from_bytes_with_wrong_length_returns_invalid_key_bytes() {
        // Ed25519 rejects certain byte patterns; use a slice that's too short via from_bytes
        // by going through from_hex_string with wrong-length hex
        let short_hex = "deadbeef";

        let result = EddsaPrivateKey::from_hex_string(short_hex).map(|_| ());

        assert_that!(result, err(pat!(EddsaError::InvalidKeyBytes(_))));
    }

    #[test]
    fn private_key_from_hex_string_with_invalid_hex_returns_hex_decode_failed() {
        let invalid_hex = "zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz";

        let result = EddsaPrivateKey::from_hex_string(invalid_hex).map(|_| ());

        assert_that!(result, err(pat!(EddsaError::HexDecodeFailed(_))));
    }

    #[test]
    fn public_key_from_hex_string_with_invalid_hex_returns_hex_decode_failed() {
        let invalid_hex = "gggggggggggggggggggggggggggggggggggggggggggggggggggggggggggggggg";

        let result = EddsaPublicKey::from_hex_string(invalid_hex).map(|_| ());

        assert_that!(result, err(pat!(EddsaError::HexDecodeFailed(_))));
    }

    #[test]
    fn public_key_from_hex_string_with_wrong_length_returns_invalid_key_bytes() {
        // Valid hex but wrong length for a public key
        let short_hex = "00112233";

        let result = EddsaPublicKey::from_hex_string(short_hex).map(|_| ());

        assert_that!(result, err(pat!(EddsaError::InvalidKeyBytes(_))));
    }

    #[test]
    fn borsh_roundtrip_eddsa_public_key() {
        let keypair = EddsaKeyPair::generate();
        let original = keypair.public().clone();

        let bytes = borsh::to_vec(&original).expect("serialize");
        assert_eq!(bytes.len(), EddsaPublicKey::KEY_LENGTH_IN_BYTES);

        let decoded: EddsaPublicKey = borsh::from_slice(&bytes).expect("deserialize");
        assert_eq!(decoded, original);
    }
}
