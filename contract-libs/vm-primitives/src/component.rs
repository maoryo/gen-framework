#[cfg(not(feature = "std"))]
use alloc::format;
#[cfg(not(feature = "std"))]
use alloc::string::String;
use borsh::{BorshDeserialize, BorshSerialize};
use core::fmt;
use core::str::FromStr;
use digest::Digest;
use gen_contract_metadata_macros::DescribeAbi;
use gen_digest::HashDigest;
use gen_serialization::GenSafeSerialize;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use zerocopy_derive::{FromBytes, Immutable, IntoBytes, KnownLayout};

use crate::{EntityId, VmId};

/// Error returned when a [`VmComponentIndex`] increment would overflow `u32::MAX`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct ComponentIndexOverflow;

impl fmt::Display for ComponentIndexOverflow {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "VmComponentIndex overflow")
    }
}

/// An index that identifies a specific component within a virtual machine.
///
/// VM component indices provide a way to uniquely identify different components
/// that can run within a specific virtual machine. Each component
/// gets its own index within the VM's namespace, allowing for organized
/// component management and execution routing.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialOrd,
    Ord,
    PartialEq,
    Eq,
    Hash,
    BorshSerialize,
    BorshDeserialize,
    DescribeAbi,
    FromBytes,
    IntoBytes,
    KnownLayout,
    Immutable,
    serde::Serialize,
    serde::Deserialize,
)]
#[cfg_attr(feature = "std", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[repr(transparent)]
pub struct VmComponentIndex(u32);

impl VmComponentIndex {
    /// Creates a new VM component index with the specified value.
    pub const fn new(value: u32) -> Self {
        Self(value)
    }

    /// Returns a new component index incremented by one.
    ///
    /// Returns [`ComponentIndexOverflow`] if incrementing would overflow.
    pub fn increment_by_one(self) -> Result<Self, ComponentIndexOverflow> {
        Ok(Self(self.0.checked_add(1).ok_or(ComponentIndexOverflow)?))
    }
}

impl fmt::Display for VmComponentIndex {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl From<VmComponentIndex> for u32 {
    fn from(index: VmComponentIndex) -> Self {
        index.0
    }
}

impl HashDigest for VmComponentIndex {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        state.update(self.0.to_le_bytes());
    }
}

impl GenSafeSerialize for VmComponentIndex {}

/// A component identifier scoped to an entity.
///
/// Serialized over JSON as a `0x`-prefixed hex string of the 37-byte
/// `to_serialized_bytes()` layout (entity ID + component index + VM ID byte).
#[derive(Clone, Debug, PartialEq, Eq, Hash, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct ComponentId {
    entity: EntityId,
    internal: EntityComponentId,
}

/// Length in bytes of the serialized `ComponentId` representation (296 bits).
pub const COMPONENT_ID_BYTES_LEN: usize = 37;

/// Errors that can occur while converting serialized component identifier bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum ComponentIdBytesError {
    #[error("ComponentId serialization must be {COMPONENT_ID_BYTES_LEN} bytes, got {actual}")]
    InvalidLength { actual: usize },
    #[error("invalid VmId byte {value:#x} at offset {offset}")]
    InvalidVmId { value: u8, offset: usize },
}

impl ComponentId {
    /// Creates a new component identifier.
    pub fn new(entity: EntityId, internal: EntityComponentId) -> Self {
        Self { entity, internal }
    }

    /// Returns the VM component index.
    pub fn component_index(&self) -> VmComponentIndex {
        self.internal.index
    }

    /// Returns the VM identifier.
    pub fn vm_id(&self) -> VmId {
        self.internal.vm_id
    }

    /// Returns the owning entity.
    pub fn entity(&self) -> &EntityId {
        &self.entity
    }

    /// Returns the internal entity component id.
    pub fn entity_component_id(&self) -> EntityComponentId {
        self.internal
    }

    /// Serializes this component identifier into a fixed-length byte array used by RPC interfaces.
    ///
    /// # Returns
    ///
    /// A fixed-length byte array representing the component identifier
    ///
    /// # Notes
    /// - TODO: CORE-357 - https://linear.app/genlabs/issue/CORE-357/make-componentid-self-serialize-into-a-human-readable-id
    ///   Remove this method and implement a Serialize impl trait
    pub fn to_serialized_bytes(&self) -> [u8; COMPONENT_ID_BYTES_LEN] {
        let mut bytes = [0u8; COMPONENT_ID_BYTES_LEN];
        bytes[..32].copy_from_slice(self.entity.as_array());
        let index: u32 = self.internal.index.into();
        bytes[32..36].copy_from_slice(&index.to_le_bytes());
        bytes[36] = self.internal.vm_id as u8;
        bytes
    }

    /// Reconstructs a component identifier from the serialized byte representation used by RPC interfaces.
    ///
    /// # Arguments
    ///
    /// * `bytes` - The byte array to reconstruct the component identifier from
    ///
    /// # Returns
    ///
    /// A new `ComponentId` reconstructed from the byte array
    ///
    /// # Errors
    ///
    /// - `ComponentIdBytesError::InvalidLength { actual }` if the byte slice does
    ///   not match the required length of `COMPONENT_ID_BYTES_LEN`.
    /// - `ComponentIdBytesError::InvalidVmId { value, offset }` if the VM id byte
    ///   does not correspond to a known `VmId`.
    ///
    /// # Notes
    /// - TODO: CORE-357 - https://linear.app/genlabs/issue/CORE-357/make-componentid-self-serialize-into-a-human-readable-id
    ///   Remove this method and implement a Deserialize impl trait
    pub fn try_from_serialized_bytes(bytes: &[u8]) -> Result<Self, ComponentIdBytesError> {
        use crate::H256;

        if bytes.len() != COMPONENT_ID_BYTES_LEN {
            return Err(ComponentIdBytesError::InvalidLength {
                actual: bytes.len(),
            });
        }
        let mut entity_bytes = [0u8; 32];
        entity_bytes.copy_from_slice(&bytes[..32]);
        let entity = EntityId::new(H256::from(entity_bytes));

        let mut index_bytes = [0u8; 4];
        index_bytes.copy_from_slice(&bytes[32..36]);
        let index_value = u32::from_le_bytes(index_bytes);
        let index = VmComponentIndex::new(index_value);

        let vm_id = VmId::try_from(bytes[36]).map_err(|_| ComponentIdBytesError::InvalidVmId {
            value: bytes[36],
            offset: 36,
        })?;
        let internal = EntityComponentId::new(index, vm_id);
        Ok(ComponentId::new(entity, internal))
    }
}

impl HashDigest for ComponentId {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        self.entity.hash_digest(state);
        self.internal.hash_digest(state);
    }
}

impl fmt::Display for ComponentId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}[{}/{}]",
            self.entity, self.internal.vm_id, self.internal.index
        )
    }
}

#[cfg(feature = "std")]
gen_serialization::impl_hex_json_schema!(ComponentId, COMPONENT_ID_BYTES_LEN);

/// Error returned when parsing a `ComponentId` from a hex string fails.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum ComponentIdParseError {
    #[error("ComponentId must start with 0x prefix")]
    MissingPrefix,
    #[error("invalid hex in ComponentId: {0}")]
    InvalidHex(String),
    #[error(transparent)]
    InvalidBytes(#[from] ComponentIdBytesError),
}

impl FromStr for ComponentId {
    type Err = ComponentIdParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let hex_str = s
            .strip_prefix("0x")
            .ok_or(ComponentIdParseError::MissingPrefix)?;
        let expected_hex_len = COMPONENT_ID_BYTES_LEN.saturating_mul(2);
        if hex_str.len() != expected_hex_len {
            return Err(ComponentIdBytesError::InvalidLength {
                actual: hex_str.len() / 2,
            }
            .into());
        }
        let bytes =
            hex::decode(hex_str).map_err(|e| ComponentIdParseError::InvalidHex(format!("{e}")))?;
        Ok(Self::try_from_serialized_bytes(&bytes)?)
    }
}

impl Serialize for ComponentId {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let hex_str = format!("0x{}", hex::encode(self.to_serialized_bytes()));
        serializer.serialize_str(&hex_str)
    }
}

impl<'de> Deserialize<'de> for ComponentId {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let s = <String as Deserialize>::deserialize(deserializer)?;
        s.parse().map_err(serde::de::Error::custom)
    }
}

/// Identifies a specific component within an entity's namespace.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct EntityComponentId {
    index: VmComponentIndex,
    vm_id: VmId,
}

impl EntityComponentId {
    /// Creates a new entity component identifier.
    pub const fn new(index: VmComponentIndex, vm_id: VmId) -> Self {
        Self { index, vm_id }
    }

    /// Returns the component index.
    pub fn index(&self) -> VmComponentIndex {
        self.index
    }

    /// Returns the VM identifier.
    pub fn vm_id(&self) -> VmId {
        self.vm_id
    }
}

impl HashDigest for EntityComponentId {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        self.index.hash_digest(state);
        self.vm_id.hash_digest(state);
    }
}

pub const EMPTY_COMPONENT_INDEX: VmComponentIndex = VmComponentIndex::new(0);

/// A component index representing the empty or root component.
///
/// The empty component index is used to identify the root component of an entity,
/// which handles entity-wide state and metadata such as nonces, sequence numbers,
/// and other data that is shared across all components within the entity.
///
/// This special component index always maps to the value 0 and is used in
/// conjunction with the root VM ID to create the standard root component
/// identification for entities in the Gen blockchain system.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, BorshSerialize, BorshDeserialize)]
pub struct EmptyComponentIndex {}

impl From<EmptyComponentIndex> for VmComponentIndex {
    fn from(_index: EmptyComponentIndex) -> Self {
        EMPTY_COMPONENT_INDEX
    }
}

/// Error returned when a [`VmComponentIndex`] cannot be converted to an [`EmptyComponentIndex`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InvalidEmptyComponentIndex;

impl fmt::Display for InvalidEmptyComponentIndex {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Invalid VmComponentIndex for EmptyComponentIndex")
    }
}

impl TryFrom<VmComponentIndex> for EmptyComponentIndex {
    type Error = InvalidEmptyComponentIndex;
    fn try_from(index: VmComponentIndex) -> Result<Self, Self::Error> {
        if index == EMPTY_COMPONENT_INDEX {
            Ok(EmptyComponentIndex::default())
        } else {
            Err(InvalidEmptyComponentIndex)
        }
    }
}

/// Standard root component identifier for entity-wide metadata.
///
/// This identifier always uses the empty component index and the root VM ID.
/// It represents the base component of an entity that is responsible for
/// common state such as nonces, sequence numbers, and other shared metadata.
pub const ENTITY_ROOT_COMPONENT_ID: EntityComponentId =
    EntityComponentId::new(EMPTY_COMPONENT_INDEX, VmId::Root);

#[cfg(test)]
mod tests {
    use super::*;
    use borsh::to_vec;
    use sha2::Sha256;

    use crate::H256;

    fn make_entity(bytes_fill: u8) -> EntityId {
        EntityId::new(H256::from([bytes_fill; 32]))
    }

    #[test]
    fn vm_component_index_increment_and_overflow() {
        let start: u32 = u32::MAX - 1;
        let idx = VmComponentIndex::new(start);

        let next = idx
            .increment_by_one()
            .expect("Increment should not overflow at MAX-1");
        let next_val: u32 = next.into();
        assert_eq!(next_val, u32::MAX);

        let err = next
            .increment_by_one()
            .expect_err("Expected overflow on increment at u32::MAX");
        assert_eq!(err, ComponentIndexOverflow);
    }

    #[test]
    fn vm_component_index_hash_digest_equality_and_difference() {
        let a1 = VmComponentIndex::new(10);
        let a2 = VmComponentIndex::new(10);
        let b = VmComponentIndex::new(11);

        let mut h1 = Sha256::new();
        let mut h2 = Sha256::new();
        let mut h3 = Sha256::new();
        a1.hash_digest(&mut h1);
        a2.hash_digest(&mut h2);
        b.hash_digest(&mut h3);

        let d1 = h1.finalize();
        let d2 = h2.finalize();
        let d3 = h3.finalize();
        assert_eq!(d1.as_slice(), d2.as_slice());
        assert_ne!(d2.as_slice(), d3.as_slice());
    }

    #[test]
    fn vm_component_index_converts_to_u32() {
        let value: u32 = 123_456_789;
        let index = VmComponentIndex::new(value);
        let back: u32 = index.into();
        assert_eq!(back, value);
    }

    #[test]
    fn component_id_accessors_return_expected_values() {
        let entity_id = make_entity(7);
        let index = VmComponentIndex::new(42);
        let vm_id = VmId::Evm;
        let internal = EntityComponentId::new(index, vm_id);
        let component_id = ComponentId::new(entity_id, internal);

        assert_eq!(*component_id.entity(), entity_id);
        assert_eq!(component_id.vm_id(), vm_id);
        assert_eq!(component_id.component_index(), index);
    }

    #[test]
    fn component_id_hash_digest_equal_for_identical_inputs() {
        let entity_id = make_entity(1);
        let internal = EntityComponentId::new(VmComponentIndex::new(5), VmId::Gvm);
        let component_id_1 = ComponentId::new(entity_id, internal);
        let component_id_2 = ComponentId::new(entity_id, internal);

        let mut hasher_1 = Sha256::new();
        let mut hasher_2 = Sha256::new();
        component_id_1.hash_digest(&mut hasher_1);
        component_id_2.hash_digest(&mut hasher_2);
        assert_eq!(hasher_1.finalize(), hasher_2.finalize());
    }

    #[test]
    fn component_id_hash_digest_differs_for_different_inputs() {
        // Differ only by entity
        let internal = EntityComponentId::new(VmComponentIndex::new(9), VmId::Gci);
        let cid_a = ComponentId::new(make_entity(2), internal);
        let cid_b = ComponentId::new(make_entity(3), internal);

        let mut h1 = Sha256::new();
        let mut h2 = Sha256::new();
        cid_a.hash_digest(&mut h1);
        cid_b.hash_digest(&mut h2);
        let d1 = h1.finalize();
        let d2 = h2.finalize();
        assert_ne!(d1.as_slice(), d2.as_slice());

        // Differ only by component index
        let entity = make_entity(9);
        let cid_c = ComponentId::new(
            entity,
            EntityComponentId::new(VmComponentIndex::new(1), VmId::Evm),
        );
        let cid_d = ComponentId::new(
            entity,
            EntityComponentId::new(VmComponentIndex::new(2), VmId::Evm),
        );
        let mut h3 = Sha256::new();
        let mut h4 = Sha256::new();
        cid_c.hash_digest(&mut h3);
        cid_d.hash_digest(&mut h4);
        let d3 = h3.finalize();
        let d4 = h4.finalize();
        assert_ne!(d3.as_slice(), d4.as_slice());

        // Differ only by VM id
        let cid_e = ComponentId::new(
            entity,
            EntityComponentId::new(VmComponentIndex::new(7), VmId::Gvm),
        );
        let cid_f = ComponentId::new(
            entity,
            EntityComponentId::new(VmComponentIndex::new(7), VmId::Gss),
        );
        let mut h5 = Sha256::new();
        let mut h6 = Sha256::new();
        cid_e.hash_digest(&mut h5);
        cid_f.hash_digest(&mut h6);
        let d5 = h5.finalize();
        let d6 = h6.finalize();
        assert_ne!(d5.as_slice(), d6.as_slice());
    }

    #[test]
    fn component_id_borsh_roundtrip() {
        let component_id = ComponentId::new(
            make_entity(11),
            EntityComponentId::new(VmComponentIndex::new(123456), VmId::Gss),
        );

        let bytes = to_vec(&component_id).expect("borsh serialize should succeed");
        let deserialized =
            ComponentId::try_from_slice(&bytes).expect("borsh deserialize should succeed");
        assert_eq!(deserialized, component_id);
    }

    #[test]
    fn component_id_serialized_bytes_roundtrip() {
        let component_id = ComponentId::new(
            make_entity(21),
            EntityComponentId::new(VmComponentIndex::new(0x01020304), VmId::Evm),
        );
        let serialized = component_id.to_serialized_bytes();
        let restored =
            ComponentId::try_from_serialized_bytes(&serialized).expect("bytes should decode");
        assert_eq!(restored, component_id);
    }

    #[test]
    fn component_id_serialized_bytes_reject_invalid_lengths() {
        let component_id = ComponentId::new(
            make_entity(0x33),
            EntityComponentId::new(VmComponentIndex::new(0xDEADBEEF), VmId::Gci),
        );
        let serialized = component_id.to_serialized_bytes();

        let short = &serialized[..COMPONENT_ID_BYTES_LEN - 1];
        let err_short = ComponentId::try_from_serialized_bytes(short)
            .expect_err("short slice should error with InvalidLength");
        assert_eq!(
            err_short,
            ComponentIdBytesError::InvalidLength {
                actual: COMPONENT_ID_BYTES_LEN - 1
            }
        );

        let mut long = serialized.to_vec();
        long.push(0xAA);
        let err_long = ComponentId::try_from_serialized_bytes(&long)
            .expect_err("long slice should error with InvalidLength");
        assert_eq!(
            err_long,
            ComponentIdBytesError::InvalidLength {
                actual: COMPONENT_ID_BYTES_LEN + 1
            }
        );
    }

    #[test]
    fn component_id_bytes_layout_matches_entities_and_internal_fields() {
        let entity = make_entity(0xAB);
        let index_value = 0x0A0B0C0D;
        let component_id = ComponentId::new(
            entity,
            EntityComponentId::new(VmComponentIndex::new(index_value), VmId::Gvm),
        );
        let bytes = component_id.to_serialized_bytes();
        assert_eq!(&bytes[..32], entity.as_array());
        assert_eq!(&bytes[32..36], &index_value.to_le_bytes());
        assert_eq!(bytes[36], VmId::Gvm as u8);
    }

    #[test]
    fn component_id_bytes_reject_invalid_vm_id() {
        let mut raw = [0u8; COMPONENT_ID_BYTES_LEN];
        raw[..32].copy_from_slice(make_entity(0x99).as_array());
        raw[32..36].copy_from_slice(&1u32.to_le_bytes());
        raw[36] = 0xFF;
        let err =
            ComponentId::try_from_serialized_bytes(&raw).expect_err("invalid vm id should error");
        assert!(matches!(
            err,
            ComponentIdBytesError::InvalidVmId { value, offset }
                if value == 0xFF && offset == 36
        ));
    }
}
