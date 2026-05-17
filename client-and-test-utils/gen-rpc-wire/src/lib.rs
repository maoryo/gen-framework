//! RPC wire types for submit_activation and view.
//!
//! This crate owns the canonical activation wire models shared across RPC,
//! clients, and execution-facing boundaries without depending on execution
//! backend crates.

use bon::bon;
use borsh::{BorshDeserialize, BorshSerialize, io};
use bytes::Bytes;
pub use gen_activation_wire::{
    GenWireExternalOperation, GenWireReadOnlyOperation, GvmExternal, GvmWireExternalOperation,
    GvmWireReadOnlyOperation, SerializedOperation, WireOperationsPayloadCodecError,
    decode_external_operations_payload, decode_read_only_operations_payload,
    encode_operations_payload,
};
use thiserror::Error;
pub use vm_primitives::{
    ActivationId, BlockIndex, BorshBytesWireError, EddsaPublicKey, EddsaSignature, EntityId, H256,
    external_activation::{
        ActivationTag, ChainId, ExternalActivationVersion,
        PAYLOAD_ENCODING_VERSION as EXTERNAL_ACTIVATION_PAYLOAD_ENCODING_VERSION,
        PayloadEncodingVersion, VERSION as EXTERNAL_ACTIVATION_VERSION,
    },
};

mod signable_activation_data;

pub use signable_activation_data::{
    ExternalActivationHeader, ExternalActivationOperationsPayload,
    ExternalActivationSignableBuffer, SignableGenExternalActivation,
};

const OPERATIONS_PAYLOAD_LEN_HEADER_SIZE_IN_BYTES: usize = size_of::<u32>();

/// Default maximum validity window for external activations, measured in blocks.
pub const DEFAULT_MAX_EXTERNAL_ACTIVATION_VALIDITY_WINDOW_IN_BLOCKS: u64 = 3000;

/// Protocol-edge `valid_until_block` value for callers that explicitly want the maximum accepted
/// static horizon.
///
/// Client-owned auto-resolution should prefer [`auto_valid_until_block_from_current_block`].
pub const DEFAULT_EXTERNAL_ACTIVATION_VALID_UNTIL_BLOCK_VALUE: u64 =
    DEFAULT_MAX_EXTERNAL_ACTIVATION_VALIDITY_WINDOW_IN_BLOCKS - 1;

/// Client-side safety margin, measured in blocks, subtracted from the protocol maximum when
/// auto-resolving `valid_until_block`.
pub const DEFAULT_CLIENT_AUTO_VALID_UNTIL_BLOCK_SAFETY_MARGIN_IN_BLOCKS: u64 = 600;

/// Default client-side auto-resolved validity horizon, measured from the current block.
///
/// This stays comfortably inside the protocol's maximum validity window so client-owned
/// auto-resolution avoids edge-of-window rejections while still leaving ample time to sign and
/// submit. It is derived from the protocol maximum minus a fixed safety margin.
pub const DEFAULT_CLIENT_AUTO_VALID_UNTIL_BLOCK_BUFFER_IN_BLOCKS: u64 =
    DEFAULT_MAX_EXTERNAL_ACTIVATION_VALIDITY_WINDOW_IN_BLOCKS
        .saturating_sub(DEFAULT_CLIENT_AUTO_VALID_UNTIL_BLOCK_SAFETY_MARGIN_IN_BLOCKS);

/// Resolves the default client-owned `valid_until_block` from the current block.
///
/// Returns `None` if adding the default client buffer would overflow `BlockIndex`.
pub fn auto_valid_until_block_from_current_block(current_block: BlockIndex) -> Option<BlockIndex> {
    current_block.checked_add(BlockIndex::new(
        DEFAULT_CLIENT_AUTO_VALID_UNTIL_BLOCK_BUFFER_IN_BLOCKS,
    ))
}

/// Errors raised while decoding a canonical external activation from Borsh bytes
/// backed by `Bytes`.
#[derive(Debug, Error)]
pub enum GenExternalActivationWireError {
    #[error("Failed to decode canonical external activation header: {0}")]
    HeaderDecode(#[source] io::Error),
    #[error("Failed to decode canonical external activation tag: {0}")]
    TagDecode(#[source] io::Error),
    #[error("Failed to decode canonical external activation target: {0}")]
    TargetDecode(#[source] io::Error),
    #[error("Failed to decode canonical external activation signer: {0}")]
    SignerDecode(#[source] io::Error),
    #[error("Failed to decode canonical external activation signature: {0}")]
    SignatureDecode(#[source] io::Error),
    #[error("Failed to decode canonical external activation operations payload: {0}")]
    PayloadDecode(#[source] BorshBytesWireError),
    #[error("Canonical external activation Borsh frame contains {trailing_bytes} trailing bytes")]
    TrailingBytes { trailing_bytes: usize },
}

/// Canonical signed external activation wire payload.
///
/// The raw `operations_payload` bytes are the source of truth for hashing and
/// activation ID derivation. This crate intentionally stores those bytes
/// opaquely; execution crates own payload parsing and validation.
///
/// `to` is optional: when omitted, the signer public key resolves the canonical
/// target entity. `payload_encoding_version` lives in [`ExternalActivationHeader`]
/// so the stored payload bytes remain explicitly versioned as formats evolve.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct GenExternalActivation {
    /// Full canonical external activation frame.
    frame: Bytes,
    /// Canonical opaque payload bytes as a sub-view into `frame`.
    operations_payload: ExternalActivationOperationsPayload,
    /// Canonical external activation header.
    header: ExternalActivationHeader,
    /// Optional activation tag encoded as `0` when unset.
    tag: ActivationTag,
    /// Optional explicit target entity for the activation payload.
    explicit_to: Option<EntityId>,
    /// Signer public key bytes carried on the wire payload.
    signer: EddsaPublicKey,
    /// Signature over the canonical activation preimage.
    signature: EddsaSignature,
    /// Payload hash derived from the stored canonical payload bytes.
    payload_hash: H256,
    /// Activation ID derived from the header, `to`, and payload hash.
    activation_id: ActivationId,
}

fn invalid_activation_wire_data_error(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn checked_add_offset_in_bytes(
    left_offset_in_bytes: usize,
    right_offset_in_bytes: usize,
    context: &'static str,
) -> Result<usize, io::Error> {
    left_offset_in_bytes
        .checked_add(right_offset_in_bytes)
        .ok_or_else(|| invalid_activation_wire_data_error(context))
}

fn build_operations_payload_view_from_frame(
    frame: &Bytes,
    operations_payload_wire_start_offset_in_bytes: usize,
    operations_payload_len_in_bytes: usize,
) -> Result<ExternalActivationOperationsPayload, io::Error> {
    let operations_payload_start_offset_in_bytes = checked_add_offset_in_bytes(
        operations_payload_wire_start_offset_in_bytes,
        OPERATIONS_PAYLOAD_LEN_HEADER_SIZE_IN_BYTES,
        "operations payload offset overflowed",
    )?;
    let operations_payload_end_offset_in_bytes = checked_add_offset_in_bytes(
        operations_payload_start_offset_in_bytes,
        operations_payload_len_in_bytes,
        "operations payload end offset overflowed",
    )?;
    if operations_payload_end_offset_in_bytes > frame.len() {
        return Err(invalid_activation_wire_data_error(
            "operations payload exceeds activation frame length",
        ));
    }
    Ok(frame
        .slice(operations_payload_start_offset_in_bytes..operations_payload_end_offset_in_bytes)
        .into())
}

fn serialize_external_activation_frame(
    activation: &SignableGenExternalActivation,
    signature: &EddsaSignature,
) -> Result<(Bytes, usize), io::Error> {
    let operations_payload_len_in_bytes = activation.operations_payload().len();
    let mut frame_bytes = Vec::new();
    activation.header().serialize(&mut frame_bytes)?;
    activation.tag().serialize(&mut frame_bytes)?;
    activation.explicit_to().serialize(&mut frame_bytes)?;
    activation.signer().serialize(&mut frame_bytes)?;
    signature.serialize(&mut frame_bytes)?;
    let operations_payload_wire_start_offset_in_bytes = frame_bytes.len();
    let operations_payload_len_as_u32 = u32::try_from(operations_payload_len_in_bytes)
        .map_err(|_| invalid_activation_wire_data_error("operations payload length exceeds u32"))?;
    frame_bytes.extend_from_slice(&operations_payload_len_as_u32.to_le_bytes());
    frame_bytes.extend_from_slice(activation.operations_payload());
    Ok((
        Bytes::from(frame_bytes),
        operations_payload_wire_start_offset_in_bytes,
    ))
}

fn read_borsh_bytes_frame_into_vec<R: io::Read>(
    reader: &mut R,
    frame_bytes: &mut Vec<u8>,
) -> Result<usize, io::Error> {
    let mut operations_payload_len_prefix_bytes =
        [0_u8; OPERATIONS_PAYLOAD_LEN_HEADER_SIZE_IN_BYTES];
    reader.read_exact(&mut operations_payload_len_prefix_bytes)?;
    frame_bytes.extend_from_slice(&operations_payload_len_prefix_bytes);
    let operations_payload_len_in_bytes =
        usize::try_from(u32::from_le_bytes(operations_payload_len_prefix_bytes)).map_err(|_| {
            invalid_activation_wire_data_error("operations payload length does not fit usize")
        })?;
    let operations_payload_start_offset_in_bytes = frame_bytes.len();
    let operations_payload_end_offset_in_bytes = checked_add_offset_in_bytes(
        operations_payload_start_offset_in_bytes,
        operations_payload_len_in_bytes,
        "operations payload end offset overflowed",
    )?;
    frame_bytes.resize(operations_payload_end_offset_in_bytes, 0);
    reader.read_exact(
        &mut frame_bytes
            [operations_payload_start_offset_in_bytes..operations_payload_end_offset_in_bytes],
    )?;
    Ok(operations_payload_len_in_bytes)
}

#[bon]
impl GenExternalActivation {
    fn from_unsigned_parts(
        activation: SignableGenExternalActivation,
        signature: EddsaSignature,
    ) -> Result<Self, io::Error> {
        let operations_payload_len_in_bytes = activation.operations_payload().len();
        let payload_hash = activation.payload_hash();
        let activation_id = activation.activation_id();
        let header = activation.header().clone();
        let tag = activation.tag();
        let explicit_to = activation.explicit_to();
        let signer = activation.signer();
        let (frame, operations_payload_wire_start_offset_in_bytes) =
            serialize_external_activation_frame(&activation, &signature)?;
        let operations_payload = build_operations_payload_view_from_frame(
            &frame,
            operations_payload_wire_start_offset_in_bytes,
            operations_payload_len_in_bytes,
        )?;
        Ok(Self {
            frame,
            operations_payload,
            header,
            tag,
            explicit_to,
            signer,
            signature,
            payload_hash,
            activation_id,
        })
    }

    fn from_canonical_parts(
        header: ExternalActivationHeader,
        tag: ActivationTag,
        to: Option<EntityId>,
        signer: EddsaPublicKey,
        signature: EddsaSignature,
        operations_payload: ExternalActivationOperationsPayload,
    ) -> Result<Self, io::Error> {
        let activation = SignableGenExternalActivation::from_canonical_parts(
            header,
            tag,
            to,
            signer,
            operations_payload,
        );
        Self::from_unsigned_parts(activation, signature)
    }

    /// Creates a canonical external activation from already-canonical payload bytes.
    ///
    /// # Arguments
    ///
    /// * `header` - Canonical external activation header
    /// * `tag` - Optional activation tag encoded as `0` when unset
    /// * `to` - Optional explicit target entity for all encoded operations
    /// * `signer` - Signer public key bytes carried on the wire payload
    /// * `signature` - Signature over the canonical external activation preimage
    /// * `operations_payload` - Canonical opaque payload wrapper owned by the wire format
    ///
    /// # Returns
    ///
    /// Returns a canonical wire activation with derived `payload_hash` and
    /// `activation_id` computed from the stored payload bytes.
    #[builder]
    pub fn new(
        header: ExternalActivationHeader,
        #[builder(default = ActivationTag::ZERO)] tag: ActivationTag,
        to: Option<EntityId>,
        signer: EddsaPublicKey,
        signature: EddsaSignature,
        operations_payload: ExternalActivationOperationsPayload,
    ) -> Result<Self, io::Error> {
        Self::from_canonical_parts(header, tag, to, signer, signature, operations_payload)
    }

    /// Decodes a single canonical external activation from `frame` without
    /// copying the opaque payload bytes.
    pub fn from_borsh_bytes(frame: Bytes) -> Result<Self, GenExternalActivationWireError> {
        let (activation, trailing) = Self::from_borsh_prefix(frame)?;
        if !trailing.is_empty() {
            return Err(GenExternalActivationWireError::TrailingBytes {
                trailing_bytes: trailing.len(),
            });
        }
        Ok(activation)
    }

    /// Decodes one canonical external activation from the start of `frame`
    /// without copying the opaque payload bytes and returns the remaining bytes.
    pub fn from_borsh_prefix(
        frame: Bytes,
    ) -> Result<(Self, Bytes), GenExternalActivationWireError> {
        let mut reader = frame.as_ref();
        let header = ExternalActivationHeader::deserialize_reader(&mut reader)
            .map_err(GenExternalActivationWireError::HeaderDecode)?;
        let tag = ActivationTag::deserialize_reader(&mut reader)
            .map_err(GenExternalActivationWireError::TagDecode)?;
        let to = Option::<EntityId>::deserialize_reader(&mut reader)
            .map_err(GenExternalActivationWireError::TargetDecode)?;
        let signer = EddsaPublicKey::deserialize_reader(&mut reader)
            .map_err(GenExternalActivationWireError::SignerDecode)?;
        let signature = EddsaSignature::deserialize_reader(&mut reader)
            .map_err(GenExternalActivationWireError::SignatureDecode)?;
        let operations_payload_wire_start_offset_in_bytes =
            frame.len().checked_sub(reader.len()).ok_or(
                GenExternalActivationWireError::PayloadDecode(
                    BorshBytesWireError::PayloadEndOffsetOverflow,
                ),
            )?;
        let (operations_payload, trailing) =
            ExternalActivationOperationsPayload::from_borsh_prefix(
                frame.slice(operations_payload_wire_start_offset_in_bytes..),
            )
            .map_err(GenExternalActivationWireError::PayloadDecode)?;
        let activation_frame_end_offset_in_bytes = frame.len().checked_sub(trailing.len()).ok_or(
            GenExternalActivationWireError::PayloadDecode(
                BorshBytesWireError::PayloadEndOffsetOverflow,
            ),
        )?;
        let activation_frame = frame.slice(..activation_frame_end_offset_in_bytes);
        let payload_hash = SignableGenExternalActivation::compute_payload_hash(&operations_payload);
        let activation_id = SignableGenExternalActivation::compute_activation_id(
            &header,
            tag,
            to,
            signer,
            payload_hash,
        );
        let activation = Self {
            frame: activation_frame,
            operations_payload,
            header,
            tag,
            explicit_to: to,
            signer,
            signature,
            payload_hash,
            activation_id,
        };
        Ok((activation, trailing))
    }

    /// Returns the full canonical external activation frame.
    pub fn frame(&self) -> &Bytes {
        &self.frame
    }

    /// Returns the canonical external activation header.
    pub fn header(&self) -> &ExternalActivationHeader {
        &self.header
    }

    /// Returns the optional activation tag encoded as `0` when unset.
    pub const fn tag(&self) -> ActivationTag {
        self.tag
    }

    /// Returns the canonical target entity for the activation.
    pub fn to(&self) -> EntityId {
        SignableGenExternalActivation::resolve_target(self.explicit_to, self.signer)
    }

    /// Returns the signer public key recorded on the canonical wire activation.
    pub const fn signer(&self) -> EddsaPublicKey {
        self.signer
    }

    /// Returns the signature recorded on the canonical wire activation.
    pub const fn signature(&self) -> &EddsaSignature {
        &self.signature
    }

    /// Returns the canonical opaque payload bytes.
    ///
    /// These bytes are the source of truth for payload hashing in this wire model.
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
        SignableGenExternalActivation::build_signable_buffer(
            &self.header,
            self.tag,
            self.explicit_to,
            self.signer,
            self.payload_hash,
        )
    }
}

impl BorshSerialize for GenExternalActivation {
    fn serialize<W: io::Write>(&self, writer: &mut W) -> Result<(), io::Error> {
        writer.write_all(self.frame.as_ref())
    }
}

/// Reconstruct the GenExternalActivation from the serialized bytes.
/// Recomputes the derived fields from the stored payload bytes.
impl BorshDeserialize for GenExternalActivation {
    fn deserialize_reader<R: io::Read>(reader: &mut R) -> Result<Self, io::Error> {
        let header = ExternalActivationHeader::deserialize_reader(reader)?;
        let tag = ActivationTag::deserialize_reader(reader)?;
        let to = Option::<EntityId>::deserialize_reader(reader)?;
        let signer = EddsaPublicKey::deserialize_reader(reader)?;
        let signature = EddsaSignature::deserialize_reader(reader)?;
        let mut frame_bytes = Vec::new();
        header.serialize(&mut frame_bytes)?;
        tag.serialize(&mut frame_bytes)?;
        to.serialize(&mut frame_bytes)?;
        signer.serialize(&mut frame_bytes)?;
        signature.serialize(&mut frame_bytes)?;
        let operations_payload_wire_start_offset_in_bytes = frame_bytes.len();
        let operations_payload_len_in_bytes =
            read_borsh_bytes_frame_into_vec(reader, &mut frame_bytes)?;
        let frame = Bytes::from(frame_bytes);
        let operations_payload = build_operations_payload_view_from_frame(
            &frame,
            operations_payload_wire_start_offset_in_bytes,
            operations_payload_len_in_bytes,
        )?;
        let payload_hash = SignableGenExternalActivation::compute_payload_hash(&operations_payload);
        let activation_id = SignableGenExternalActivation::compute_activation_id(
            &header,
            tag,
            to,
            signer,
            payload_hash,
        );
        Ok(Self {
            frame,
            operations_payload,
            header,
            tag,
            explicit_to: to,
            signer,
            signature,
            payload_hash,
            activation_id,
        })
    }
}

/// Canonical read-only activation wire payload.
///
/// The raw `operations_payload` bytes are canonical and intentionally opaque in
/// this crate. Execution crates are responsible for interpreting those bytes,
/// and `to` is always the canonical target entity for the payload.
#[derive(Clone, Debug, PartialEq, Eq, Hash, BorshSerialize, BorshDeserialize)]
pub struct GenReadOnlyActivation {
    /// Canonical target entity for the read-only payload.
    to: EntityId,
    /// Canonical opaque payload bytes.
    operations_payload: ExternalActivationOperationsPayload,
}

impl GenReadOnlyActivation {
    /// Creates a canonical read-only activation from already-canonical payload bytes.
    ///
    /// # Arguments
    ///
    /// * `to` - Canonical target entity for all encoded read-only operations
    /// * `operations_payload` - Canonical opaque payload wrapper owned by the wire format
    ///
    /// # Returns
    ///
    /// Returns the canonical read-only activation value.
    pub fn new(to: EntityId, operations_payload: ExternalActivationOperationsPayload) -> Self {
        Self {
            to,
            operations_payload,
        }
    }

    /// Returns the canonical target entity for the read-only activation.
    pub const fn to(&self) -> EntityId {
        self.to
    }

    /// Returns the canonical opaque payload bytes.
    pub fn operations_payload(&self) -> &[u8] {
        self.operations_payload.as_slice()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gen_crypto::sha256_hasher::hash_to_h256;
    use rstest::{fixture, rstest};
    use vm_primitives::external_activation::test_utils::TEST_CHAIN_ID;

    #[fixture]
    fn external_activation_header() -> ExternalActivationHeader {
        ExternalActivationHeader::builder()
            .version(EXTERNAL_ACTIVATION_VERSION)
            .chain_id(TEST_CHAIN_ID)
            .valid_until_block(BlockIndex::new(42))
            .payload_encoding_version(EXTERNAL_ACTIVATION_PAYLOAD_ENCODING_VERSION)
            .build()
    }

    fn test_signer_public_key(byte: u8) -> EddsaPublicKey {
        EddsaPublicKey::from([byte; 32])
    }

    #[rstest]
    fn gen_external_activation_serialization_matches_canonical_wire_layout(
        external_activation_header: ExternalActivationHeader,
    ) {
        let header = external_activation_header;
        let to = EntityId::from_u64(7);
        let signer = test_signer_public_key(8);
        let signature = EddsaSignature::new([9; 64]);
        let operations_payload = ExternalActivationOperationsPayload::new(vec![1, 2, 3, 4, 5]);
        let activation = GenExternalActivation::from_canonical_parts(
            header.clone(),
            ActivationTag::ZERO,
            Some(to),
            signer,
            signature,
            operations_payload.clone(),
        )
        .expect("canonical external activation should build");
        let mut expected_bytes = Vec::new();
        header
            .serialize(&mut expected_bytes)
            .expect("header should serialize");
        ActivationTag::ZERO
            .serialize(&mut expected_bytes)
            .expect("tag should serialize");
        Some(to)
            .serialize(&mut expected_bytes)
            .expect("to should serialize");
        signer
            .serialize(&mut expected_bytes)
            .expect("signer should serialize");
        signature
            .serialize(&mut expected_bytes)
            .expect("signature should serialize");
        operations_payload
            .serialize(&mut expected_bytes)
            .expect("payload should serialize");

        let actual_bytes =
            borsh::to_vec(&activation).expect("canonical external activation should serialize");

        assert_eq!(actual_bytes, expected_bytes);
        assert_eq!(activation.frame().as_ref(), expected_bytes.as_slice());
    }

    #[rstest]
    fn unsigned_gen_external_activation_into_signed_preserves_derived_fields(
        external_activation_header: ExternalActivationHeader,
    ) {
        let header = external_activation_header;
        let to = EntityId::from_u64(7);
        let signer = test_signer_public_key(8);
        let unsigned_activation = SignableGenExternalActivation::builder()
            .header(header)
            .to(to)
            .signer(signer)
            .operations_payload(ExternalActivationOperationsPayload::new(vec![
                1, 2, 3, 4, 5,
            ]))
            .build();
        let expected_payload_hash = unsigned_activation.payload_hash();
        let expected_activation_id = unsigned_activation.activation_id();
        let expected_signable_buffer = unsigned_activation.signable_buffer();
        let signature = EddsaSignature::new([9; 64]);

        let signed_activation = unsigned_activation
            .into_signed(signature)
            .expect("signed activation should build");

        assert_eq!(signed_activation.signature(), &signature);
        assert_eq!(signed_activation.payload_hash(), expected_payload_hash);
        assert_eq!(signed_activation.activation_id(), expected_activation_id);
        assert_eq!(
            signed_activation.signable_buffer(),
            expected_signable_buffer
        );
    }

    #[rstest]
    fn gen_external_activation_recomputes_derived_fields_on_deserialize(
        external_activation_header: ExternalActivationHeader,
    ) {
        let header = external_activation_header;
        let to = EntityId::from_u64(7);
        let signer = test_signer_public_key(8);
        let signature = EddsaSignature::new([9; 64]);
        let operations_payload = vec![1, 2, 3, 4];
        let mut activation = GenExternalActivation::from_canonical_parts(
            header,
            ActivationTag::ZERO,
            Some(to),
            signer,
            signature,
            operations_payload.into(),
        )
        .expect("canonical external activation should build");
        let expected_payload_hash = activation.payload_hash();
        let expected_activation_id = activation.activation_id();
        activation.payload_hash = H256::from_bytes([11; 32]);
        activation.activation_id =
            ActivationId::new(H256::from_bytes([12; 32]), EntityId::from_u64(13));

        let bytes =
            borsh::to_vec(&activation).expect("canonical external activation should serialize");
        let decoded = borsh::from_slice::<GenExternalActivation>(&bytes)
            .expect("canonical external activation should deserialize");

        assert_eq!(decoded.payload_hash(), expected_payload_hash);
        assert_eq!(decoded.activation_id(), expected_activation_id);
    }

    #[rstest]
    fn gen_external_activation_hashes_stored_operations_payload_bytes(
        external_activation_header: ExternalActivationHeader,
    ) {
        let header = external_activation_header;
        let to = EntityId::from_u64(7);
        let signer = test_signer_public_key(8);
        let signature = EddsaSignature::new([9; 64]);

        let activation_a = GenExternalActivation::from_canonical_parts(
            header.clone(),
            ActivationTag::ZERO,
            Some(to),
            signer,
            signature,
            vec![1, 2, 3, 4].into(),
        )
        .expect("canonical external activation should build");
        let activation_b = GenExternalActivation::from_canonical_parts(
            header,
            ActivationTag::ZERO,
            Some(to),
            signer,
            signature,
            vec![1, 2, 3, 5].into(),
        )
        .expect("canonical external activation should build");

        assert_ne!(activation_a.payload_hash(), activation_b.payload_hash());
        assert_ne!(activation_a.activation_id(), activation_b.activation_id());
    }

    #[rstest]
    fn signable_buffer_and_activation_id_change_when_only_tag_changes(
        external_activation_header: ExternalActivationHeader,
    ) {
        let header = external_activation_header;
        let to = EntityId::from_u64(7);
        let signer = test_signer_public_key(8);
        let operations_payload = ExternalActivationOperationsPayload::new(vec![1, 2, 3, 4]);

        let activation_a = SignableGenExternalActivation::builder()
            .header(header.clone())
            .to(to)
            .signer(signer)
            .operations_payload(operations_payload.clone())
            .build();
        let activation_b = SignableGenExternalActivation::builder()
            .header(header)
            .tag(ActivationTag::new(7))
            .to(to)
            .signer(signer)
            .operations_payload(operations_payload)
            .build();

        assert_ne!(activation_a.tag(), activation_b.tag());
        assert_eq!(activation_a.payload_hash(), activation_b.payload_hash());
        assert_ne!(
            activation_a.signable_buffer().as_array(),
            activation_b.signable_buffer().as_array()
        );
        assert_ne!(activation_a.activation_id(), activation_b.activation_id());
    }

    #[rstest]
    fn gen_external_activation_deserialize_uses_signer_when_to_missing(
        external_activation_header: ExternalActivationHeader,
    ) {
        let header = external_activation_header;
        let signer = test_signer_public_key(8);
        let signer_entity = signer.to_entity_id();
        let activation = GenExternalActivation::from_canonical_parts(
            header,
            ActivationTag::ZERO,
            None,
            signer,
            EddsaSignature::new([9; 64]),
            vec![1, 2, 3, 4].into(),
        )
        .expect("canonical external activation should build");
        let expected_payload_hash = activation.payload_hash();
        let expected_activation_id = activation.activation_id();
        let bytes =
            borsh::to_vec(&activation).expect("canonical external activation should serialize");
        let decoded = borsh::from_slice::<GenExternalActivation>(&bytes)
            .expect("canonical external activation should deserialize");

        assert_eq!(decoded.to(), signer_entity);
        assert_eq!(decoded.activation_id().entity_id(), signer_entity);
        assert_eq!(decoded.signer(), signer);
        assert_eq!(decoded.payload_hash(), expected_payload_hash);
        assert_eq!(decoded.activation_id(), expected_activation_id);
    }

    #[rstest]
    fn gen_external_activation_zero_copy_decode_from_borsh_bytes(
        external_activation_header: ExternalActivationHeader,
    ) {
        let activation = GenExternalActivation::from_canonical_parts(
            external_activation_header,
            ActivationTag::ZERO,
            Some(EntityId::from_u64(7)),
            test_signer_public_key(8),
            EddsaSignature::new([9; 64]),
            vec![1, 2, 3, 4].into(),
        )
        .expect("canonical external activation should build");
        let frame = Bytes::from(
            borsh::to_vec(&activation).expect("canonical external activation should serialize"),
        );
        let payload_offset_in_bytes = frame
            .len()
            .checked_sub(activation.operations_payload().len())
            .and_then(|len_without_payload| len_without_payload.checked_sub(size_of::<u32>()))
            .expect("payload offset should fit in usize");
        let decoded = GenExternalActivation::from_borsh_bytes(frame.clone())
            .expect("canonical external activation should decode from Bytes");

        assert_eq!(decoded, activation);
        assert_eq!(decoded.frame().as_ref(), frame.as_ref());
        assert_eq!(decoded.frame().as_ptr() as usize, frame.as_ptr() as usize);
        assert_eq!(
            decoded.operations_payload().as_ptr() as usize,
            frame.as_ptr() as usize + payload_offset_in_bytes + size_of::<u32>()
        );
    }

    #[rstest]
    fn gen_external_activation_zero_copy_decode_from_borsh_prefix_preserves_trailing_bytes(
        external_activation_header: ExternalActivationHeader,
    ) {
        let activation = GenExternalActivation::from_canonical_parts(
            external_activation_header,
            ActivationTag::ZERO,
            Some(EntityId::from_u64(7)),
            test_signer_public_key(8),
            EddsaSignature::new([9; 64]),
            vec![1, 2, 3, 4].into(),
        )
        .expect("canonical external activation should build");
        let mut bytes =
            borsh::to_vec(&activation).expect("canonical external activation should serialize");
        bytes.extend_from_slice(b"tail");
        let frame = Bytes::from(bytes);

        let (decoded, trailing) = GenExternalActivation::from_borsh_prefix(frame)
            .expect("canonical external activation prefix decode should succeed");

        assert_eq!(decoded, activation);
        assert_eq!(trailing.as_ref(), b"tail");
    }

    #[rstest]
    fn gen_external_activation_from_borsh_prefix_reports_tag_decode_error(
        external_activation_header: ExternalActivationHeader,
    ) {
        let frame = Bytes::from(
            borsh::to_vec(&external_activation_header)
                .expect("canonical external activation header should serialize"),
        );

        let err = GenExternalActivation::from_borsh_prefix(frame)
            .expect_err("missing tag bytes should fail tag decoding");

        assert!(matches!(err, GenExternalActivationWireError::TagDecode(_)));
    }

    #[test]
    fn gen_external_activation_matches_hard_coded_hash_regression_values() {
        let to = EntityId::from_u64(0x0102_0304_0506_0708);
        let header = ExternalActivationHeader::builder()
            .version(EXTERNAL_ACTIVATION_VERSION)
            .chain_id(ChainId::new(0x0D0C_0B0A))
            .valid_until_block(BlockIndex::new(0x0011_2233_4455_6677))
            .payload_encoding_version(EXTERNAL_ACTIVATION_PAYLOAD_ENCODING_VERSION)
            .build();
        let activation = GenExternalActivation::from_canonical_parts(
            header.clone(),
            ActivationTag::ZERO,
            Some(to),
            test_signer_public_key(9),
            EddsaSignature::new([0x44; 64]),
            vec![0xAA, 0x10, 0xBB, 0x20, 0xCC, 0x30].into(),
        )
        .expect("canonical external activation should build");
        let expected_payload_hash = H256::from_bytes([
            226, 219, 218, 146, 201, 232, 19, 34, 24, 88, 6, 223, 86, 36, 8, 53, 225, 202, 245,
            141, 90, 25, 110, 206, 9, 137, 19, 250, 51, 66, 48, 216,
        ]);
        let expected_activation_hash = H256::from_bytes([
            0x2f, 0xd7, 0x3d, 0xf7, 0x13, 0x33, 0xe4, 0xc8, 0xb3, 0xe6, 0xf0, 0xf3, 0xff, 0xfa,
            0x7c, 0x5e, 0x46, 0xf8, 0x8f, 0x02, 0x25, 0xd8, 0x65, 0xc1, 0xa3, 0x89, 0x3c, 0xff,
            0x86, 0xef, 0x85, 0xe4,
        ]);
        let mut expected_signable_buffer =
            [0u8; signable_activation_data::SIGNABLE_BUFFER_LEN_IN_BYTES];
        expected_signable_buffer[0] = header.version().as_u8();
        expected_signable_buffer[1..5].copy_from_slice(&header.chain_id().to_le_bytes());
        expected_signable_buffer[5..37].copy_from_slice(to.as_array());
        expected_signable_buffer[37..45].copy_from_slice(&header.valid_until_block().to_le_bytes());
        expected_signable_buffer[45] = header.payload_encoding_version().as_u8();
        expected_signable_buffer[46..50].copy_from_slice(&ActivationTag::ZERO.to_le_bytes());
        expected_signable_buffer[50..signable_activation_data::SIGNABLE_BUFFER_LEN_IN_BYTES]
            .copy_from_slice(expected_payload_hash.as_array());

        assert_eq!(activation.payload_hash(), expected_payload_hash);
        assert_eq!(
            activation.signable_buffer().as_array(),
            &expected_signable_buffer
        );
        assert_eq!(
            activation.activation_id(),
            ActivationId::new(expected_activation_hash, to)
        );
        assert_eq!(
            hash_to_h256(expected_signable_buffer),
            expected_activation_hash
        );
    }

    #[test]
    fn gen_read_only_activation_serialization_matches_canonical_wire_layout() {
        let to = EntityId::from_u64(21);
        let operations_payload = ExternalActivationOperationsPayload::new(vec![5, 6, 7]);
        let activation = GenReadOnlyActivation::new(to, operations_payload.clone());
        let mut expected_bytes = Vec::new();
        to.serialize(&mut expected_bytes)
            .expect("to should serialize");
        operations_payload
            .serialize(&mut expected_bytes)
            .expect("payload should serialize");

        let bytes =
            borsh::to_vec(&activation).expect("canonical read-only activation should serialize");

        assert_eq!(bytes, expected_bytes);
    }

    #[test]
    fn gen_read_only_activation_round_trips_canonical_payload() {
        let activation = GenReadOnlyActivation::new(
            EntityId::from_u64(21),
            ExternalActivationOperationsPayload::new(vec![5, 6, 7]),
        );
        let bytes =
            borsh::to_vec(&activation).expect("canonical read-only activation should serialize");
        let decoded = borsh::from_slice::<GenReadOnlyActivation>(&bytes)
            .expect("canonical read-only activation should deserialize");

        assert_eq!(decoded.to(), activation.to());
        assert_eq!(
            decoded.operations_payload(),
            activation.operations_payload()
        );
    }
}
