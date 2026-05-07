use bon::bon;
use borsh::{BorshDeserialize, BorshSerialize, io};
use bytes::Bytes;
use gen_crypto::sha256_hasher::hash_to_h256;
use static_assertions::const_assert_eq;
use vm_primitives::{
    ActivationId, BlockIndex, BorshBytes, BorshBytesWireError, EddsaPublicKey, EddsaSignature,
    EntityId, H256,
    external_activation::{
        ActivationTag, ChainId, ExternalActivationVersion, PayloadEncodingVersion,
    },
};

use crate::GenExternalActivation;

pub(crate) const SIGNABLE_BUFFER_LEN_IN_BYTES: usize = 82;
const VERSION_LEN_IN_BYTES: usize = 1;
const CHAIN_ID_LEN_IN_BYTES: usize = 4;
const ENTITY_ID_LEN_IN_BYTES: usize = 32;
const VALID_UNTIL_BLOCK_LEN_IN_BYTES: usize = 8;
const PAYLOAD_ENCODING_VERSION_LEN_IN_BYTES: usize = 1;
const TAG_LEN_IN_BYTES: usize = 4;
const PAYLOAD_HASH_LEN_IN_BYTES: usize = 32;

const VERSION_OFFSET_IN_BYTES: usize = 0;
const CHAIN_ID_OFFSET_IN_BYTES: usize = VERSION_OFFSET_IN_BYTES + VERSION_LEN_IN_BYTES;
const TO_OFFSET_IN_BYTES: usize = CHAIN_ID_OFFSET_IN_BYTES + CHAIN_ID_LEN_IN_BYTES;
const VALID_UNTIL_BLOCK_OFFSET_IN_BYTES: usize = TO_OFFSET_IN_BYTES + ENTITY_ID_LEN_IN_BYTES;
const PAYLOAD_ENCODING_VERSION_OFFSET_IN_BYTES: usize =
    VALID_UNTIL_BLOCK_OFFSET_IN_BYTES + VALID_UNTIL_BLOCK_LEN_IN_BYTES;
const TAG_OFFSET_IN_BYTES: usize =
    PAYLOAD_ENCODING_VERSION_OFFSET_IN_BYTES + PAYLOAD_ENCODING_VERSION_LEN_IN_BYTES;
const PAYLOAD_HASH_OFFSET_IN_BYTES: usize = TAG_OFFSET_IN_BYTES + TAG_LEN_IN_BYTES;

const_assert_eq!(
    PAYLOAD_HASH_OFFSET_IN_BYTES + PAYLOAD_HASH_LEN_IN_BYTES,
    SIGNABLE_BUFFER_LEN_IN_BYTES
);

/// Canonical 82-byte pre-image used for external activation signing.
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
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ExternalActivationOperationsPayload(BorshBytes);

impl ExternalActivationOperationsPayload {
    /// Creates a canonical operations payload wrapper from wire-format bytes.
    pub fn new(bytes: impl Into<BorshBytes>) -> Self {
        Self(bytes.into())
    }

    /// Returns the canonical operations payload bytes as a slice.
    pub fn as_slice(&self) -> &[u8] {
        self.0.as_ref()
    }

    /// Decodes a single canonical Borsh `Vec<u8>` payload from `frame` without
    /// copying the payload bytes.
    pub fn from_borsh_bytes(frame: Bytes) -> Result<Self, BorshBytesWireError> {
        BorshBytes::from_borsh_bytes(frame).map(Self)
    }

    /// Decodes one canonical Borsh `Vec<u8>` payload from the start of `frame`
    /// without copying the payload bytes and returns the remaining bytes.
    pub fn from_borsh_prefix(frame: Bytes) -> Result<(Self, Bytes), BorshBytesWireError> {
        BorshBytes::from_borsh_prefix(frame).map(|(payload, trailing)| (Self(payload), trailing))
    }

    pub fn into_inner(self) -> Bytes {
        self.0.into_inner()
    }

    pub fn as_inner(&self) -> &Bytes {
        self.0.as_inner()
    }
}

impl AsRef<[u8]> for ExternalActivationOperationsPayload {
    fn as_ref(&self) -> &[u8] {
        self.as_slice()
    }
}

impl From<Vec<u8>> for ExternalActivationOperationsPayload {
    fn from(bytes: Vec<u8>) -> Self {
        Self(BorshBytes::from(bytes))
    }
}

impl From<Bytes> for ExternalActivationOperationsPayload {
    fn from(bytes: Bytes) -> Self {
        Self(BorshBytes::from(bytes))
    }
}

impl From<&[u8]> for ExternalActivationOperationsPayload {
    fn from(bytes: &[u8]) -> Self {
        Self(BorshBytes::from(bytes))
    }
}

impl From<ExternalActivationOperationsPayload> for Bytes {
    fn from(payload: ExternalActivationOperationsPayload) -> Self {
        payload.0.into_inner()
    }
}

impl From<ExternalActivationOperationsPayload> for Vec<u8> {
    fn from(payload: ExternalActivationOperationsPayload) -> Self {
        payload.0.into()
    }
}

impl BorshSerialize for ExternalActivationOperationsPayload {
    fn serialize<W: io::Write>(&self, writer: &mut W) -> Result<(), io::Error> {
        self.0.serialize(writer)
    }
}

impl BorshDeserialize for ExternalActivationOperationsPayload {
    fn deserialize_reader<R: io::Read>(reader: &mut R) -> Result<Self, io::Error> {
        BorshBytes::deserialize_reader(reader).map(Self)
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
    /// Optional activation tag encoded as `0` when unset.
    tag: ActivationTag,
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

impl BorshSerialize for SignableGenExternalActivation {
    fn serialize<W: io::Write>(&self, writer: &mut W) -> Result<(), io::Error> {
        self.header.serialize(writer)?;
        self.tag.serialize(writer)?;
        self.to.serialize(writer)?;
        self.signer.serialize(writer)?;
        self.operations_payload.serialize(writer)?;
        Ok(())
    }
}

impl BorshDeserialize for SignableGenExternalActivation {
    fn deserialize_reader<R: io::Read>(reader: &mut R) -> Result<Self, io::Error> {
        let header = ExternalActivationHeader::deserialize_reader(reader)?;
        let tag = ActivationTag::deserialize_reader(reader)?;
        let to = Option::<EntityId>::deserialize_reader(reader)?;
        let signer = EddsaPublicKey::deserialize_reader(reader)?;
        let operations_payload = ExternalActivationOperationsPayload::deserialize_reader(reader)?;
        Ok(Self::from_canonical_parts(
            header,
            tag,
            to,
            signer,
            operations_payload,
        ))
    }
}

#[bon]
impl SignableGenExternalActivation {
    pub(super) fn resolve_target(to: Option<EntityId>, signer: EddsaPublicKey) -> EntityId {
        to.unwrap_or_else(|| signer.to_entity_id())
    }

    pub(super) fn compute_payload_hash(
        operations_payload: &ExternalActivationOperationsPayload,
    ) -> H256 {
        hash_to_h256(operations_payload)
    }

    pub(super) fn build_signable_buffer(
        header: &ExternalActivationHeader,
        tag: ActivationTag,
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
        signable_buffer[TAG_OFFSET_IN_BYTES..PAYLOAD_HASH_OFFSET_IN_BYTES]
            .copy_from_slice(&tag.to_le_bytes());
        signable_buffer[PAYLOAD_HASH_OFFSET_IN_BYTES..SIGNABLE_BUFFER_LEN_IN_BYTES]
            .copy_from_slice(payload_hash.as_array());
        ExternalActivationSignableBuffer::new(signable_buffer)
    }

    pub(super) fn compute_activation_id(
        header: &ExternalActivationHeader,
        tag: ActivationTag,
        to: Option<EntityId>,
        signer: EddsaPublicKey,
        payload_hash: H256,
    ) -> ActivationId {
        let signable_buffer = Self::build_signable_buffer(header, tag, to, signer, payload_hash);
        let resolved_to = Self::resolve_target(to, signer);
        ActivationId::new(hash_to_h256(signable_buffer), resolved_to)
    }

    pub(super) fn from_canonical_parts(
        header: ExternalActivationHeader,
        tag: ActivationTag,
        to: Option<EntityId>,
        signer: EddsaPublicKey,
        operations_payload: ExternalActivationOperationsPayload,
    ) -> Self {
        let payload_hash = Self::compute_payload_hash(&operations_payload);
        let activation_id = Self::compute_activation_id(&header, tag, to, signer, payload_hash);
        Self {
            header,
            tag,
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
    /// * `tag` - Optional activation tag encoded as `0` when unset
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
        #[builder(default = ActivationTag::ZERO)] tag: ActivationTag,
        to: Option<EntityId>,
        signer: EddsaPublicKey,
        operations_payload: ExternalActivationOperationsPayload,
    ) -> Self {
        Self::from_canonical_parts(header, tag, to, signer, operations_payload)
    }

    /// Returns the canonical external activation header.
    pub fn header(&self) -> &ExternalActivationHeader {
        &self.header
    }

    /// Returns the optional activation tag encoded as `0` when unset.
    pub const fn tag(&self) -> ActivationTag {
        self.tag
    }

    /// Returns a copy of this activation with a different tag while preserving
    /// the original header, target encoding, signer, and payload bytes.
    pub fn with_tag(&self, tag: ActivationTag) -> Self {
        Self::from_canonical_parts(
            self.header.clone(),
            tag,
            self.to,
            self.signer,
            self.operations_payload.clone(),
        )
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

    /// Returns the payload hash derived from the stored canonical payload bytes.
    pub const fn payload_hash(&self) -> H256 {
        self.payload_hash
    }

    /// Returns the activation ID derived from the header, `to`, and payload hash.
    pub const fn activation_id(&self) -> ActivationId {
        self.activation_id
    }

    /// Returns the canonical 82-byte signable buffer (pre-image) for this
    /// activation. Signers use this buffer as the message to sign.
    pub fn signable_buffer(&self) -> ExternalActivationSignableBuffer {
        Self::build_signable_buffer(
            &self.header,
            self.tag,
            self.to,
            self.signer,
            self.payload_hash,
        )
    }

    /// Consumes this unsigned activation and attaches the signature needed to
    /// turn it into a canonical wire activation.
    pub fn into_signed(
        self,
        signature: EddsaSignature,
    ) -> Result<GenExternalActivation, io::Error> {
        GenExternalActivation::from_unsigned_parts(self, signature)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{EXTERNAL_ACTIVATION_PAYLOAD_ENCODING_VERSION, EXTERNAL_ACTIVATION_VERSION};
    use borsh::to_vec;
    use vm_primitives::external_activation::test_utils::TEST_CHAIN_ID;

    #[test]
    fn external_activation_operations_payload_new_accepts_borrowed_slice() {
        let bytes = [4, 5, 6];
        let payload = ExternalActivationOperationsPayload::new(&bytes[..]);

        assert_eq!(payload.as_slice(), &bytes);
    }

    #[test]
    fn external_activation_operations_payload_from_borsh_bytes_decodes_payload() {
        let original = ExternalActivationOperationsPayload::new(vec![1, 2, 3, 4]);
        let frame = Bytes::from(to_vec(&original).expect("payload should serialize"));

        let decoded = ExternalActivationOperationsPayload::from_borsh_bytes(frame.clone())
            .expect("payload should decode from Bytes");

        assert_eq!(decoded, original);
        assert_eq!(
            decoded.as_slice().as_ptr() as usize,
            frame.as_ptr() as usize + size_of::<u32>()
        );
    }

    #[test]
    fn external_activation_operations_payload_from_borsh_bytes_decodes_empty_payload() {
        let original = ExternalActivationOperationsPayload::new(Vec::new());
        let frame = Bytes::from(to_vec(&original).expect("payload should serialize"));

        let decoded = ExternalActivationOperationsPayload::from_borsh_bytes(frame)
            .expect("empty payload should decode from Bytes");

        assert_eq!(decoded, original);
        assert!(decoded.as_slice().is_empty());
    }

    #[test]
    fn external_activation_operations_payload_from_borsh_bytes_rejects_malformed_frame() {
        let malformed = Bytes::from_static(&[5, 0, 0, 0, 1, 2]);

        let err = ExternalActivationOperationsPayload::from_borsh_bytes(malformed)
            .expect_err("malformed payload frame should fail");

        assert!(matches!(err, BorshBytesWireError::PayloadLengthOutOfBounds));
    }

    #[test]
    fn external_activation_operations_payload_from_borsh_prefix_preserves_trailing_bytes() {
        let original = ExternalActivationOperationsPayload::new(vec![9, 8, 7]);
        let mut frame = to_vec(&original).expect("payload should serialize");
        frame.extend_from_slice(b"tail");

        let (decoded, trailing) =
            ExternalActivationOperationsPayload::from_borsh_prefix(Bytes::from(frame))
                .expect("payload prefix decode should preserve trailing bytes");

        assert_eq!(decoded, original);
        assert_eq!(trailing.as_ref(), b"tail");
    }

    #[test]
    fn signable_activation_borsh_roundtrip_recomputes_derived_fields() {
        let header = ExternalActivationHeader::builder()
            .version(EXTERNAL_ACTIVATION_VERSION)
            .chain_id(TEST_CHAIN_ID)
            .valid_until_block(BlockIndex::new(42))
            .payload_encoding_version(EXTERNAL_ACTIVATION_PAYLOAD_ENCODING_VERSION)
            .build();
        let original = SignableGenExternalActivation::builder()
            .header(header)
            .tag(ActivationTag::new(7))
            .to(EntityId::from([9u8; 32]))
            .signer(EddsaPublicKey::from([3u8; 32]))
            .operations_payload(ExternalActivationOperationsPayload::new(vec![1, 2, 3, 4]))
            .build();
        let encoded = to_vec(&original).expect("signable activation should serialize");
        let decoded = SignableGenExternalActivation::try_from_slice(&encoded)
            .expect("signable activation should deserialize");

        assert_eq!(decoded.header(), original.header());
        assert_eq!(decoded.tag(), original.tag());
        assert_eq!(decoded.to(), original.to());
        assert_eq!(decoded.signer(), original.signer());
        assert_eq!(decoded.operations_payload(), original.operations_payload());
        assert_eq!(decoded.payload_hash(), original.payload_hash());
        assert_eq!(decoded.activation_id(), original.activation_id());
    }
}
