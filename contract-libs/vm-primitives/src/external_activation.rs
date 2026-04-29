use borsh::{BorshDeserialize, BorshSerialize};
use gen_contract_metadata_macros::DescribeAbi;

/// Canonical external activation version wrapper.
///
/// This primitive exists to prevent mixing the external activation wire version
/// with unrelated `u8` values.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    BorshSerialize,
    BorshDeserialize,
    DescribeAbi,
    serde::Serialize,
    serde::Deserialize,
)]
#[cfg_attr(feature = "std", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[repr(transparent)]
pub struct ExternalActivationVersion(u8);

impl ExternalActivationVersion {
    /// Creates a new external activation version value.
    pub const fn new(value: u8) -> Self {
        Self(value)
    }

    /// Returns the wrapped version as a raw `u8`.
    pub const fn as_u8(self) -> u8 {
        self.0
    }
}

impl From<u8> for ExternalActivationVersion {
    fn from(value: u8) -> Self {
        Self::new(value)
    }
}

impl From<ExternalActivationVersion> for u8 {
    fn from(value: ExternalActivationVersion) -> Self {
        value.as_u8()
    }
}

/// Canonical external activation chain identifier wrapper.
///
/// This primitive exists to prevent mixing chain identifiers with unrelated
/// `u32` values.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    BorshSerialize,
    BorshDeserialize,
    DescribeAbi,
    serde::Serialize,
    serde::Deserialize,
)]
#[cfg_attr(feature = "std", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[repr(transparent)]
pub struct ChainId(u32);

impl ChainId {
    /// Creates a new external activation chain identifier value.
    pub const fn new(value: u32) -> Self {
        Self(value)
    }

    /// Returns the wrapped chain identifier as a raw `u32`.
    pub const fn as_u32(self) -> u32 {
        self.0
    }

    /// Converts the chain identifier to little-endian bytes.
    pub const fn to_le_bytes(self) -> [u8; 4] {
        self.0.to_le_bytes()
    }
}

impl From<u32> for ChainId {
    fn from(value: u32) -> Self {
        Self::new(value)
    }
}

impl From<ChainId> for u32 {
    fn from(value: ChainId) -> Self {
        value.as_u32()
    }
}

/// Canonical external activation tag wrapper.
///
/// This primitive exists to prevent mixing activation tags with unrelated
/// `u32` values.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    BorshSerialize,
    BorshDeserialize,
    DescribeAbi,
    serde::Serialize,
    serde::Deserialize,
)]
#[cfg_attr(feature = "std", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[repr(transparent)]
pub struct ActivationTag(u32);

impl ActivationTag {
    /// Canonical sentinel used when an activation tag is omitted.
    pub const ZERO: Self = Self::new(0);

    /// Creates a new external activation tag value.
    pub const fn new(value: u32) -> Self {
        Self(value)
    }

    /// Returns the wrapped activation tag as a raw `u32`.
    pub const fn as_u32(self) -> u32 {
        self.0
    }

    /// Converts the activation tag to little-endian bytes.
    pub const fn to_le_bytes(self) -> [u8; 4] {
        self.0.to_le_bytes()
    }
}

impl From<u32> for ActivationTag {
    fn from(value: u32) -> Self {
        Self::new(value)
    }
}

impl From<ActivationTag> for u32 {
    fn from(value: ActivationTag) -> Self {
        value.as_u32()
    }
}

/// Canonical external activation payload encoding version wrapper.
///
/// This primitive exists to prevent mixing the payload framing version with
/// unrelated `u8` values.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    BorshSerialize,
    BorshDeserialize,
    DescribeAbi,
    serde::Serialize,
    serde::Deserialize,
)]
#[cfg_attr(feature = "std", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[repr(transparent)]
pub struct PayloadEncodingVersion(u8);

impl PayloadEncodingVersion {
    /// Creates a new external activation payload encoding version value.
    pub const fn new(value: u8) -> Self {
        Self(value)
    }

    /// Returns the wrapped payload encoding version as a raw `u8`.
    pub const fn as_u8(self) -> u8 {
        self.0
    }
}

impl From<u8> for PayloadEncodingVersion {
    fn from(value: u8) -> Self {
        Self::new(value)
    }
}

impl From<PayloadEncodingVersion> for u8 {
    fn from(value: PayloadEncodingVersion) -> Self {
        value.as_u8()
    }
}

/// Canonical external activation version used by the current wire format.
pub const VERSION: ExternalActivationVersion = ExternalActivationVersion::new(1);

/// Canonical encoding version for external activation payload framing.
pub const PAYLOAD_ENCODING_VERSION: PayloadEncodingVersion = PayloadEncodingVersion::new(1);

#[cfg(any(test, feature = "test-utils"))]
pub mod test_utils {
    use super::ChainId;

    /// Shared chain identifier placeholder for external activation test fixtures.
    pub const TEST_CHAIN_ID: ChainId = ChainId::new(1);
}
