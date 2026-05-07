//! Test signer that implements [`EddsaSigner`] using the [`ed25519-dalek`]
//! crate directly — *not* the SDK's own [`GenSigner`].
//!
//! Validates the trait against an independent signing path so the BYO
//! end-to-end test isn't a tautology over `GenSigner`. A real KMS / HSM
//! adapter has the same shape: a struct holding some external signing
//! handle, with `sign_bytes` calling that handle's API.

use std::convert::Infallible;

use async_trait::async_trait;
use ed25519_dalek::{Signer as DalekSigner, SigningKey};
use vm_primitives::EddsaSignature;

use crate::gen_signer::{EddsaSigner, GenPublicKey};

/// Test-only `EddsaSigner` backed by `ed25519-dalek`'s `SigningKey` directly.
pub struct MockEddsaSigner {
    signing_key: SigningKey,
    public_key: GenPublicKey,
}

impl MockEddsaSigner {
    /// Constructs a signer from raw 32-byte Ed25519 secret material.
    pub fn from_secret_bytes(secret: &[u8; 32]) -> Self {
        let signing_key = SigningKey::from_bytes(secret);
        let pubkey_bytes = signing_key.verifying_key().to_bytes();
        let public_key =
            GenPublicKey::from_bytes(&pubkey_bytes).expect("verifying key bytes are valid");
        Self {
            signing_key,
            public_key,
        }
    }
}

#[async_trait(?Send)]
impl EddsaSigner for MockEddsaSigner {
    type Error = Infallible;

    fn public_key(&self) -> &GenPublicKey {
        &self.public_key
    }

    async fn sign_bytes(&self, message: &[u8]) -> Result<EddsaSignature, Self::Error> {
        let signature = self.signing_key.sign(message);
        Ok(EddsaSignature::new(signature.to_bytes()))
    }
}
