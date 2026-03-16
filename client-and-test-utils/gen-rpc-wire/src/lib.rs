//! RPC wire types for submit_activation and view.
//!
//! This crate owns the canonical activation wire models shared across RPC,
//! clients, and execution-facing boundaries without depending on execution
//! backend crates.

use bon::{Builder, bon};
use borsh::{BorshDeserialize, BorshSerialize, io};
use ecalls::types::ComponentCall;
pub use gen_activation_wire::{
    GenWireExternalOperation, GenWireReadOnlyOperation, GvmExternal, GvmWireExternalOperation,
    GvmWireReadOnlyOperation, SerializedOperation, WireOperationsPayloadCodecError,
    decode_external_operations_payload, decode_read_only_operations_payload,
    encode_external_operations_payload, encode_read_only_operations_payload,
};
use static_assertions::const_assert_eq;
pub use vm_primitives::{
    ActivationId, BlockIndex, EddsaPublicKey, EddsaSignature, EntityId, H256,
    external_activation::{
        ChainId, ExternalActivationVersion,
        PAYLOAD_ENCODING_VERSION as EXTERNAL_ACTIVATION_PAYLOAD_ENCODING_VERSION,
        PayloadEncodingVersion, VERSION as EXTERNAL_ACTIVATION_VERSION,
    },
};

mod signable_activation_data;

pub use signable_activation_data::{
    ExternalActivationHeader, ExternalActivationOperationsPayload,
    ExternalActivationSignableBuffer, SignableGenExternalActivation,
};

const SIGNABLE_BUFFER_LEN_IN_BYTES: usize = 86;
const VERSION_LEN_IN_BYTES: usize = 1;
const CHAIN_ID_LEN_IN_BYTES: usize = 4;
const ENTITY_ID_LEN_IN_BYTES: usize = 32;
const VALID_UNTIL_BLOCK_LEN_IN_BYTES: usize = 16;
const PAYLOAD_ENCODING_VERSION_LEN_IN_BYTES: usize = 1;
const PAYLOAD_HASH_LEN_IN_BYTES: usize = 32;

const VERSION_OFFSET_IN_BYTES: usize = 0;
const CHAIN_ID_OFFSET_IN_BYTES: usize = VERSION_OFFSET_IN_BYTES + VERSION_LEN_IN_BYTES;
const TO_OFFSET_IN_BYTES: usize = CHAIN_ID_OFFSET_IN_BYTES + CHAIN_ID_LEN_IN_BYTES;
const VALID_UNTIL_BLOCK_OFFSET_IN_BYTES: usize = TO_OFFSET_IN_BYTES + ENTITY_ID_LEN_IN_BYTES;
const PAYLOAD_ENCODING_VERSION_OFFSET_IN_BYTES: usize =
    VALID_UNTIL_BLOCK_OFFSET_IN_BYTES + VALID_UNTIL_BLOCK_LEN_IN_BYTES;
const PAYLOAD_HASH_OFFSET_IN_BYTES: usize =
    PAYLOAD_ENCODING_VERSION_OFFSET_IN_BYTES + PAYLOAD_ENCODING_VERSION_LEN_IN_BYTES;

const_assert_eq!(
    PAYLOAD_HASH_OFFSET_IN_BYTES + PAYLOAD_HASH_LEN_IN_BYTES,
    SIGNABLE_BUFFER_LEN_IN_BYTES
);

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
    /// Canonical unsigned activation data shared with the signable preimage.
    signable_activation: SignableGenExternalActivation,
    /// Signature over the canonical activation preimage.
    signature: EddsaSignature,
}

#[bon]
impl GenExternalActivation {
    fn from_unsigned_parts(
        activation: SignableGenExternalActivation,
        signature: EddsaSignature,
    ) -> Self {
        Self {
            signable_activation: activation,
            signature,
        }
    }

    fn from_canonical_parts(
        header: ExternalActivationHeader,
        to: Option<EntityId>,
        signer: EddsaPublicKey,
        signature: EddsaSignature,
        operations_payload: ExternalActivationOperationsPayload,
    ) -> Self {
        let activation = SignableGenExternalActivation::from_canonical_parts(
            header,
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
        to: Option<EntityId>,
        signer: EddsaPublicKey,
        signature: EddsaSignature,
        operations_payload: ExternalActivationOperationsPayload,
    ) -> Self {
        Self::from_canonical_parts(header, to, signer, signature, operations_payload)
    }

    /// Returns the canonical external activation header.
    pub fn header(&self) -> &ExternalActivationHeader {
        self.signable_activation.header()
    }

    /// Returns the canonical target entity for the activation.
    pub fn to(&self) -> EntityId {
        self.signable_activation.to()
    }

    /// Returns the signer public key recorded on the canonical wire activation.
    pub const fn signer(&self) -> EddsaPublicKey {
        self.signable_activation.signer()
    }

    /// Returns the signature recorded on the canonical wire activation.
    pub const fn signature(&self) -> &EddsaSignature {
        &self.signature
    }

    /// Returns the canonical opaque payload bytes.
    ///
    /// These bytes are the source of truth for payload hashing in this wire model.
    pub fn operations_payload(&self) -> &[u8] {
        self.signable_activation.operations_payload()
    }

    /// Returns the payload hash derived from the stored canonical payload bytes.
    pub const fn payload_hash(&self) -> H256 {
        self.signable_activation.payload_hash()
    }

    /// Returns the activation ID derived from the header, `to`, and payload hash.
    pub const fn activation_id(&self) -> ActivationId {
        self.signable_activation.activation_id()
    }

    /// Returns the canonical 86-byte signable buffer (pre-image) for this
    /// activation. Signers use this buffer as the message to sign.
    pub fn signable_buffer(&self) -> ExternalActivationSignableBuffer {
        self.signable_activation.signable_buffer()
    }
}

impl BorshSerialize for GenExternalActivation {
    fn serialize<W: io::Write>(&self, writer: &mut W) -> Result<(), io::Error> {
        self.signable_activation.header().serialize(writer)?;
        self.signable_activation.explicit_to().serialize(writer)?;
        self.signable_activation.signer().serialize(writer)?;
        self.signature.serialize(writer)?;
        self.signable_activation
            .operations_payload_wire()
            .serialize(writer)?;
        Ok(())
    }
}

/// Reconstruct the GenExternalActivation from the serialized bytes.
/// Recomputes the derived fields from the stored payload bytes.
impl BorshDeserialize for GenExternalActivation {
    fn deserialize_reader<R: io::Read>(reader: &mut R) -> Result<Self, io::Error> {
        let header = ExternalActivationHeader::deserialize_reader(reader)?;
        let to = Option::<EntityId>::deserialize_reader(reader)?;
        let signer = EddsaPublicKey::deserialize_reader(reader)?;
        let signature = EddsaSignature::deserialize_reader(reader)?;
        let operations_payload = ExternalActivationOperationsPayload::deserialize_reader(reader)?;
        let activation = SignableGenExternalActivation::from_canonical_parts(
            header,
            to,
            signer,
            operations_payload,
        );
        Ok(activation.into_signed(signature))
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

/// Legacy payload for `submit_activation`.
///
/// This `ComponentCall`-specific DTO remains temporarily for the migration
/// period while RPC and SDK code still translate into backend activation types.
#[derive(Clone, Debug, BorshSerialize, BorshDeserialize, Builder)]
pub struct ExternalActivation {
    /// The component call (target, call_data, optional metadata).
    pub component_call: ComponentCall,
    /// Optional activation target. If absent, signer is used as target.
    pub to: Option<EntityId>,
    /// Signer public key bytes.
    pub signer: EddsaPublicKey,
    /// Signature over the canonical external activation payload.
    pub signature: EddsaSignature,
    /// Activation format version.
    pub version: ExternalActivationVersion,
    /// Network chain id.
    pub chain_id: ChainId,
    /// Maximum block index at which this activation is valid.
    pub valid_until_block: BlockIndex,
    /// Payload list encoding version for canonical hashing.
    pub payload_encoding_version: PayloadEncodingVersion,
}

/// Legacy payload for `view`: component call plus sender (gas payer).
///
/// This stays available during the migration while the read-only RPC path still
/// translates from `ComponentCall`-based inputs.
#[derive(Clone, Debug, BorshSerialize, BorshDeserialize)]
pub struct ReadOnlyActivation {
    /// The component call (target, call_data, optional metadata).
    pub component_call: ComponentCall,
    /// Entity ID of the caller (used as gas payer).
    pub sender_entity_id: EntityId,
}

impl ReadOnlyActivation {
    /// Creates a view payload from a component call and sender entity ID.
    ///
    /// # Arguments
    ///
    /// * `component_call` - Legacy component call payload used by the pre-migration RPC flow
    /// * `sender_entity_id` - Entity charged as the caller in the legacy view flow
    ///
    /// # Returns
    ///
    /// Returns the legacy read-only activation payload.
    pub fn new(component_call: ComponentCall, sender_entity_id: EntityId) -> Self {
        Self {
            component_call,
            sender_entity_id,
        }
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

    #[rstest]
    fn gen_external_activation_serialization_matches_canonical_wire_layout(
        external_activation_header: ExternalActivationHeader,
    ) {
        let header = external_activation_header;
        let to = EntityId::from_u64(7);
        let signer = EddsaPublicKey::from(EntityId::from_u64(8));
        let signature = EddsaSignature::new([9; 64]);
        let operations_payload = ExternalActivationOperationsPayload::new(vec![1, 2, 3, 4, 5]);
        let activation = GenExternalActivation::from_canonical_parts(
            header.clone(),
            Some(to),
            signer,
            signature,
            operations_payload.clone(),
        );
        let mut expected_bytes = Vec::new();
        header
            .serialize(&mut expected_bytes)
            .expect("header should serialize");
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
    }

    #[rstest]
    fn unsigned_gen_external_activation_into_signed_preserves_derived_fields(
        external_activation_header: ExternalActivationHeader,
    ) {
        let header = external_activation_header;
        let to = EntityId::from_u64(7);
        let signer = EddsaPublicKey::from(EntityId::from_u64(8));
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

        let signed_activation = unsigned_activation.into_signed(signature);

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
        let signer = EddsaPublicKey::from(EntityId::from_u64(8));
        let signature = EddsaSignature::new([9; 64]);
        let operations_payload = vec![1, 2, 3, 4];
        let mut activation = GenExternalActivation::from_canonical_parts(
            header,
            Some(to),
            signer,
            signature,
            operations_payload.into(),
        );
        let expected_payload_hash = activation.payload_hash();
        let expected_activation_id = activation.activation_id();
        activation
            .signable_activation
            .overwrite_derived_fields_for_test(
                H256::from_bytes([11; 32]),
                ActivationId::new(H256::from_bytes([12; 32]), EntityId::from_u64(13)),
            );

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
        let signer = EddsaPublicKey::from(EntityId::from_u64(8));
        let signature = EddsaSignature::new([9; 64]);

        let activation_a = GenExternalActivation::from_canonical_parts(
            header.clone(),
            Some(to),
            signer,
            signature,
            vec![1, 2, 3, 4].into(),
        );
        let activation_b = GenExternalActivation::from_canonical_parts(
            header,
            Some(to),
            signer,
            signature,
            vec![1, 2, 3, 5].into(),
        );

        assert_ne!(activation_a.payload_hash(), activation_b.payload_hash());
        assert_ne!(activation_a.activation_id(), activation_b.activation_id());
    }

    #[rstest]
    fn gen_external_activation_deserialize_uses_signer_when_to_missing(
        external_activation_header: ExternalActivationHeader,
    ) {
        let header = external_activation_header;
        let signer_entity = EntityId::from_u64(8);
        let signer = EddsaPublicKey::from(signer_entity);
        let activation = GenExternalActivation::from_canonical_parts(
            header,
            None,
            signer,
            EddsaSignature::new([9; 64]),
            vec![1, 2, 3, 4].into(),
        );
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

    #[test]
    fn gen_external_activation_matches_hard_coded_hash_regression_values() {
        let to = EntityId::from_u64(0x0102_0304_0506_0708);
        let header = ExternalActivationHeader::builder()
            .version(EXTERNAL_ACTIVATION_VERSION)
            .chain_id(ChainId::new(0x0D0C_0B0A))
            .valid_until_block(BlockIndex::new(0x0011_2233_4455_6677_8899_AABB_CCDD_EEFF))
            .payload_encoding_version(EXTERNAL_ACTIVATION_PAYLOAD_ENCODING_VERSION)
            .build();
        let activation = GenExternalActivation::from_canonical_parts(
            header.clone(),
            Some(to),
            EddsaPublicKey::from(EntityId::from_u64(9)),
            EddsaSignature::new([0x44; 64]),
            vec![0xAA, 0x10, 0xBB, 0x20, 0xCC, 0x30].into(),
        );
        let expected_payload_hash = H256::from_bytes([
            226, 219, 218, 146, 201, 232, 19, 34, 24, 88, 6, 223, 86, 36, 8, 53, 225, 202, 245,
            141, 90, 25, 110, 206, 9, 137, 19, 250, 51, 66, 48, 216,
        ]);
        let expected_activation_hash = H256::from_bytes([
            57, 15, 26, 51, 175, 160, 234, 71, 239, 122, 53, 227, 87, 151, 203, 111, 111, 138, 254,
            198, 161, 168, 7, 82, 228, 112, 126, 96, 210, 215, 139, 172,
        ]);
        let mut expected_signable_buffer = [0u8; SIGNABLE_BUFFER_LEN_IN_BYTES];
        expected_signable_buffer[0] = header.version().as_u8();
        expected_signable_buffer[1..5].copy_from_slice(&header.chain_id().to_le_bytes());
        expected_signable_buffer[5..37].copy_from_slice(to.as_array());
        expected_signable_buffer[37..53].copy_from_slice(&header.valid_until_block().to_le_bytes());
        expected_signable_buffer[53] = header.payload_encoding_version().as_u8();
        expected_signable_buffer[54..SIGNABLE_BUFFER_LEN_IN_BYTES]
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
