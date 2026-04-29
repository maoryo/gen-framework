//! ABAC (Attribute-Based Access Control) attributes for GVM components.
//!
//! Defines the set of attributes that can be granted between components.

use borsh::{BorshDeserialize, BorshSerialize};
use core::ops::{BitAnd, BitAndAssign, BitOr, BitOrAssign};
use gen_contract_metadata::access_modifiers::AccessModifier;
use gen_serialization::GenSafeSerialize;
use zerocopy_derive::{FromBytes, Immutable, IntoBytes, KnownLayout};

/// Number of bits used for the storage representation.
const STORAGE_BITS: u32 = u64::BITS;

/// Number of bits reserved for predefined attributes.
/// This leaves room for future predefined attributes without breaking custom attribute IDs.
const PREDEFINED_BITS: u8 = 16;

/// A single ABAC attribute that can be granted.
///
/// Predefined attributes use bit positions 0 to `PREDEFINED_BITS - 1`.
/// Custom attributes use bit positions `PREDEFINED_BITS` to `STORAGE_BITS - 1`.
///
/// # Adding new predefined attributes
///
/// New predefined attributes can be added up to bit position `PREDEFINED_BITS - 1` (currently 15).
/// When adding a new variant:
/// 1. Add the variant with an explicit index (next available number)
/// 2. Add the corresponding match arm in `bit_position()`
/// 3. Update `test_predefined_attribute_bits` to verify the new attribute
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, BorshSerialize, BorshDeserialize)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum AbacAttribute {
    /// Public access - any component can access the target.
    Public = 0,

    /// Owner access - only the owner of the target component can access it.
    Owner = 1,

    /// Same entity access - only components within the same entity can access the target.
    SameEntity = 2,

    /// Kernel access - only kernel/system components can access the target.
    Kernel = 3,

    /// Private access - no external access allowed, only the component itself.
    Private = 4,

    /// Same interface access - only components sharing the same interface can access the target.
    SameInterface = 5,

    /// Same code access - only components with the same implementation (code_id) can access the target, role index is a wildcard
    SameCode = 6,

    // Next available index: 7
    // Maximum predefined index: PREDEFINED_BITS - 1 (currently 15)
    /// Custom user-defined attribute with a bit index (`PREDEFINED_BITS` to `STORAGE_BITS - 1`).
    Custom(CustomAttributeId) = PREDEFINED_BITS,
}

/// Identifier for a custom attribute.
///
/// Valid range is 0 to `MAX`, which maps to bit positions `PREDEFINED_BITS` to `STORAGE_BITS - 1`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, BorshSerialize, BorshDeserialize)]
pub struct CustomAttributeId(u8);

impl CustomAttributeId {
    /// Maximum valid custom attribute ID (maps to bit 63).
    pub const MAX: u8 = (STORAGE_BITS as u8) - PREDEFINED_BITS - 1;

    /// Creates a new custom attribute ID.
    ///
    /// # Arguments
    ///
    /// * `id` - The custom attribute ID (0 to `MAX`)
    ///
    /// # Returns
    ///
    /// * `Some(CustomAttributeId)` if the ID is valid
    /// * `None` if the ID is out of range
    pub const fn new(id: u8) -> Option<Self> {
        if id <= Self::MAX {
            Some(Self(id))
        } else {
            None
        }
    }

    /// Returns the raw ID value.
    pub const fn get(&self) -> u8 {
        self.0
    }

    /// Returns the bit position for this custom attribute.
    const fn bit_position(&self) -> u8 {
        self.0.saturating_add(PREDEFINED_BITS)
    }
}

impl AbacAttribute {
    /// Returns the bit position for this attribute in the storage representation.
    const fn bit_position(&self) -> u8 {
        match self {
            AbacAttribute::Public => 0,
            AbacAttribute::Owner => 1,
            AbacAttribute::SameEntity => 2,
            AbacAttribute::Kernel => 3,
            AbacAttribute::Private => 4,       // same deployment
            AbacAttribute::SameInterface => 5, // same abi
            AbacAttribute::SameCode => 6,      // same code, role index wildcard
            AbacAttribute::Custom(id) => id.bit_position(),
        }
    }

    /// Returns the bit mask for this attribute.
    const fn bit_mask(&self) -> u64 {
        1u64 << self.bit_position()
    }
}

/// Converts an ABI-level access modifier to the corresponding ABAC attribute.
///
/// This mapping bridges contract metadata (how developers declare method visibility)
/// to the runtime permission system (how the GVM enforces access control).
///
/// # Mapping semantics
///
/// | AccessModifier | AbacAttribute | Meaning |
/// |----------------|---------------|---------|
/// | `Public`       | `Public`      | Callable by any component or external signer |
/// | `View`         | `Public`      | Read-only method, publicly accessible |
/// | `Owner`        | `Owner`       | Restricted to the component's owner |
/// | `Private`      | `Private`     | Only callable by the same deployment (root component) |
/// | `RuntimeOnly`  | `Kernel`      | Reserved for kernel/runtime operations |
///
/// # Invariants
///
/// - Callers should verify the returned `AbacAttribute` is granted before allowing
///   method invocation.
/// - This conversion is deterministic and does not depend on runtime state.
impl From<AccessModifier> for AbacAttribute {
    fn from(modifier: AccessModifier) -> Self {
        match modifier {
            AccessModifier::Public | AccessModifier::View => AbacAttribute::Public,
            AccessModifier::Owner => AbacAttribute::Owner,
            AccessModifier::Private => AbacAttribute::Private,
            AccessModifier::RuntimeOnly => AbacAttribute::Kernel,
        }
    }
}

/// A set of ABAC attributes that can be granted from one component to another.
///
/// Internally represented as a u64 bitfield for compact storage (8 bytes).
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    Hash,
    BorshSerialize,
    BorshDeserialize,
    FromBytes,
    IntoBytes,
    KnownLayout,
    Immutable,
)]
#[repr(transparent)]
pub struct AbacAttributes(u64);

impl AbacAttributes {
    /// Empty attribute set - no permissions granted.
    pub const EMPTY: Self = Self(0);

    /// Creates an attribute set containing a single attribute.
    pub const fn from_single(attr: AbacAttribute) -> Self {
        Self(attr.bit_mask())
    }

    /// Creates an attribute set from raw bits (for deserialization).
    pub const fn from_bits(bits: u64) -> Self {
        Self(bits)
    }

    /// Returns the raw bits of this attribute set.
    pub const fn bits(&self) -> u64 {
        self.0
    }

    /// Returns true if no attributes are set.
    pub const fn is_empty(&self) -> bool {
        self.0 == 0
    }

    /// Returns true if this set contains the given attribute.
    pub const fn contains(&self, attr: AbacAttribute) -> bool {
        (self.0 & attr.bit_mask()) != 0
    }

    /// Returns true if this set contains all attributes in `other`.
    pub const fn contains_all(&self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    /// Returns true if this set intersects with any attributes in `other`.
    pub const fn intersects(&self, other: Self) -> bool {
        (self.0 & other.0) != 0
    }

    /// Inserts a single attribute into this set.
    pub fn insert(&mut self, attr: AbacAttribute) {
        self.0 |= attr.bit_mask();
    }

    /// Removes a single attribute from this set.
    pub fn remove(&mut self, attr: AbacAttribute) {
        self.0 &= !attr.bit_mask();
    }

    /// Inserts all attributes from another set.
    pub fn insert_all(&mut self, other: Self) {
        self.0 |= other.0;
    }

    /// Removes all attributes from another set.
    pub fn remove_all(&mut self, other: Self) {
        self.0 &= !other.0;
    }
}

impl From<AbacAttribute> for AbacAttributes {
    fn from(attr: AbacAttribute) -> Self {
        Self::from_single(attr)
    }
}

impl GenSafeSerialize for AbacAttributes {}

impl BitOr for AbacAttributes {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self::Output {
        Self(self.0 | rhs.0)
    }
}

impl BitOr<AbacAttribute> for AbacAttributes {
    type Output = Self;

    fn bitor(self, rhs: AbacAttribute) -> Self::Output {
        Self(self.0 | rhs.bit_mask())
    }
}

impl BitOrAssign for AbacAttributes {
    fn bitor_assign(&mut self, rhs: Self) {
        self.0 |= rhs.0;
    }
}

impl BitOrAssign<AbacAttribute> for AbacAttributes {
    fn bitor_assign(&mut self, rhs: AbacAttribute) {
        self.0 |= rhs.bit_mask();
    }
}

impl BitAnd for AbacAttributes {
    type Output = Self;

    fn bitand(self, rhs: Self) -> Self::Output {
        Self(self.0 & rhs.0)
    }
}

impl BitAndAssign for AbacAttributes {
    fn bitand_assign(&mut self, rhs: Self) {
        self.0 &= rhs.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAST_PREDEFINED_BIT: u8 = 6;

    #[test]
    fn test_predefined_attribute_bits() {
        assert_eq!(AbacAttribute::Public.bit_mask(), 1 << 0);
        assert_eq!(AbacAttribute::Owner.bit_mask(), 1 << 1);
        assert_eq!(AbacAttribute::SameEntity.bit_mask(), 1 << 2);
        assert_eq!(AbacAttribute::Kernel.bit_mask(), 1 << 3);
        assert_eq!(AbacAttribute::Private.bit_mask(), 1 << 4);
        assert_eq!(AbacAttribute::SameInterface.bit_mask(), 1 << 5);
        assert_eq!(AbacAttribute::SameCode.bit_mask(), 1 << 6);

        assert_eq!(
            AbacAttribute::SameCode.bit_mask(),
            1 << LAST_PREDEFINED_BIT,
            "update LAST_PREDEFINED_BIT when adding new predefined attributes"
        );
    }

    #[test]
    fn test_custom_attribute_id_valid() {
        assert!(CustomAttributeId::new(0).is_some());
        assert!(CustomAttributeId::new(CustomAttributeId::MAX).is_some());
        assert!(CustomAttributeId::new(CustomAttributeId::MAX.saturating_add(1)).is_none());
    }

    #[test]
    fn test_custom_attribute_bits() {
        let custom0 = CustomAttributeId::new(0).unwrap();
        let attr0 = AbacAttribute::Custom(custom0);
        assert_eq!(attr0.bit_mask(), 1 << PREDEFINED_BITS);

        let custom_max = CustomAttributeId::new(CustomAttributeId::MAX).unwrap();
        let attr_max = AbacAttribute::Custom(custom_max);
        assert_eq!(attr_max.bit_mask(), 1 << (STORAGE_BITS - 1));
    }

    #[test]
    fn test_attributes_from_single() {
        let attrs = AbacAttributes::from_single(AbacAttribute::Public);
        assert!(attrs.contains(AbacAttribute::Public));
        assert!(!attrs.contains(AbacAttribute::Owner));
    }

    #[test]
    fn test_attributes_insert_remove() {
        let mut attrs = AbacAttributes::EMPTY;
        assert!(attrs.is_empty());

        attrs.insert(AbacAttribute::Public);
        assert!(attrs.contains(AbacAttribute::Public));

        attrs.insert(AbacAttribute::Owner);
        assert!(attrs.contains(AbacAttribute::Public));
        assert!(attrs.contains(AbacAttribute::Owner));

        attrs.remove(AbacAttribute::Public);
        assert!(!attrs.contains(AbacAttribute::Public));
        assert!(attrs.contains(AbacAttribute::Owner));
    }

    #[test]
    fn test_attributes_bitor() {
        let a = AbacAttributes::from(AbacAttribute::Public);
        let b = AbacAttributes::from(AbacAttribute::Owner);
        let combined = a | b;

        assert!(combined.contains(AbacAttribute::Public));
        assert!(combined.contains(AbacAttribute::Owner));
    }

    #[test]
    fn test_attributes_bitor_single() {
        let mut attrs = AbacAttributes::from(AbacAttribute::Public);
        attrs |= AbacAttribute::Owner;

        assert!(attrs.contains(AbacAttribute::Public));
        assert!(attrs.contains(AbacAttribute::Owner));
    }

    #[test]
    fn test_serialization_size() {
        let attrs = AbacAttributes::from(AbacAttribute::Public);
        let serialized = borsh::to_vec(&attrs).expect("serialization failed");
        assert_eq!(serialized.len(), 8);
    }

    #[test]
    fn test_contains_all() {
        let a = AbacAttributes::from(AbacAttribute::Public) | AbacAttribute::Owner;
        let b = AbacAttributes::from(AbacAttribute::Public);

        assert!(a.contains_all(b));
        assert!(!b.contains_all(a));
    }
}
