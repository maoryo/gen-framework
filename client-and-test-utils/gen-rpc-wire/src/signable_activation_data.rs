use bon::bon;
use borsh::{BorshDeserialize, BorshSerialize};
use gen_crypto::sha256_hasher::hash_to_h256;
use vm_primitives::{
    ActivationId, BlockIndex, EddsaPublicKey, EddsaSignature, EntityId, H256,
    external_activation::{ChainId, ExternalActivationVersion, PayloadEncodingVersion},
};

use crate::{
    CHAIN_ID_OFFSET_IN_BYTES, GenExternalActivation, PAYLOAD_ENCODING_VERSION_OFFSET_IN_BYTES,
    PAYLOAD_HASH_OFFSET_IN_BYTES, SIGNABLE_BUFFER_LEN_IN_BYTES, TO_OFFSET_IN_BYTES,
    VALID_UNTIL_BLOCK_OFFSET_IN_BYTES, VERSION_OFFSET_IN_BYTES,
};

/// Canonical 86-byte pre-image used for external activation signing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ExternalActivationSignableBuffer([u8; SIGNABLE_BUFFER_LEN_IN_BYTES]);

impl ExternalActivationSignableBuffer {
    fn new(bytes: [u8; SIGNABLE_BUFFER_LEN_IN_BYTES]) -> Self {
        Self(bytes)
    }

    /// Returns the canonical pre-image bytes as a slice.
    pub fn as_slice(&self) -> &[u8] {
        &self.0
    }

    /// Returns the canonical pre-image bytes as an array reference.
    pub fn as_array(&self) -> &[u8; SIGNABLE_BUFFER_LEN_IN_BYTES] {
        &self.0
    }

    /// Consumes the buffer and returns the underlying array.
    pub fn into_array(self) -> [u8; SIGNABLE_BUFFER_LEN_IN_BYTES] {
        self.0
    }
}

impl AsRef<[u8]> for ExternalActivationSignableBuffer {
    fn as_ref(&self) -> &[u8] {
        self.as_slice()
    }
}

/// Canonical opaque external activation payload bytes.
#[derive(Clone, Debug, PartialEq, Eq, Hash, BorshSerialize, BorshDeserialize)]
pub struct ExternalActivationOperationsPayload(Vec<u8>);

impl ExternalActivationOperationsPayload {
    /// Creates a canonical operations payload wrapper from wire-format bytes.
    pub fn new(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }

    /// Returns the canonical operations payload bytes as a slice.
    pub fn as_slice(&self) -> &[u8] {
        &self.0
    }
}

impl AsRef<[u8]> for ExternalActivationOperationsPayload {
    fn as_ref(&self) -> &[u8] {
        self.as_slice()
    }
}

impl From<Vec<u8>> for ExternalActivationOperationsPayload {
    fn from(bytes: Vec<u8>) -> Self {
        Self::new(bytes)
    }
}

/// Canonical external activation header shared by all external activation wire
/// payloads.
///
/// The explicit `payload_encoding_version` makes payload framing future-proof:
/// consumers must not infer encoding details from the rest of the activation.
#[derive(Clone, Debug, PartialEq, Eq, Hash, BorshSerialize, BorshDeserialize)]
pub struct ExternalActivationHeader {
    /// External activation wire version.
    version: ExternalActivationVersion,
    /// Target network chain identifier.
    chain_id: ChainId,
    /// Last block index at which the activation remains valid.
    valid_until_block: BlockIndex,
    /// Explicit version for the opaque payload framing.
    payload_encoding_version: PayloadEncodingVersion,
}

#[bon]
impl ExternalActivationHeader {
    /// Creates a canonical external activation header.
    ///
    /// # Arguments
    ///
    /// * `version` - External activation wire version
    /// * `chain_id` - Target network chain identifier
    /// * `valid_until_block` - Last block index at which the activation remains valid
    /// * `payload_encoding_version` - Explicit version for the opaque payload framing
    ///
    /// # Returns
    ///
    /// Returns the canonical external activation header value.
    #[builder]
    pub fn new(
        version: ExternalActivationVersion,
        chain_id: ChainId,
        valid_until_block: BlockIndex,
        payload_encoding_version: PayloadEncodingVersion,
    ) -> Self {
        Self {
            version,
            chain_id,
            valid_until_block,
            payload_encoding_version,
        }
    }

    /// Returns the canonical external activation version.
    pub const fn version(&self) -> ExternalActivationVersion {
        self.version
    }

    /// Returns the target chain identifier.
    pub const fn chain_id(&self) -> ChainId {
        self.chain_id
    }

    /// Returns the last block index at which the activation is valid.
    pub const fn valid_until_block(&self) -> BlockIndex {
        self.valid_until_block
    }

    /// Returns the explicit payload framing version.
    pub const fn payload_encoding_version(&self) -> PayloadEncodingVersion {
        self.payload_encoding_version
    }
}

/// Canonical signable external activation payload.
///
/// This model owns all canonical external activation fields that participate in
/// hashing and signing, except for the Ed25519 signature itself. Use
/// [`SignableGenExternalActivation::into_signed`] or another signer that
/// produces a wire-format [`GenExternalActivation`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SignableGenExternalActivation {
    /// Canonical external activation header.
    header: ExternalActivationHeader,
    /// Optional explicit target entity for the activation payload.
    /// if none is provided, the signer's entity id is used.
    to: Option<EntityId>,
    /// Signer public key bytes carried on the wire payload.
    signer: EddsaPublicKey,
    /// Canonical opaque payload bytes.
    operations_payload: ExternalActivationOperationsPayload,
    /// Payload hash derived from the stored canonical payload bytes.
    payload_hash: H256,
    /// Activation ID derived from the header, `to`, and payload hash.
    activation_id: ActivationId,
}

#[bon]
impl SignableGenExternalActivation {
    fn resolve_target(to: Option<EntityId>, signer: EddsaPublicKey) -> EntityId {
        to.unwrap_or_else(|| signer.to_entity_id())
    }

    fn compute_payload_hash(operations_payload: &ExternalActivationOperationsPayload) -> H256 {
        hash_to_h256(operations_payload)
    }

    fn build_signable_buffer(
        header: &ExternalActivationHeader,
        to: Option<EntityId>,
        signer: EddsaPublicKey,
        payload_hash: H256,
    ) -> ExternalActivationSignableBuffer {
        let mut signable_buffer = [0u8; SIGNABLE_BUFFER_LEN_IN_BYTES];
        signable_buffer[VERSION_OFFSET_IN_BYTES] = header.version().as_u8();
        // copy_from_slice will panic if any field size diverges from the wire spec.
        signable_buffer[CHAIN_ID_OFFSET_IN_BYTES..TO_OFFSET_IN_BYTES]
            .copy_from_slice(&header.chain_id().to_le_bytes());
        let signable_target_bytes = Self::resolve_target(to, signer).to_array();
        signable_buffer[TO_OFFSET_IN_BYTES..VALID_UNTIL_BLOCK_OFFSET_IN_BYTES]
            .copy_from_slice(&signable_target_bytes);
        signable_buffer
            [VALID_UNTIL_BLOCK_OFFSET_IN_BYTES..PAYLOAD_ENCODING_VERSION_OFFSET_IN_BYTES]
            .copy_from_slice(&header.valid_until_block().to_le_bytes());
        signable_buffer[PAYLOAD_ENCODING_VERSION_OFFSET_IN_BYTES] =
            header.payload_encoding_version().as_u8();
        signable_buffer[PAYLOAD_HASH_OFFSET_IN_BYTES..SIGNABLE_BUFFER_LEN_IN_BYTES]
            .copy_from_slice(payload_hash.as_array());
        ExternalActivationSignableBuffer::new(signable_buffer)
    }

    fn compute_activation_id(
        header: &ExternalActivationHeader,
        to: Option<EntityId>,
        signer: EddsaPublicKey,
        payload_hash: H256,
    ) -> ActivationId {
        let signable_buffer = Self::build_signable_buffer(header, to, signer, payload_hash);
        let resolved_to = Self::resolve_target(to, signer);
        ActivationId::new(hash_to_h256(signable_buffer), resolved_to)
    }

    pub(super) fn from_canonical_parts(
        header: ExternalActivationHeader,
        to: Option<EntityId>,
        signer: EddsaPublicKey,
        operations_payload: ExternalActivationOperationsPayload,
    ) -> Self {
        let payload_hash = Self::compute_payload_hash(&operations_payload);
        let activation_id = Self::compute_activation_id(&header, to, signer, payload_hash);
        Self {
            header,
            to,
            signer,
            operations_payload,
            payload_hash,
            activation_id,
        }
    }

    /// Creates a canonical unsigned external activation from already-canonical
    /// payload bytes.
    ///
    /// # Arguments
    ///
    /// * `header` - Canonical external activation header
    /// * `to` - Optional explicit target entity for all encoded operations
    /// * `signer` - Signer public key bytes carried on the wire payload
    /// * `operations_payload` - Canonical opaque payload wrapper owned by the wire format
    ///
    /// # Returns
    ///
    /// Returns an unsigned canonical activation with derived `payload_hash` and
    /// `activation_id` computed from the stored payload bytes.
    #[builder]
    pub fn new(
        header: ExternalActivationHeader,
        to: Option<EntityId>,
        signer: EddsaPublicKey,
        operations_payload: ExternalActivationOperationsPayload,
    ) -> Self {
        Self::from_canonical_parts(header, to, signer, operations_payload)
    }

    /// Returns the canonical external activation header.
    pub fn header(&self) -> &ExternalActivationHeader {
        &self.header
    }

    pub(super) fn explicit_to(&self) -> Option<EntityId> {
        self.to
    }

    /// Returns the canonical target entity for the activation.
    pub fn to(&self) -> EntityId {
        Self::resolve_target(self.to, self.signer)
    }

    /// Returns the signer public key recorded on the canonical activation.
    pub const fn signer(&self) -> EddsaPublicKey {
        self.signer
    }

    /// Returns the canonical opaque payload bytes.
    pub fn operations_payload(&self) -> &[u8] {
        self.operations_payload.as_slice()
    }

    pub(super) fn operations_payload_wire(&self) -> &ExternalActivationOperationsPayload {
        &self.operations_payload
    }

    /// Returns the payload hash derived from the stored canonical payload bytes.
    pub const fn payload_hash(&self) -> H256 {
        self.payload_hash
    }

    /// Returns the activation ID derived from the header, `to`, and payload hash.
    pub const fn activation_id(&self) -> ActivationId {
        self.activation_id
    }

    /// Returns the canonical 86-byte signable buffer (pre-image) for this
    /// activation. Signers use this buffer as the message to sign.
    pub fn signable_buffer(&self) -> ExternalActivationSignableBuffer {
        Self::build_signable_buffer(&self.header, self.to, self.signer, self.payload_hash)
    }

    /// Consumes this unsigned activation and attaches the signature needed to
    /// turn it into a canonical wire activation.
    pub fn into_signed(self, signature: EddsaSignature) -> GenExternalActivation {
        GenExternalActivation::from_unsigned_parts(self, signature)
    }

    #[cfg(test)]
    pub(super) fn overwrite_derived_fields_for_test(
        &mut self,
        payload_hash: H256,
        activation_id: ActivationId,
    ) {
        self.payload_hash = payload_hash;
        self.activation_id = activation_id;
    }
}
