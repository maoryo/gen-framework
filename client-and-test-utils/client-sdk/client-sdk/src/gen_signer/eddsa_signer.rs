//! Pluggable Ed25519 signer trait for Gen activations.
//!
//! In-process callers use [`GenSigner`](super::GenSigner). External signers
//! (KMS, HSM, hardware wallets, offline signers) implement [`EddsaSigner`]
//! on a wrapper type to keep private key material out of the SDK process
//! while still using the SDK to derive addresses, build canonical
//! activations, and submit them.
//!
//! # Bring-your-own-signer
//!
//! Integrators that cannot wrap their signing oracle in an `async` trait
//! impl can drive the flow manually with the public primitives re-exported
//! from the crate root:
//!
//! 1. Construct a public-key-only handle:
//!    [`GenPublicKey::from_bytes`](super::GenPublicKey::from_bytes).
//! 2. Derive the canonical address:
//!    [`GenPublicKey::entity_id`](super::GenPublicKey::entity_id).
//! 3. Build the unsigned activation:
//!    [`GenClient::build_signable_activation_with_options`](crate::GenClient::build_signable_activation_with_options).
//! 4. Extract the canonical 82-byte pre-image:
//!    [`SignableGenExternalActivation::signable_buffer`].
//! 5. Sign those bytes externally (raw Ed25519, RFC 8032) and wrap the
//!    64-byte signature in
//!    [`EddsaSignature::new`](vm_primitives::EddsaSignature::new).
//! 6. Attach the signature:
//!    [`SignableGenExternalActivation::into_signed`].
//! 7. Submit the signed activation:
//!    [`GenClient::submit_activation`](crate::GenClient::submit_activation).

use async_trait::async_trait;
use gen_rpc_wire::{GenExternalActivation, SignableGenExternalActivation};
use std::io;
use thiserror::Error;
use vm_primitives::EddsaSignature;

use super::GenPublicKey;

/// Error returned by [`EddsaSigner::sign_activation`].
#[derive(Debug, Error)]
pub enum EddsaSignerOpError<E>
where
    E: std::error::Error + Send + Sync + 'static,
{
    /// The signer rejected or failed the request.
    #[error(transparent)]
    Signer(E),
    /// Attaching the produced signature to the canonical activation wire failed.
    #[error("failed to serialize signed activation wire: {0}")]
    Attach(#[source] io::Error),
}

/// Pluggable Ed25519 signer for Gen external activations.
///
/// Implemented by the in-process [`GenSigner`](super::GenSigner) and by
/// adapters wrapping external oracles (KMS, HSM, hardware wallets,
/// offline signers).
///
/// # Contract
///
/// Implementations MUST sign the supplied bytes with **raw Ed25519
/// (RFC 8032)** without adding any further hashing or domain separation.
/// The SDK already provides a canonical pre-image — typically the 82-byte
/// [`ExternalActivationSignableBuffer`](gen_rpc_wire::ExternalActivationSignableBuffer)
/// produced by
/// [`SignableGenExternalActivation::signable_buffer`].
///
/// The trait is `?Send` to match
/// [`ActivationRuntime`](crate::payload_runtime::ActivationRuntime), which
/// lets WASM consumers participate. Adapters that need `Send + Sync` can
/// add the bounds at their use sites.
#[async_trait(?Send)]
pub trait EddsaSigner {
    /// Adapter-specific error surfaced by the signer (e.g. KMS RPC failure,
    /// HSM rejection). Bounded `Send + Sync + 'static` so it can be erased
    /// into [`SdkError::EddsaSigner`](crate::SdkError::EddsaSigner) at the
    /// SDK boundary.
    type Error: std::error::Error + Send + Sync + 'static;

    /// Returns the signer's 32-byte Ed25519 public key.
    ///
    /// # Returns
    ///
    /// A reference to the cached [`GenPublicKey`]. Implementations must not
    /// perform I/O — the public key is expected to have been fetched at
    /// construction time and stored locally.
    ///
    /// # Panics
    ///
    /// Does not panic.
    fn public_key(&self) -> &GenPublicKey;

    /// Signs the supplied message bytes with raw Ed25519 (RFC 8032).
    ///
    /// # Arguments
    ///
    /// * `message` — bytes to sign. The SDK supplies the canonical 82-byte
    ///   activation pre-image; implementations MUST NOT add any further
    ///   hashing or domain separation.
    ///
    /// # Returns
    ///
    /// On success, the 64-byte [`EddsaSignature`] over `message` produced
    /// by the signer's private key.
    ///
    /// # Errors
    ///
    /// Returns [`Self::Error`] if the signer rejects or fails the request
    /// (network failure for remote signers, hardware rejection, key not
    /// found, permission denied, etc.).
    ///
    /// # Panics
    ///
    /// Does not panic. All failures are surfaced via [`Self::Error`].
    async fn sign_bytes(&self, message: &[u8]) -> Result<EddsaSignature, Self::Error>;

    /// Signs a canonical unsigned activation and returns the wire-ready
    /// signed activation. Default implementation extracts the 82-byte
    /// canonical pre-image from `signable` and forwards to
    /// [`Self::sign_bytes`]; implementations rarely need to override this.
    ///
    /// # Arguments
    ///
    /// * `signable` — the canonical unsigned activation produced by
    ///   [`ActivationPayload::to_signable`](crate::payload::ActivationPayload::to_signable)
    ///   or
    ///   [`GenClient::build_signable_activation_with_options`](crate::GenClient::build_signable_activation_with_options).
    ///
    /// # Returns
    ///
    /// On success, the wire-ready [`GenExternalActivation`] with the
    /// signature attached, suitable for submission via
    /// [`GenClient::submit_activation`](crate::GenClient::submit_activation).
    ///
    /// # Errors
    ///
    /// * [`EddsaSignerOpError::Signer`] if [`Self::sign_bytes`] fails.
    /// * [`EddsaSignerOpError::Attach`] if Borsh serialization of the
    ///   signed activation wire fails (in practice this cannot happen
    ///   since the wire is fixed-size primitives, but the underlying
    ///   Borsh API returns `io::Result`).
    ///
    /// # Panics
    ///
    /// Does not panic.
    async fn sign_activation(
        &self,
        signable: SignableGenExternalActivation,
    ) -> Result<GenExternalActivation, EddsaSignerOpError<Self::Error>> {
        let buf = signable.signable_buffer();
        let signature = self
            .sign_bytes(buf.as_ref())
            .await
            .map_err(EddsaSignerOpError::Signer)?;
        signable
            .into_signed(signature)
            .map_err(EddsaSignerOpError::Attach)
    }

    /// Optional escape hatch that lets a caller recover the concrete
    /// signer via [`std::any::Any::downcast_ref`]. Default returns `None`;
    /// implementations may override to return `Some(self)` when they wish
    /// to expose their concrete type.
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        None
    }
}
