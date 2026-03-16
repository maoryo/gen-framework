use std::sync::LazyLock;

use secp256k1::{
    Message, PublicKey, Secp256k1, SecretKey,
    ecdsa::{RecoverableSignature, RecoveryId},
};
use thiserror::Error;
use vm_primitives::{H160, H256};

use crate::keccak256::keccak256;

/// Errors that can occur during ECDSA operations.
#[derive(Error, Debug)]
pub enum EcdsaError {
    #[error("Invalid key bytes: {0}")]
    InvalidKeyBytes(#[source] secp256k1::Error),
    #[error("Recovery failed: {0}")]
    RecoveryFailed(#[source] secp256k1::Error),
}

/* The secp256k1 crate documentation states that creating this context is expensive and
 * recommends creating it once and reusing it */
static SECP256K1_CONTEXT: LazyLock<Secp256k1<secp256k1::All>> = LazyLock::new(Secp256k1::new);

/// An ECDSA signature with a recovery ID.
///
/// Represents a raw ECDSA signature, consisting of two main components:
/// - `bytes`: A 64-byte array representing the concatenated `r` and `s` values of the signature.
/// - `recovery_id`: A `u64`, typically valued 0 or 1, that may be used to recover the public key
///   from the signature (e.g., in Ethereum or other systems using compact signatures with recovery).
///
/// The `recovery_id` is not part of standard ECDSA, but is commonly used in contexts where
/// public key recovery from a signature is required. Consumers of this struct should be aware
/// of the format expectations (e.g., `bytes` as `[r || s]`, 32 bytes each).
///
/// # Fields
/// - `recovery_id`: Publicly accessible. Useful for signature schemes that support recovery.
/// - `bytes`: Internal signature bytes in the format `[r || s]` (not publicly exposed).
pub struct EcdsaSignature {
    /// The recovery ID, typically 0 or 1, used to recover the public key from the signature.
    pub recovery_id: u64,
    bytes: [u8; EcdsaSignature::SIGNATURE_LENGTH_IN_BYTES],
}

impl EcdsaSignature {
    /// The length in bytes of each ECDSA component (`r` and `s`).
    pub const COMPONENT_LENGTH_IN_BYTES: usize = 32;

    /// The total length in bytes of an ECDSA signature.
    pub const SIGNATURE_LENGTH_IN_BYTES: usize = Self::COMPONENT_LENGTH_IN_BYTES * 2;

    /// Returns the `r` component of the ECDSA signature as a `H256`.
    ///
    /// In ECDSA, a signature is composed of two 256-bit (32-byte) integers: `r` and `s`.
    /// This method extracts the first 32 bytes of the signature, which represent `r`,
    /// and returns it as a `H256` for fixed-size convenience.
    ///
    /// This approach avoids unnecessary copying by constructing `H256` directly from the byte slice.
    /// If the signature representation in external structures (e.g., Ethereum transactions)
    /// ever changes away from `H256`, this return type should be revisited.
    ///
    /// # Returns
    /// A `H256` containing the `r` value of the signature.
    pub fn r(&self) -> H256 {
        H256::from_slice(&self.bytes[0..Self::COMPONENT_LENGTH_IN_BYTES])
    }

    /// Returns the `s` component of the ECDSA signature as a `H256`.
    ///
    /// This method extracts the last 32 bytes of the 64-byte signature, representing `s`,
    /// and returns it as a `H256`. The choice of `H256` ensures a fixed-size return
    /// without redundant allocations or copies.
    ///
    /// Like with `r()`, if downstream consumers expect a different type than `H256`,
    /// this return type should be updated accordingly.
    ///
    /// # Returns
    /// A `H256` containing the `s` value of the signature.
    pub fn s(&self) -> H256 {
        H256::from_slice(&self.bytes[Self::COMPONENT_LENGTH_IN_BYTES..])
    }
}

/// A wrapper around an secp256k1 ECDSA private key.
///
/// This struct provides convenience methods for signing message hashes. The private
/// key is expected to be a 32-byte value corresponding to the secp256k1 elliptic curve.
pub struct EcdsaPrivateKey(SecretKey);

impl EcdsaPrivateKey {
    /// The expected byte length of a secp256k1 private key.
    pub const KEY_LENGTH_IN_BYTES: usize = 32;

    /// Constructs an `EcdsaPrivateKey` from a 32-byte slice.
    ///
    /// Returns an error if the provided byte slice is not exactly 32 bytes in length or if
    /// the bytes do not represent a valid private key (e.g., outside the curve order).
    ///
    /// # Arguments
    /// * `bytes` - A 32-byte array representing the raw private key.
    ///
    /// # Errors
    /// Returns an error if the input is invalid or the slice length is incorrect.
    pub fn from_bytes(
        bytes: &[u8; EcdsaPrivateKey::KEY_LENGTH_IN_BYTES],
    ) -> Result<Self, EcdsaError> {
        Ok(EcdsaPrivateKey(
            SecretKey::from_slice(bytes).map_err(EcdsaError::InvalidKeyBytes)?,
        ))
    }

    /// Signs a message hash using the secp256k1 ECDSA private key.
    ///
    /// This method expects the input to be a 32-byte pre-hashed message (e.g., the result of Keccak-256 or SHA-256),
    /// and signs it using the secp256k1 curve with recoverable signatures enabled.
    ///
    /// The output includes both the compact 64-byte signature (`r || s`) and a recovery ID,
    /// which allows the public key to be recovered from the signature and message hash.
    ///
    /// # Arguments
    /// * `message_hash` - A 32-byte message hash (e.g., `H256`) to sign.
    ///
    /// # Returns
    /// An `EcdsaSignature` containing the `r`, `s` components and recovery ID.
    pub fn sign_message_hash(&self, message_hash: &H256) -> EcdsaSignature {
        let input = Message::from_digest(message_hash.to_array());
        let signature = SECP256K1_CONTEXT.sign_ecdsa_recoverable(&input, &self.0);
        let (recovery_id, signature_bytes) = signature.serialize_compact();
        EcdsaSignature {
            recovery_id: i32::from(recovery_id) as u64,
            bytes: signature_bytes,
        }
    }
}

/// A wrapper around a secp256k1 ECDSA public key.
///
/// Provides utility methods for deriving the public key from a private key, recovering it
/// from a signature, and converting it to an Ethereum-compatible address.
pub struct EcdsaPublicKey(PublicKey);

impl EcdsaPublicKey {
    //pub const KEY_LENGTH_IN_BYTES: usize = 64;

    /// Derives a public key from the given ECDSA private key.
    ///
    /// # Arguments
    /// * `private_key` - A reference to the `EcdsaPrivateKey` to derive the public key from.
    ///
    /// # Returns
    /// A new `EcdsaPublicKey` instance corresponding to the provided private key.
    pub fn from_private_key(private_key: &EcdsaPrivateKey) -> Self {
        EcdsaPublicKey(PublicKey::from_secret_key(
            &SECP256K1_CONTEXT,
            &private_key.0,
        ))
    }

    /// Recovers a public key from an ECDSA signature and a message hash.
    ///
    /// This method performs signature recovery using the compact `(r, s)` signature and the
    /// recovery ID, which must be correct for recovery to succeed.
    ///
    /// # Arguments
    /// * `signature` - The recoverable ECDSA signature.
    /// * `message_hash` - A 32-byte digest of the message that was signed.
    ///
    /// # Returns
    /// `Ok(EcdsaPublicKey)` if recovery succeeds, or an error if the signature or recovery ID is invalid.
    ///
    /// # Errors
    /// Returns `EcdsaError::RecoveryFailed` if the recovery ID is invalid or the signature cannot
    /// be used to recover a public key.
    pub fn recover(signature: &EcdsaSignature, message_hash: &H256) -> Result<Self, EcdsaError> {
        let mut signature_bytes = [0u8; EcdsaSignature::SIGNATURE_LENGTH_IN_BYTES];
        signature_bytes[0..EcdsaSignature::COMPONENT_LENGTH_IN_BYTES]
            .copy_from_slice(signature.r().as_bytes());
        signature_bytes
            [EcdsaSignature::COMPONENT_LENGTH_IN_BYTES..EcdsaSignature::SIGNATURE_LENGTH_IN_BYTES]
            .copy_from_slice(signature.s().as_bytes());

        let recovery_id_i32 = i32::try_from(signature.recovery_id)
            .map_err(|_| EcdsaError::RecoveryFailed(secp256k1::Error::InvalidRecoveryId))?;
        let recovery_bit =
            RecoveryId::try_from(recovery_id_i32).map_err(EcdsaError::RecoveryFailed)?;
        let recoverable_signature =
            RecoverableSignature::from_compact(&signature_bytes, recovery_bit)
                .map_err(EcdsaError::RecoveryFailed)?;
        let message = Message::from_digest(message_hash.to_array());

        Ok(EcdsaPublicKey(
            SECP256K1_CONTEXT
                .recover_ecdsa(&message, &recoverable_signature)
                .map_err(EcdsaError::RecoveryFailed)?,
        ))
    }

    /// Converts the ECDSA public key into an Ethereum-style address (`H160`).
    ///
    /// This method hashes the uncompressed public key (excluding the 0x04 prefix) with Keccak-256
    /// and takes the last 20 bytes to produce a standard Ethereum address.
    ///
    /// # Returns
    /// * `H160` – The Ethereum address derived from this public key.
    pub fn to_evm_address(&self) -> H160 {
        H160::from_slice(&keccak256(&self.0.serialize_uncompressed()[1..]).as_bytes()[12..])
    }
}

#[cfg(test)]
mod tests {

    use googletest::prelude::*;
    use rand::{RngCore, SeedableRng, rngs::StdRng};

    use super::*;

    #[test]
    fn test_ecdsa_sign_and_recover() {
        let mut rng = StdRng::seed_from_u64(246);

        // generate random key pair
        let mut random_ecdsa_private_key_bytes = [0u8; EcdsaPrivateKey::KEY_LENGTH_IN_BYTES];
        rng.fill_bytes(&mut random_ecdsa_private_key_bytes);
        let private_key = EcdsaPrivateKey::from_bytes(&random_ecdsa_private_key_bytes).unwrap();
        let public_key = EcdsaPublicKey::from_private_key(&private_key);

        // generated random message (of length 200 bytes)
        let mut random_message_bytes = [0u8; 200];
        rng.fill_bytes(&mut random_message_bytes);
        let message_hash = keccak256(&random_message_bytes);

        // sign the random message
        let signature = private_key.sign_message_hash(&message_hash);

        // recover the public key from the message & signature
        let recovered_public_key = EcdsaPublicKey::recover(&signature, &message_hash).unwrap();

        // verify original public key from the generated keypair and the recovered key are identical
        assert_eq!(public_key.0.serialize(), recovered_public_key.0.serialize());
    }

    #[test]
    fn test_r_and_s_extraction() {
        // Create distinct test patterns for r and s
        let r_bytes = [0x11u8; EcdsaSignature::COMPONENT_LENGTH_IN_BYTES];
        let s_bytes = [0x22u8; EcdsaSignature::COMPONENT_LENGTH_IN_BYTES];

        // Combine them into a full signature byte array
        let mut signature_bytes = [0u8; EcdsaSignature::SIGNATURE_LENGTH_IN_BYTES];
        signature_bytes[..EcdsaSignature::COMPONENT_LENGTH_IN_BYTES].copy_from_slice(&r_bytes);
        signature_bytes[EcdsaSignature::COMPONENT_LENGTH_IN_BYTES..].copy_from_slice(&s_bytes);

        // Create EcdsaSignature instance with dummy recovery_id
        let signature = EcdsaSignature {
            recovery_id: 0,
            bytes: signature_bytes,
        };

        // Verify that r() returns expected H256
        assert_eq!(
            signature.r(),
            H256::from_slice(&r_bytes),
            "r() did not return expected value"
        );

        // Verify that s() returns expected H256
        assert_eq!(
            signature.s(),
            H256::from_slice(&s_bytes),
            "s() did not return expected value"
        );
    }

    #[test]
    fn from_bytes_with_all_zeros_returns_invalid_key_bytes() {
        let zero_bytes = [0u8; EcdsaPrivateKey::KEY_LENGTH_IN_BYTES];

        let result = EcdsaPrivateKey::from_bytes(&zero_bytes).map(|_| ());

        assert_that!(result, err(pat!(EcdsaError::InvalidKeyBytes(_))));
    }

    #[test]
    fn recover_with_invalid_recovery_id_returns_recovery_failed() {
        let signature = EcdsaSignature {
            recovery_id: 99, // invalid recovery ID
            bytes: [0u8; EcdsaSignature::SIGNATURE_LENGTH_IN_BYTES],
        };
        let message_hash = H256::zero();

        let result = EcdsaPublicKey::recover(&signature, &message_hash).map(|_| ());

        assert_that!(result, err(pat!(EcdsaError::RecoveryFailed(_))));
    }

    #[test]
    fn recover_with_zeroed_signature_bytes_returns_recovery_failed() {
        let signature = EcdsaSignature {
            recovery_id: 0,
            bytes: [0u8; EcdsaSignature::SIGNATURE_LENGTH_IN_BYTES],
        };
        let message_hash = H256::zero();

        let result = EcdsaPublicKey::recover(&signature, &message_hash).map(|_| ());

        assert_that!(result, err(pat!(EcdsaError::RecoveryFailed(_))));
    }
}
