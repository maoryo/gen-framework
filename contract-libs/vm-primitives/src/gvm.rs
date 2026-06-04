use crate::address::{Bech32AddressError, decode_bech32m, encode_bech32m};
use crate::errors::IncrementError;
use crate::signer::{EntityIdSigner, Signer};
use crate::{ComponentId, EntityComponentId, EntityId, U32Le, VmComponentIndex, VmId};
#[cfg(not(feature = "std"))]
use alloc::format;
#[cfg(not(feature = "std"))]
use alloc::{boxed::Box, string::String, vec::Vec};
use borsh::{BorshDeserialize, BorshSerialize};
use bytes::Bytes;
use core::{fmt, str::FromStr};
use digest::Digest;
use gen_contract_metadata_macros::DescribeAbi;
use gen_digest::HashDigest;
use gen_serialization::GenSafeSerialize;
use sha2::Sha256;
use strum::IntoDiscriminant;
use strum_macros::EnumDiscriminants;
use thiserror::Error;
use zerocopy_derive::{FromBytes, Immutable, IntoBytes, KnownLayout};

mod storage_types;
pub use storage_types::{
    InstalledAccountInfo, InstalledAccountInfoConversionError, InstalledCompactComponentInfo,
    InstalledCompactComponentInfoConversionError, InstalledCompactComponentInfoReconstructionError,
};
mod packed_vm_bytes;
pub use packed_vm_bytes::PackedVmBytes;
mod vm_bytes;
pub use vm_bytes::VmBytes;

/// HRP for bech32m encoding of GVM component IDs (Display format).
///
/// Encoded as two or four comma-separated bech32m parts:
/// `{entity_id+component_index},{GvmContract}` or
/// `{entity_id+component_index},{GvmContract},{ContractCodeId},{component_type_index}`.
/// Each part uses this HRP (`grd@`). Use [`GvmComponentId::from_str`] to parse that format.
pub const GVM_COMPONENT_ID_HRP: &str = "grd@";
/// Error when parsing `GvmComponentId` from a string.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum GvmComponentIdParseError {
    /// Invalid format: expected two or four bech32m (HRP grd@) parts separated by comma.
    #[error(
        "Invalid GvmComponentId format: expected 2 or 4 bech32m (HRP grd@) parts separated by comma, got {actual}"
    )]
    InvalidPartCount { actual: u8 },
    /// Invalid entity/index part.
    #[error(
        "Invalid GvmComponentId entity/index part: expected bech32m (HRP grd@) encoding 36 bytes"
    )]
    InvalidEntityAndComponentIndexPart,
    /// Invalid contract part.
    #[error("Invalid GvmComponentId contract part: expected bech32m (HRP grd@) encoding 36 bytes")]
    InvalidContractPart,
    /// Invalid contract code ID part.
    #[error(
        "Invalid GvmComponentId contract code ID part: expected bech32m (HRP grd@) encoding 36 bytes"
    )]
    InvalidContractCodeIdPart,
    /// Invalid component type index part.
    #[error(
        "Invalid GvmComponentId component type index part: expected bech32m (HRP grd@) encoding 4 bytes"
    )]
    InvalidComponentTypeIndexPart,
}

/// Truncation marker for oversized event data.
///
/// Used when event data exceeds size limits and must be truncated.
pub const TRUNCATED_DATA: &[u8] = b"truncated";

/// A user-defined event emitted by a GVM contract.
///
/// This struct represents an event emitted by user contract code during execution.
/// It contains a name for identification and serialized data that can be decoded
/// by consumers who know the event schema.
#[derive(Debug, Clone, PartialEq, Eq, BorshSerialize, BorshDeserialize, DescribeAbi)]
pub struct UserEvent {
    /// The name of the event, used for filtering and identification.
    name: String,
    /// The serialized event data. Consumers should know the schema to decode this.
    serialized_data: VmBytes,
}

impl UserEvent {
    /// Creates a new user event.
    ///
    /// # Arguments
    ///
    /// * `name` - The name of the event
    /// * `serialized_data` - The serialized event data
    pub fn new(name: String, serialized_data: impl Into<VmBytes>) -> Self {
        Self {
            name,
            serialized_data: serialized_data.into(),
        }
    }

    /// Returns the name of the event.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Returns the serialized event data.
    pub fn serialized_data(&self) -> &Bytes {
        self.serialized_data.as_inner()
    }

    /// Returns the total size of the event in bytes.
    ///
    /// This includes the name and serialized data.
    pub fn total_size_in_bytes(&self) -> usize {
        self.name.len().saturating_add(self.serialized_data.len())
    }

    /// Returns a truncated version of this event for when the event exceeds size limits.
    ///
    /// The truncated event preserves the original name but replaces
    /// the serialized data with a marker indicating truncation occurred.
    ///
    /// Consumes self to avoid cloning the name string.
    pub fn truncated(self) -> Self {
        Self {
            name: self.name,
            serialized_data: truncated_event_data_bytes(),
        }
    }
}

fn truncated_event_data_bytes() -> VmBytes {
    VmBytes::from_static(TRUNCATED_DATA)
}
/// Version of a GVM system implementation.
#[derive(
    Clone,
    Copy,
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
    FromBytes,
    IntoBytes,
    KnownLayout,
    Immutable,
)]
#[cfg_attr(feature = "std", derive(schemars::JsonSchema))]
#[repr(transparent)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct ContractVersion(U32Le);

impl ContractVersion {
    /// Use the latest deployed contract implementation.
    pub const LATEST: Self = Self(U32Le::new(0));

    /// The initial version assigned to code artifacts on first store.
    ///
    /// Starts at 1 because 0 is reserved for [`ContractVersion::LATEST`]
    /// and must not be used as an actual stored version number.
    pub const INITIAL_CODE_VERSION: Self = Self::specific(1);

    /// Creates a concrete version value.
    ///
    /// Passing 0 is allowed and behaves as [`ContractVersion::LATEST`].
    pub const fn specific(version: u32) -> Self {
        Self(U32Le::new(version))
    }

    /// Returns the raw version number.
    pub fn into_u32(self) -> u32 {
        self.0.get()
    }

    /// Returns the specific version number, or `None` for `LATEST`.
    pub fn into_specific(self) -> Option<u32> {
        if self.0.get() == Self::LATEST.0.get() {
            None
        } else {
            Some(self.0.get())
        }
    }

    pub fn is_latest(&self) -> bool {
        self.0.get() == Self::LATEST.0.get()
    }
}

impl HashDigest for ContractVersion {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        state.update(self.0.get().to_le_bytes());
    }
}

impl From<u32> for ContractVersion {
    fn from(value: u32) -> Self {
        Self::specific(value)
    }
}

impl From<ContractVersion> for u32 {
    fn from(version: ContractVersion) -> Self {
        version.0.get()
    }
}

impl fmt::Debug for ContractVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_latest() {
            write!(f, "Latest")
        } else {
            write!(f, "Specific({})", self.0.get())
        }
    }
}

/// Index of a component within a GVM system.
///
/// `0` is reserved for the account component, while values
/// greater than `0` represent explicit user component indices.
#[derive(
    Default,
    Clone,
    Copy,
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
    FromBytes,
    IntoBytes,
    KnownLayout,
    Immutable,
)]
#[cfg_attr(feature = "std", derive(schemars::JsonSchema))]
#[repr(transparent)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct GvmComponentIndex(U32Le);

/// Reserved component index for the GVM account (scoped to GVM).
/// Must not collide with other GVM component indices.
pub const GVM_ACCOUNT_COMPONENT_INDEX: VmComponentIndex = VmComponentIndex::new(0);

impl GvmComponentIndex {
    /// Account-scoped component index (`0`) used for the account.
    pub const ACCOUNT: Self = Self(U32Le::new(0));

    /// First index available for user-defined components.
    pub const FIRST_USER_COMPONENT_INDEX: Self = Self(U32Le::new(1));

    /// Creates a component index from a VM index and normalizes `0` to [`ACCOUNT`](Self::ACCOUNT).
    pub fn from_vm_component_index(index: VmComponentIndex) -> Self {
        let value: u32 = index.into();
        if value == 0 {
            Self::ACCOUNT
        } else {
            Self(U32Le::new(value))
        }
    }

    /// Creates a specified (non-account) index from a VM index.
    ///
    /// Value `0` is normalized to [`ACCOUNT`](Self::ACCOUNT).
    pub fn specified(index: VmComponentIndex) -> Self {
        Self::from_vm_component_index(index)
    }

    /// Returns the underlying index value.
    pub fn into_u32(self) -> u32 {
        self.0.get()
    }

    /// Returns this index as a VM component index.
    pub fn into_vm_component_index(self) -> VmComponentIndex {
        VmComponentIndex::new(self.0.get())
    }

    /// Returns `true` if this index is [`ACCOUNT`](Self::ACCOUNT).
    pub fn is_account(&self) -> bool {
        self.0.get() == Self::ACCOUNT.0.get()
    }

    /// Returns `Some(VmComponentIndex)` for non-account indices.
    pub fn to_specified(&self) -> Option<VmComponentIndex> {
        if self.is_account() {
            None
        } else {
            Some((*self).into_vm_component_index())
        }
    }

    /// Returns a new index incremented by one.
    pub fn increment_by_one(self) -> Result<Self, IncrementError<Self>> {
        let vm_index = self.into_vm_component_index();
        match vm_index.increment_by_one() {
            Ok(incremented) => Ok(Self::specified(incremented)),
            Err(_) => Err(IncrementError { value: self }),
        }
    }
}

impl From<GvmComponentIndex> for VmComponentIndex {
    fn from(index: GvmComponentIndex) -> Self {
        index.into_vm_component_index()
    }
}

impl From<VmComponentIndex> for GvmComponentIndex {
    /// Normalizes index 0 to [`ACCOUNT`](GvmComponentIndex::ACCOUNT) so that part 1 encoding
    /// (numeric index only) has a unique round-trip.
    fn from(index: VmComponentIndex) -> Self {
        GvmComponentIndex::from_vm_component_index(index)
    }
}

impl From<GvmComponentIndex> for u32 {
    fn from(index: GvmComponentIndex) -> Self {
        index.0.get()
    }
}

impl From<u32> for GvmComponentIndex {
    fn from(value: u32) -> Self {
        Self(U32Le::new(value))
    }
}

impl HashDigest for GvmComponentIndex {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        state.update(self.0.get().to_le_bytes());
    }
}

impl GenSafeSerialize for GvmComponentIndex {}

impl fmt::Display for GvmComponentIndex {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_account() {
            write!(f, "Account")
        } else {
            write!(f, "Specified({})", self.0.get())
        }
    }
}

impl fmt::Debug for GvmComponentIndex {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_account() {
            write!(f, "Account")
        } else {
            write!(f, "Specified({})", self.0.get())
        }
    }
}

/// Index of a role within a GVM system.
#[derive(
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Debug,
    BorshSerialize,
    BorshDeserialize,
    DescribeAbi,
    serde::Serialize,
    serde::Deserialize,
    FromBytes,
    IntoBytes,
    KnownLayout,
    Immutable,
)]
#[cfg_attr(feature = "std", derive(schemars::JsonSchema))]
#[repr(transparent)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct ComponentTypeIndex(u32);

impl HashDigest for ComponentTypeIndex {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        state.update(self.0.to_le_bytes());
    }
}

impl ComponentTypeIndex {
    /// Reserved index for the root role.
    pub const ROOT: Self = Self(0);

    pub const fn new(value: u32) -> Self {
        Self(value)
    }

    /// Returns the underlying role index as `u32`.
    pub const fn as_u32(self) -> u32 {
        self.0
    }

    /// Returns `true` if this index refers to the root role.
    pub fn is_root(&self) -> bool {
        self.0 == Self::ROOT.0
    }
}

/// Payload length in bytes for bech32m encoding of [`ComponentTypeIndex`] (single u32, little endian).
const COMPONENT_TYPE_INDEX_PAYLOAD_LEN: usize = size_of::<u32>();

/// Error when parsing [`ComponentTypeIndex`] from a bech32m string.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum ComponentTypeIndexParseError {
    /// Invalid format: expected bech32m (HRP grd@) encoding 4 bytes.
    #[error("Invalid ComponentTypeIndex format: expected bech32m (HRP grd@) encoding 4 bytes")]
    InvalidFormat,
}

impl ComponentTypeIndex {
    /// Serialized form used for Display/wire: single u32 in little endian.
    fn to_serialized_bytes(self) -> [u8; COMPONENT_TYPE_INDEX_PAYLOAD_LEN] {
        self.as_u32().to_le_bytes()
    }
}

impl FromStr for ComponentTypeIndex {
    type Err = ComponentTypeIndexParseError;

    /// Parses from Display format (single bech32m string, HRP grd@). Payload must be 4 bytes (u32 LE).
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let bytes = decode_bech32m(GVM_COMPONENT_ID_HRP, s)
            .map_err(|_| ComponentTypeIndexParseError::InvalidFormat)?;
        if bytes.len() != COMPONENT_TYPE_INDEX_PAYLOAD_LEN {
            return Err(ComponentTypeIndexParseError::InvalidFormat);
        }
        let mut arr = [0u8; COMPONENT_TYPE_INDEX_PAYLOAD_LEN];
        arr.copy_from_slice(&bytes);
        Ok(ComponentTypeIndex::new(u32::from_le_bytes(arr)))
    }
}

impl TryFrom<&ComponentTypeIndex> for String {
    type Error = Bech32AddressError;

    fn try_from(idx: &ComponentTypeIndex) -> Result<Self, Self::Error> {
        encode_bech32m(GVM_COMPONENT_ID_HRP, &idx.to_serialized_bytes())
    }
}

impl fmt::Display for ComponentTypeIndex {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = String::try_from(self).map_err(|_| fmt::Error)?;
        f.write_str(&s)
    }
}

/// Number of component types in a contract bundle.
///
/// This represents how many distinct component type artifacts (Root, Issuer, Holder, etc.)
/// are included in a single contract deployment.
#[derive(Clone, Copy, Debug, PartialEq, Eq, FromBytes, IntoBytes, KnownLayout, Immutable)]
#[repr(transparent)]
pub struct ContractComponentTypeCount(U32Le);

impl ContractComponentTypeCount {
    /// Creates a new contract component type count.
    pub const fn new(value: u32) -> Self {
        Self(U32Le::new(value))
    }

    /// Returns `true` when this bundle contains the given component type index.
    pub fn contains_component_type_index(self, component_type_index: ComponentTypeIndex) -> bool {
        component_type_index.as_u32() < self.0.get()
    }

    /// Returns `true` when component type count is zero.
    pub fn is_zero(self) -> bool {
        self.0.get() == 0
    }

    /// Returns the max valid component type index for this bundle.
    ///
    /// For empty bundles this saturates to `ComponentTypeIndex::ROOT`.
    pub fn max_component_type_index(self) -> ComponentTypeIndex {
        ComponentTypeIndex::new(self.0.get().saturating_sub(1))
    }
}

impl From<u32> for ContractComponentTypeCount {
    fn from(value: u32) -> Self {
        Self::new(value)
    }
}

impl From<ContractComponentTypeCount> for u32 {
    fn from(count: ContractComponentTypeCount) -> Self {
        count.0.get()
    }
}

impl HashDigest for ContractComponentTypeCount {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        state.update(self.0.get().to_le_bytes());
    }
}

impl BorshSerialize for ContractComponentTypeCount {
    fn serialize<W: borsh::io::Write>(&self, writer: &mut W) -> Result<(), borsh::io::Error> {
        self.0.get().serialize(writer)
    }
}

impl BorshDeserialize for ContractComponentTypeCount {
    fn deserialize_reader<R: borsh::io::Read>(reader: &mut R) -> Result<Self, borsh::io::Error> {
        let value = u32::deserialize_reader(reader)?;
        Ok(Self::new(value))
    }
}

/// Length in bytes of the serialized `GvmContract` representation (288 bits = 32 bytes for entity id + 4 bytes for component index).
pub const GVM_ROOT_BYTES_LEN: usize = size_of::<EntityId>() + size_of::<VmComponentIndex>();

/// Error when parsing a bech32m string (HRP [`GVM_COMPONENT_ID_HRP`]) into a root payload of [`GVM_ROOT_BYTES_LEN`] bytes.
///
/// Used as the `Err` type for [`GvmContract::from_str`] and [`GvmContractCodeId::from_str`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum DecodeGvmRootPayloadError {
    /// String is not valid bech32m (HRP grd@) or decoding failed.
    #[error("Invalid bech32m or wrong payload length")]
    InvalidFormat,
    /// Decoded payload length does not equal [`GVM_ROOT_BYTES_LEN`].
    #[error("Expected {expected} bytes, got {actual}")]
    WrongLength { expected: usize, actual: usize },
}

/// Decodes a bech32m string (HRP [`GVM_COMPONENT_ID_HRP`]) into exactly [`GVM_ROOT_BYTES_LEN`] bytes.
fn decode_bech32m_root_payload(
    s: &str,
) -> Result<[u8; GVM_ROOT_BYTES_LEN], DecodeGvmRootPayloadError> {
    let bytes = decode_bech32m(GVM_COMPONENT_ID_HRP, s)
        .map_err(|_| DecodeGvmRootPayloadError::InvalidFormat)?;
    if bytes.len() != GVM_ROOT_BYTES_LEN {
        return Err(DecodeGvmRootPayloadError::WrongLength {
            expected: GVM_ROOT_BYTES_LEN,
            actual: bytes.len(),
        });
    }
    let mut arr = [0u8; GVM_ROOT_BYTES_LEN];
    arr.copy_from_slice(&bytes);
    Ok(arr)
}

/// Account identifier in the Gen VM.
///
/// `GvmAccount` is the GVM-facing name for an on-chain account. It is a
/// newtype wrapper around [`EntityId`] paired with an implicit component
/// index of [`GVM_ACCOUNT_COMPONENT_INDEX`] (= 0). It is used at the GVM
/// API surface (RPC request/response types, contract entrypoints) to make
/// the account-driven model explicit.
///
/// # Wire format
///
/// - `Display` / `FromStr`: bech32m string with HRP `grd@` over the
///   36-byte payload `entity_id || GVM_ACCOUNT_COMPONENT_INDEX (0u32 LE)`.
///   Same encoding as the first comma-separated part of
///   [`GvmComponentId`]'s `Display`.
/// - JSON serde: the bech32m string form (via `Display`/`FromStr`).
/// - Borsh: 32 bytes — the wrapped [`EntityId`]. The implicit account
///   component index is not serialized.
#[derive(
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Default,
    Debug,
    BorshSerialize,
    BorshDeserialize,
    DescribeAbi,
)]
#[repr(transparent)]
pub struct GvmAccount(EntityId);

/// Errors returned when constructing a [`GvmAccount`] from a [`GvmContract`],
/// [`GvmComponentId`], or its bech32m string form.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum GvmAccountParseError {
    /// String is not valid bech32m (HRP grd@) or has wrong payload length.
    #[error("Invalid GvmAccount: invalid bech32m or wrong payload length")]
    InvalidFormat,
    /// Component index is non-zero. Only index 0 represents an account.
    #[error("Invalid GvmAccount: component index must be 0, got {actual}")]
    NonAccountComponentIndex {
        /// The non-zero component index that was decoded.
        actual: u32,
    },
    /// Component is at index 0 but is not the built-in account (a contract
    /// has been installed at the account slot).
    #[error("Invalid GvmAccount: component at index 0 is not the built-in account")]
    NotBuiltinAccount,
}

impl GvmAccount {
    /// Constructs a [`GvmAccount`] from an [`EntityId`].
    pub const fn new(entity_id: EntityId) -> Self {
        Self(entity_id)
    }

    /// Returns the wrapped [`EntityId`].
    pub const fn entity_id(self) -> EntityId {
        self.0
    }

    /// Returns the implicit component index used by every [`GvmAccount`].
    pub const fn component_index() -> VmComponentIndex {
        GVM_ACCOUNT_COMPONENT_INDEX
    }

    /// Builds an ACCOUNT-indexed [`GvmComponentId`] under `contract` and `component_code_id`.
    pub fn component_id_for(
        self,
        contract: GvmContract,
        component_code_id: Option<GvmComponentCodeId>,
    ) -> GvmComponentId {
        let header = GvmComponentHeader::builder()
            .version(ContractVersion::LATEST)
            .index(GvmComponentIndex::ACCOUNT)
            .contract(contract)
            .component_code_id(component_code_id.unwrap_or_default())
            .build();
        GvmComponentId::new(self.0, header)
    }
}

impl From<EntityId> for GvmAccount {
    fn from(value: EntityId) -> Self {
        Self::new(value)
    }
}

impl From<GvmAccount> for EntityId {
    fn from(value: GvmAccount) -> Self {
        value.0
    }
}

/// Every [`GvmAccount`] is the [`GvmContract`] with the same entity as deployer
/// and component index [`GvmComponentIndex::ACCOUNT`].
impl From<GvmAccount> for GvmContract {
    fn from(account: GvmAccount) -> Self {
        GvmContract::new(account.entity_id(), GvmComponentIndex::ACCOUNT)
    }
}

/// Recovers a [`GvmAccount`] from a [`GvmContract`] whose component index is
/// [`GvmComponentIndex::ACCOUNT`]. Fails for any non-account contract.
impl TryFrom<GvmContract> for GvmAccount {
    type Error = GvmAccountParseError;

    fn try_from(contract: GvmContract) -> Result<Self, Self::Error> {
        let idx: u32 = contract.component_index().into();
        let expected_idx: u32 = u32::from(GVM_ACCOUNT_COMPONENT_INDEX);
        if idx != expected_idx {
            return Err(GvmAccountParseError::NonAccountComponentIndex { actual: idx });
        }
        Ok(Self::new(contract.deployer()))
    }
}

/// Every [`GvmAccount`] has a canonical [`GvmComponentId`] for the built-in
/// account component (index 0, default contract).
impl From<GvmAccount> for GvmComponentId {
    fn from(account: GvmAccount) -> Self {
        GvmComponentId::account_for(account.entity_id())
    }
}

/// Recovers a [`GvmAccount`] from a [`GvmComponentId`] that points at the
/// built-in account component. Fails when the component is at a non-zero
/// index, or at index 0 but with a user-installed contract.
impl TryFrom<GvmComponentId> for GvmAccount {
    type Error = GvmAccountParseError;

    fn try_from(component_id: GvmComponentId) -> Result<Self, Self::Error> {
        let header = component_id.header();
        let idx: u32 = (*header.index()).into();
        let expected_idx: u32 = u32::from(GVM_ACCOUNT_COMPONENT_INDEX);
        if idx != expected_idx {
            return Err(GvmAccountParseError::NonAccountComponentIndex { actual: idx });
        }
        if !header.is_account() {
            return Err(GvmAccountParseError::NotBuiltinAccount);
        }
        Ok(Self::new(*component_id.component_entity_id()))
    }
}

/// Display delegates to [`GvmContract`] so the bech32m HRP / 36-byte payload
/// encoding stays in one place.
impl fmt::Display for GvmAccount {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&GvmContract::from(*self), f)
    }
}

/// `FromStr` parses the bech32m form via [`GvmContract::from_str`] and then
/// validates that the component index is [`GvmComponentIndex::ACCOUNT`].
impl FromStr for GvmAccount {
    type Err = GvmAccountParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let contract = GvmContract::from_str(s).map_err(|_| GvmAccountParseError::InvalidFormat)?;
        Self::try_from(contract)
    }
}

impl HashDigest for GvmAccount {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        self.0.hash_digest(state)
    }
}

impl serde::Serialize for GvmAccount {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.collect_str(self)
    }
}

impl<'de> serde::Deserialize<'de> for GvmAccount {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let s = <String as serde::Deserialize>::deserialize(deserializer)?;
        Self::from_str(&s).map_err(serde::de::Error::custom)
    }
}

#[cfg(feature = "std")]
impl schemars::JsonSchema for GvmAccount {
    fn schema_name() -> String {
        "GvmAccount".to_string()
    }

    fn json_schema(_gen: &mut schemars::r#gen::SchemaGenerator) -> schemars::schema::Schema {
        // Encoded form is bech32m of a fixed 36-byte payload, HRP "grd@".
        // That yields exactly: 4 (HRP) + 1 (separator) + 58 (data) + 6 (checksum) = 69 chars.
        // bech32 charset is the 32-char lowercase alphabet from BIP-0173.
        // cspell:ignore qpzry tvdw khce
        const ENCODED_LEN: u32 = 69;
        let pattern = "^grd@1[qpzry9x8gf2tvdw0s3jn54khce6mua7l]{64}$".to_owned();
        schemars::schema::SchemaObject {
            instance_type: Some(schemars::schema::InstanceType::String.into()),
            string: Some(Box::new(schemars::schema::StringValidation {
                min_length: Some(ENCODED_LEN),
                max_length: Some(ENCODED_LEN),
                pattern: Some(pattern),
            })),
            metadata: Some(Box::new(schemars::schema::Metadata {
                title: Some("GvmAccount".to_owned()),
                description: Some(
                    "Bech32m-encoded GvmAccount: HRP grd@ over 36 bytes (entity_id || 0u32_LE)."
                        .to_string(),
                ),
                ..Default::default()
            })),
            ..Default::default()
        }
        .into()
    }
}

/// Errors that can occur while converting serialized component identifier bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum GvmContractBytesError {
    /// The string is not valid bech32m (HRP grd@) or the decoded payload is not a valid GvmContract.
    #[error(
        "Invalid GvmContract format: expected bech32m (HRP grd@) encoding {GVM_ROOT_BYTES_LEN} bytes"
    )]
    InvalidFormat,
    /// The byte slice length does not match the expected size.
    #[error("GvmContract serialization must be {GVM_ROOT_BYTES_LEN} bytes, got {actual}")]
    InvalidLength { actual: usize },
}

/// Identifies a specific GVM root (deployer + component index).
///
/// Serializes to/from a hex string for JSON-RPC wire format compatibility.
#[derive(
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Debug,
    BorshSerialize,
    BorshDeserialize,
    Default,
    DescribeAbi,
    FromBytes,
    IntoBytes,
    KnownLayout,
    Immutable,
)]
#[repr(C)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct GvmContract {
    deployer: EntityId,
    component_index: GvmComponentIndex,
}

gen_serialization::impl_hex_serde!(GvmContract, GVM_ROOT_BYTES_LEN, fallible);

#[cfg(feature = "std")]
gen_serialization::impl_hex_json_schema!(GvmContract, GVM_ROOT_BYTES_LEN);

impl HashDigest for GvmContract {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        self.deployer.hash_digest(state);
        self.component_index.hash_digest(state);
    }
}

impl GvmContract {
    pub fn new(deployer: EntityId, component_index: GvmComponentIndex) -> Self {
        Self {
            deployer,
            component_index,
        }
    }

    pub fn new_from_entity_component_id(
        deployer: EntityId,
        entity_component_id: EntityComponentId,
    ) -> Self {
        Self {
            deployer,
            component_index: GvmComponentIndex::specified(entity_component_id.index()),
        }
    }

    pub fn deployer(&self) -> EntityId {
        self.deployer
    }

    pub fn component_index(&self) -> GvmComponentIndex {
        self.component_index
    }

    pub fn entity_component_id(&self) -> EntityComponentId {
        EntityComponentId::new(self.component_index.into(), VmId::Gvm)
    }

    /// This is used to convert a gvm contract to a gvm component id.
    pub fn to_gvm_component_id(&self, component_code_id: GvmComponentCodeId) -> GvmComponentId {
        let component_entity = self.deployer();
        let index = self.component_index();
        // Use root role variant of the component_code_id
        let root_component_code_id = component_code_id.root_component_code_id();
        let header = GvmComponentHeader::new(
            ContractVersion::LATEST,
            index,
            *self,
            root_component_code_id,
        );
        GvmComponentId {
            component_entity_id: component_entity,
            header,
        }
    }

    const ENTITY_ID_BYTES_LEN: usize = size_of::<EntityId>();
    const COMPONENT_INDEX_BYTES_LEN: usize = size_of::<VmComponentIndex>();

    /// Serializes this gvm system into a fixed-length byte array used by RPC interfaces.
    ///
    /// # Returns
    ///
    /// A fixed-length byte array representing the gvm system
    ///
    /// # Notes
    /// - TODO: CORE-357 - https://linear.app/genlabs/issue/CORE-357/make-componentid-self-serialize-into-a-human-readable-id
    ///   Remove this method and implement a Serialize impl trait
    pub fn to_serialized_bytes(&self) -> [u8; GVM_ROOT_BYTES_LEN] {
        let mut bytes = [0u8; GVM_ROOT_BYTES_LEN];
        bytes[..Self::ENTITY_ID_BYTES_LEN].copy_from_slice(self.deployer.as_array());
        let index: u32 = self.component_index.into();
        bytes[Self::ENTITY_ID_BYTES_LEN..].copy_from_slice(&index.to_le_bytes());
        bytes
    }

    pub fn try_from_serialized_bytes(bytes: &[u8]) -> Result<Self, GvmContractBytesError> {
        if bytes.len() != GVM_ROOT_BYTES_LEN {
            return Err(GvmContractBytesError::InvalidLength {
                actual: bytes.len(),
            });
        }
        let mut deployer_bytes = [0u8; Self::ENTITY_ID_BYTES_LEN];
        deployer_bytes.copy_from_slice(&bytes[..Self::ENTITY_ID_BYTES_LEN]);
        let deployer = EntityId::from_bytes(deployer_bytes);

        let mut index_bytes = [0u8; Self::COMPONENT_INDEX_BYTES_LEN];
        index_bytes.copy_from_slice(&bytes[Self::ENTITY_ID_BYTES_LEN..]);
        let index_value = u32::from_le_bytes(index_bytes);
        let index = VmComponentIndex::new(index_value);
        Ok(GvmContract::new(deployer, index.into()))
    }
}

impl FromStr for GvmContract {
    type Err = DecodeGvmRootPayloadError;

    /// Parses from Display format (single bech32m string, HRP grd@). Payload must be GVM_ROOT_BYTES_LEN bytes.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let arr = decode_bech32m_root_payload(s)?;
        Self::try_from_serialized_bytes(&arr).map_err(|_| DecodeGvmRootPayloadError::InvalidFormat)
    }
}

impl TryFrom<&GvmContract> for String {
    type Error = Bech32AddressError;

    fn try_from(g: &GvmContract) -> Result<Self, Self::Error> {
        encode_bech32m(GVM_COMPONENT_ID_HRP, &g.to_serialized_bytes())
    }
}

impl fmt::Display for GvmContract {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = String::try_from(self).map_err(|_| fmt::Error)?;
        f.write_str(&s)
    }
}

/// Index for a push operation that uploads code to the blockchain.
#[derive(
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Debug,
    BorshSerialize,
    BorshDeserialize,
    DescribeAbi,
    FromBytes,
    IntoBytes,
    KnownLayout,
    Immutable,
)]
#[cfg_attr(feature = "atomics", derive(serde::Serialize, serde::Deserialize))]
#[repr(transparent)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct GvmPushIndex(u32);

impl GvmPushIndex {
    /// First push index (used when no pushes have been made yet).
    pub const FIRST: Self = Self(1);

    pub fn increment_by_one(self) -> Result<Self, IncrementError<Self>> {
        match self.0.checked_add(1) {
            Some(new_value) => Ok(GvmPushIndex(new_value)),
            None => Err(IncrementError { value: self }),
        }
    }

    /// Creates a new `GvmPushIndex` from the given value.
    ///
    /// # Parameters
    ///
    /// * `value` - The raw u32 index value representing the push sequence number.
    ///
    /// # Returns
    ///
    /// A `GvmPushIndex` containing the specified value.
    pub const fn new(value: u32) -> Self {
        GvmPushIndex(value)
    }
}

impl From<GvmPushIndex> for u32 {
    fn from(index: GvmPushIndex) -> Self {
        index.0
    }
}

impl HashDigest for GvmPushIndex {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        state.update(self.0.to_le_bytes());
    }
}

impl GenSafeSerialize for GvmPushIndex {}

impl fmt::Display for GvmPushIndex {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Uniquely identifies a pushed bundle of code artifacts.
#[derive(
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Debug,
    BorshSerialize,
    BorshDeserialize,
    DescribeAbi,
    FromBytes,
    IntoBytes,
    KnownLayout,
    Immutable,
)]
#[repr(C)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct GvmContractCodeId {
    pub pusher_entity: EntityId,
    pub push_index: GvmPushIndex,
}

impl GvmContractCodeId {
    pub const fn new(pusher_entity: EntityId, push_index: GvmPushIndex) -> Self {
        Self {
            pusher_entity,
            push_index,
        }
    }

    /// Creates a [`GvmComponentCodeId`] for a specific component type within this contract code.
    pub const fn component_code_id(
        self,
        component_type_index: ComponentTypeIndex,
    ) -> GvmComponentCodeId {
        GvmComponentCodeId {
            contract_code_id: self,
            component_type_index,
        }
    }

    /// Serialized form used for Display/wire: pusher_entity (32 bytes) + push_index (4 bytes LE).
    fn to_serialized_bytes(self) -> [u8; GVM_ROOT_BYTES_LEN] {
        let mut bytes = [0u8; GVM_ROOT_BYTES_LEN];
        bytes[0..32].copy_from_slice(self.pusher_entity.as_array());
        let v: u32 = self.push_index.into();
        bytes[32..GVM_ROOT_BYTES_LEN].copy_from_slice(&v.to_le_bytes());
        bytes
    }

    /// Deserializes from the same layout as `to_serialized_bytes`.
    fn from_serialized_bytes(bytes: &[u8; GVM_ROOT_BYTES_LEN]) -> Self {
        let mut eb = [0u8; 32];
        eb.copy_from_slice(&bytes[0..32]);
        let pusher_entity = EntityId::from_bytes(eb);
        let push_index = GvmPushIndex::new(u32::from_le_bytes([
            bytes[32], bytes[33], bytes[34], bytes[35],
        ]));
        GvmContractCodeId::new(pusher_entity, push_index)
    }
}

impl HashDigest for GvmContractCodeId {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        self.pusher_entity.hash_digest(state);
        self.push_index.hash_digest(state);
    }
}

impl TryFrom<&GvmContractCodeId> for String {
    type Error = Bech32AddressError;

    fn try_from(g: &GvmContractCodeId) -> Result<Self, Self::Error> {
        encode_bech32m(GVM_COMPONENT_ID_HRP, &g.to_serialized_bytes())
    }
}

impl fmt::Display for GvmContractCodeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = String::try_from(self).map_err(|_| fmt::Error)?;
        f.write_str(&s)
    }
}

impl FromStr for GvmContractCodeId {
    type Err = DecodeGvmRootPayloadError;

    /// Parses from Display format (single bech32m string, HRP grd@). Payload must be GVM_ROOT_BYTES_LEN bytes.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let arr = decode_bech32m_root_payload(s)?;
        Ok(GvmContractCodeId::from_serialized_bytes(&arr))
    }
}

gen_serialization::impl_hex_serde!(GvmContractCodeId, GVM_ROOT_BYTES_LEN, infallible);

#[cfg(feature = "std")]
gen_serialization::impl_hex_json_schema!(GvmContractCodeId, GVM_ROOT_BYTES_LEN);

/// Uniquely represents a single code artifact.
///
/// A code artifact is identified by the push that uploaded it and the role index
/// within that push. This is used to identify executable code in the GVM.
#[derive(
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Debug,
    BorshSerialize,
    BorshDeserialize,
    DescribeAbi,
    serde::Serialize,
    serde::Deserialize,
    FromBytes,
    IntoBytes,
    KnownLayout,
    Immutable,
)]
#[cfg_attr(feature = "std", derive(schemars::JsonSchema))]
#[repr(C)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct GvmComponentCodeId {
    contract_code_id: GvmContractCodeId,
    component_type_index: ComponentTypeIndex,
}

impl GvmComponentCodeId {
    pub const fn new(
        pusher_entity: EntityId,
        push_index: GvmPushIndex,
        component_type_index: ComponentTypeIndex,
    ) -> Self {
        Self {
            contract_code_id: GvmContractCodeId::new(pusher_entity, push_index),
            component_type_index,
        }
    }

    pub const fn new_root(contract_code_id: GvmContractCodeId) -> Self {
        Self {
            contract_code_id,
            component_type_index: ComponentTypeIndex::ROOT,
        }
    }

    pub fn contract_code_id(&self) -> GvmContractCodeId {
        self.contract_code_id
    }

    pub fn pusher_entity(&self) -> EntityId {
        self.contract_code_id.pusher_entity
    }

    pub fn push_index(&self) -> GvmPushIndex {
        self.contract_code_id.push_index
    }

    pub fn component_type_index(&self) -> ComponentTypeIndex {
        self.component_type_index
    }

    /// Returns a root GvmComponentCodeId (with ComponentTypeIndex 0) from this GvmComponentCodeId's contract_code_id
    pub const fn root_component_code_id(&self) -> Self {
        Self {
            contract_code_id: self.contract_code_id,
            component_type_index: ComponentTypeIndex::ROOT,
        }
    }

    /// Returns a new GvmComponentCodeId with the specified role index, preserving the contract_code_id
    pub const fn code_id_for_role(&self, component_type_index: ComponentTypeIndex) -> Self {
        Self {
            contract_code_id: self.contract_code_id,
            component_type_index,
        }
    }
}

impl HashDigest for GvmComponentCodeId {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        self.contract_code_id.hash_digest(state);
        self.component_type_index.hash_digest(state);
    }
}

impl GenSafeSerialize for GvmComponentCodeId {}

impl fmt::Display for GvmComponentCodeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}@{}", self.contract_code_id, self.component_type_index)
    }
}

/// Shared header for GVM component metadata.
///
/// This header is used both on the host and in the VM as the canonical
/// representation of GVM component identity.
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
    bon::Builder,
    DescribeAbi,
    serde::Serialize,
    serde::Deserialize,
)]
#[cfg_attr(feature = "std", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct GvmComponentHeader {
    version: ContractVersion,
    index: GvmComponentIndex,
    contract: GvmContract,
    component_code_id: GvmComponentCodeId,
}

impl GvmComponentHeader {
    pub(crate) fn new(
        version: ContractVersion,
        index: GvmComponentIndex,
        root: GvmContract,
        component_code_id: GvmComponentCodeId,
    ) -> Self {
        Self {
            version,
            index,
            contract: root,
            component_code_id,
        }
    }

    pub fn component_code_id(&self) -> &GvmComponentCodeId {
        &self.component_code_id
    }

    pub fn contract(&self) -> &GvmContract {
        &self.contract
    }

    pub fn version(&self) -> &ContractVersion {
        &self.version
    }

    pub fn index(&self) -> &GvmComponentIndex {
        &self.index
    }

    /// Returns a new header with the index replaced.
    pub fn with_index(&self, index: GvmComponentIndex) -> Self {
        Self {
            version: self.version,
            index,
            contract: self.contract,
            component_code_id: self.component_code_id,
        }
    }

    /// Returns a new header with the contract replaced.
    pub fn with_contract(&self, contract: GvmContract) -> Self {
        Self {
            version: self.version,
            index: self.index,
            contract,
            component_code_id: self.component_code_id,
        }
    }

    /// Returns a new header with the component_code_id replaced.
    pub fn with_code_id(&self, component_code_id: GvmComponentCodeId) -> Self {
        Self {
            version: self.version,
            index: self.index,
            contract: self.contract,
            component_code_id,
        }
    }

    /// Returns true if this header represents the built-in account.
    ///
    /// The account is the component at index 0 with the default contract.
    /// Any non-default contract at index 0 is user-deployed code, not the account.
    pub fn is_account(&self) -> bool {
        self.index.is_account() && self.contract == GvmContract::default()
    }

    /// Returns a new header with the version replaced.
    pub fn with_version(&self, version: ContractVersion) -> Self {
        Self {
            version,
            index: self.index,
            contract: self.contract,
            component_code_id: self.component_code_id,
        }
    }
}

impl HashDigest for GvmComponentHeader {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        self.version.hash_digest(state);
        self.index.hash_digest(state);
        self.contract.hash_digest(state);
        self.component_code_id.hash_digest(state);
    }
}

/// Identifies a specific applicative GVM component instance (component entity + header).
/// Contains the storage key plus applicative information for validations and orientation in the GVM.
///
/// Serde/JSON uses the structured `component_entity_id` + `header` representation of this type.
///
/// For human-readable CLI input/output, [`fmt::Display`] and [`FromStr`] use two or four
/// comma-separated bech32m parts (HRP `grd@`), not a single bech32m string.
///
/// # Equality and Hashing Semantics
///
/// `GvmComponentId` uses custom equality, hashing, and ordering: if either component has
/// `ContractVersion::LATEST`, the version comparison is skipped. This allows latest-version
/// matching to act
/// as a wildcard that matches any version, which is useful for checks where the exact
/// version shouldn't matter.
///
/// **Important**: The version field is NOT included in hashing or equality comparisons when
/// `Latest` is involved, ensuring consistent behavior with HashMap/HashSet lookups.
#[derive(
    Clone, Copy, BorshSerialize, BorshDeserialize, DescribeAbi, serde::Serialize, serde::Deserialize,
)]
#[cfg_attr(feature = "std", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct GvmComponentId {
    component_entity_id: EntityId,
    header: GvmComponentHeader,
}

impl PartialEq for GvmComponentId {
    /// Compares two `GvmComponentId` instances.
    ///
    /// If either component has `ContractVersion::LATEST`, the version comparison is skipped.
    /// This allows latest-version matching to act as a wildcard that matches any version.
    ///
    /// Delegates to `Ord::cmp` to avoid duplicating comparison logic.
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == core::cmp::Ordering::Equal
    }
}

impl Eq for GvmComponentId {}

impl core::hash::Hash for GvmComponentId {
    /// Hashes a `GvmComponentId` without including the version field.
    ///
    /// This maintains the invariant that if `a == b`, then `hash(a) == hash(b)`,
    /// which is required for correct HashMap/HashSet behavior when `Latest` is used.
    fn hash<H: core::hash::Hasher>(&self, state: &mut H) {
        self.component_entity_id.hash(state);
        self.header.index.hash(state);
        self.header.contract.hash(state);
        self.header.component_code_id.hash(state);
    }
}

impl PartialOrd for GvmComponentId {
    fn partial_cmp(&self, other: &Self) -> Option<core::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for GvmComponentId {
    /// Compares two `GvmComponentId` instances for ordering.
    ///
    /// Version is compared only if both are `Specific`. If either is `Latest`,
    /// only the other fields are compared, maintaining consistency with `PartialEq`.
    fn cmp(&self, other: &Self) -> core::cmp::Ordering {
        match self.component_entity_id.cmp(&other.component_entity_id) {
            core::cmp::Ordering::Equal => {}
            ord => return ord,
        }
        match self.header.index.cmp(&other.header.index) {
            core::cmp::Ordering::Equal => {}
            ord => return ord,
        }
        match self.header.contract.cmp(&other.header.contract) {
            core::cmp::Ordering::Equal => {}
            ord => return ord,
        }
        match self
            .header
            .component_code_id
            .cmp(&other.header.component_code_id)
        {
            core::cmp::Ordering::Equal => {}
            ord => return ord,
        }
        if self.header.version.is_latest() || other.header.version.is_latest() {
            return core::cmp::Ordering::Equal;
        }
        self.header.version.cmp(&other.header.version)
    }
}

impl GvmComponentId {
    pub fn new(component_entity_id: EntityId, header: GvmComponentHeader) -> Self {
        Self {
            component_entity_id,
            header,
        }
    }

    pub fn component_entity_id(&self) -> &EntityId {
        &self.component_entity_id
    }

    pub fn header(&self) -> &GvmComponentHeader {
        &self.header
    }

    pub fn root_component_id(&self) -> Self {
        let version = self.header.version();
        let index = self.header.contract().component_index();
        let component_entity = self.header.contract().deployer();
        let contract = self.header.contract();
        let root_component_code_id = self.header.component_code_id().root_component_code_id();
        Self {
            component_entity_id: component_entity,
            header: GvmComponentHeader::new(*version, index, *contract, root_component_code_id),
        }
    }

    pub fn account_component_id(&self) -> Self {
        Self::account_for(*self.component_entity_id())
    }

    /// Creates a `GvmComponentId` for the Account (component index 0) of the given entity.
    pub fn account_for(entity_id: EntityId) -> Self {
        Self {
            component_entity_id: entity_id,
            header: GvmComponentHeader::new(
                ContractVersion::LATEST,
                GvmComponentIndex::ACCOUNT,
                GvmContract::default(),
                GvmComponentCodeId::default(),
            ),
        }
    }

    /// Converts this component ID to its `GvmContract` representation.
    pub fn to_gvm_contract(&self) -> GvmContract {
        // take the entity and the component index from the component id
        let component_entity = *self.component_entity_id();
        let component_index = self.header().index();
        GvmContract::new(component_entity, *component_index)
    }

    /// Returns a new GvmComponentId with the component_code_id in the header replaced.
    pub fn with_code_id(&self, component_code_id: GvmComponentCodeId) -> Self {
        Self {
            component_entity_id: self.component_entity_id,
            header: self.header.with_code_id(component_code_id),
        }
    }

    /// Returns a new GvmComponentId with the index in the header replaced.
    pub fn with_index(&self, index: GvmComponentIndex) -> Self {
        Self {
            component_entity_id: self.component_entity_id,
            header: self.header.with_index(index),
        }
    }

    /// Returns a new GvmComponentId with the contract in the header replaced.
    pub fn with_contract(&self, contract: GvmContract) -> Self {
        Self {
            component_entity_id: self.component_entity_id,
            header: self.header.with_contract(contract),
        }
    }

    /// Returns a new GvmComponentId with the version set to `ContractVersion::LATEST`.
    ///
    /// This is used when storing owners in `InstalledComponentInfo` to ensure that
    /// owner checks are version-agnostic (the stored owner with `Latest` will match
    /// any caller version via the custom `PartialEq` implementation).
    pub fn with_latest_version(&self) -> Self {
        Self {
            component_entity_id: self.component_entity_id,
            header: self.header.with_version(ContractVersion::LATEST),
        }
    }

    /// First part of Display format: bech32m (HRP grd@) of entity_id (32 bytes) + component index (4 bytes LE).
    fn entity_and_index_part(&self) -> Result<String, Bech32AddressError> {
        let mut part1_bytes = [0u8; GVM_ROOT_BYTES_LEN];
        part1_bytes[0..32].copy_from_slice(self.component_entity_id.as_array());
        let index_value: u32 = (*self.header.index()).into();
        part1_bytes[32..GVM_ROOT_BYTES_LEN].copy_from_slice(&index_value.to_le_bytes());
        encode_bech32m(GVM_COMPONENT_ID_HRP, &part1_bytes)
    }
}

impl HashDigest for GvmComponentId {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        self.component_entity_id().hash_digest(state);
        self.header().hash_digest(state);
    }
}

impl fmt::Debug for GvmComponentId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let system_code_hash = {
            let mut hasher = Sha256::new();
            self.header.contract().hash_digest(&mut hasher);
            self.header.component_code_id().hash_digest(&mut hasher);
            let hash_bytes = hasher.finalize();
            u32::from_le_bytes([hash_bytes[0], hash_bytes[1], hash_bytes[2], hash_bytes[3]])
        };
        let index = self.header.index().into_u32();
        write!(
            f,
            "{}[Gvm/{}:{}]",
            self.component_entity_id, index, system_code_hash
        )
    }
}

impl TryFrom<&GvmComponentId> for String {
    type Error = Bech32AddressError;

    fn try_from(g: &GvmComponentId) -> Result<Self, Self::Error> {
        let p1 = g.entity_and_index_part()?;
        let p2 = String::try_from(g.header.contract())?;
        if *g.header.component_code_id() == GvmComponentCodeId::default() {
            return Ok(format!("{p1},{p2}"));
        }
        let p3 = String::try_from(&g.header.component_code_id().contract_code_id())?;
        let p4 = String::try_from(&g.header.component_code_id().component_type_index())?;
        Ok(format!("{p1},{p2},{p3},{p4}"))
    }
}

/// Renders as two or four comma-separated bech32m parts (HRP `grd@`)
impl fmt::Display for GvmComponentId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = String::try_from(self).map_err(|_| fmt::Error)?;
        f.write_str(&s)
    }
}

/// Parses the first part of [`GvmComponentId`] Display format: bech32m (HRP grd@) of entity_id (32 bytes) + component index (4 bytes LE).
fn parse_entity_and_index_part(
    s: &str,
) -> Result<(EntityId, GvmComponentIndex), GvmComponentIdParseError> {
    let part1 = decode_bech32m(GVM_COMPONENT_ID_HRP, s)
        .map_err(|_| GvmComponentIdParseError::InvalidEntityAndComponentIndexPart)?;
    if part1.len() != GVM_ROOT_BYTES_LEN {
        return Err(GvmComponentIdParseError::InvalidEntityAndComponentIndexPart);
    }
    let mut entity_bytes = [0u8; 32];
    entity_bytes.copy_from_slice(&part1[0..32]);
    let component_entity_id = EntityId::from_bytes(entity_bytes);
    let index_value = u32::from_le_bytes([part1[32], part1[33], part1[34], part1[35]]);
    let component_index = GvmComponentIndex::from(VmComponentIndex::new(index_value));
    Ok((component_entity_id, component_index))
}

fn parse_entity_index_and_contract_parts(
    entity_and_index_part: &str,
    contract_part: &str,
) -> Result<(EntityId, GvmComponentIndex, GvmContract), GvmComponentIdParseError> {
    let (component_entity_id, component_index) =
        parse_entity_and_index_part(entity_and_index_part)?;
    let contract = GvmContract::from_str(contract_part)
        .map_err(|_| GvmComponentIdParseError::InvalidContractPart)?;
    Ok((component_entity_id, component_index, contract))
}

fn parse_short_form(
    entity_and_index_part: &str,
    contract_part: &str,
) -> Result<GvmComponentId, GvmComponentIdParseError> {
    let (component_entity_id, header_index, contract) =
        parse_entity_index_and_contract_parts(entity_and_index_part, contract_part)?;
    let header = GvmComponentHeader::new(
        ContractVersion::LATEST,
        header_index,
        contract,
        GvmComponentCodeId::default(),
    );
    Ok(GvmComponentId::new(component_entity_id, header))
}
fn parse_full_form(
    entity_and_index_part: &str,
    contract_part: &str,
    contract_code_id_part: &str,
    component_type_index_part: &str,
) -> Result<GvmComponentId, GvmComponentIdParseError> {
    let (component_entity_id, header_index, contract) =
        parse_entity_index_and_contract_parts(entity_and_index_part, contract_part)?;
    let contract_code_id = GvmContractCodeId::from_str(contract_code_id_part)
        .map_err(|_| GvmComponentIdParseError::InvalidContractCodeIdPart)?;
    let component_type_index = ComponentTypeIndex::from_str(component_type_index_part)
        .map_err(|_| GvmComponentIdParseError::InvalidComponentTypeIndexPart)?;
    let component_code_id = GvmComponentCodeId::new(
        contract_code_id.pusher_entity,
        contract_code_id.push_index,
        component_type_index,
    );
    let header = GvmComponentHeader::new(
        ContractVersion::LATEST,
        header_index,
        contract,
        component_code_id,
    );
    Ok(GvmComponentId::new(component_entity_id, header))
}

impl FromStr for GvmComponentId {
    type Err = GvmComponentIdParseError;
    /// Parses from Display format: two or four bech32m (HRP grd@) parts separated by comma.
    ///
    /// **Note:** The Display format does not encode [`ContractVersion`]. Parsed values
    /// always have `ContractVersion::LATEST`; version information is ignored when
    /// parsing.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let parts: Vec<&str> = s.split(',').collect();
        match parts.as_slice() {
            [p1, p2] => parse_short_form(p1, p2),
            [p1, p2, p3, p4] => parse_full_form(p1, p2, p3, p4),
            _ => Err(GvmComponentIdParseError::InvalidPartCount {
                actual: u8::try_from(parts.len()).unwrap_or(u8::MAX),
            }),
        }
    }
}

impl From<GvmComponentId> for ComponentId {
    fn from(gvm_component_id: GvmComponentId) -> Self {
        let entity = *gvm_component_id.component_entity_id();
        let vm_component_index: VmComponentIndex = (*gvm_component_id.header().index()).into();
        let entity_component_id = EntityComponentId::new(vm_component_index, VmId::Gvm);
        ComponentId::new(entity, entity_component_id)
    }
}

/// The caller/origin of an operation in GVM context.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Hash,
    BorshSerialize,
    BorshDeserialize,
    EnumDiscriminants,
    DescribeAbi,
    serde::Serialize,
    serde::Deserialize,
)]
#[cfg_attr(feature = "std", derive(schemars::JsonSchema))]
#[repr(u8)]
#[borsh(use_discriminant = true)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum GvmOrigin<S: Signer> {
    Signer(S) = 0,
    Component(GvmComponentId) = 1,
}

impl From<EntityId> for GvmOrigin<EntityIdSigner> {
    fn from(entity_id: EntityId) -> Self {
        GvmOrigin::Signer(EntityIdSigner::from(entity_id))
    }
}

impl<S: Signer> From<GvmComponentId> for GvmOrigin<S> {
    fn from(component_id: GvmComponentId) -> Self {
        GvmOrigin::Component(component_id)
    }
}

impl<S: Signer> GvmOrigin<S> {
    pub fn is_external(&self) -> bool {
        matches!(self, GvmOrigin::Signer(_))
    }

    pub fn is_account(&self) -> bool {
        matches!(
            self,
            GvmOrigin::Component(component_id) if component_id.header().is_account()
        )
    }

    pub fn entity_id(&self) -> &EntityId
    where
        S: Signer<Identity = EntityId>,
    {
        match self {
            GvmOrigin::Signer(signer) => signer.identity(),
            GvmOrigin::Component(component_id) => component_id.component_entity_id(),
        }
    }

    pub fn component_id(&self) -> Option<&GvmComponentId> {
        match self {
            GvmOrigin::Signer(_) => None,
            GvmOrigin::Component(component_id) => Some(component_id),
        }
    }
}

impl GvmOrigin<EntityIdSigner> {
    pub fn is_canonical(&self, entity_id: EntityId) -> bool {
        matches!(self, GvmOrigin::Signer(signer) if EntityId::from(*signer) == entity_id)
    }

    /// Derives an EntityId for an entity owned by this origin.
    ///
    /// The derivation is deterministic and depends on the owner type:
    /// - For `Signer`: `EntityId = sha256("Grid entity ID" + key_type + signer_pubkey)` -
    ///   deterministic, one entity per signer
    /// - For `Component`: `EntityId = hash(component_id + sequence_number + operation_index)` - unique per sequence and operation index
    ///
    /// This allows:
    /// - Each signer to have a single deterministic entity address
    /// - Components to create infinite entities (each with a unique sequence number and operation index)
    ///
    /// # Arguments
    ///
    /// * `sequence_number` - For component-owned entities, this provides uniqueness.
    /// * `operation_index` - For component-owned entities, this provides uniqueness.
    ///   For signer-owned entities, this parameters are ignored (signers derive exactly one
    ///   deterministic entity ID regardless of the values passed).
    pub fn derive_new_entity_id(&self, sequence_number: u64, operation_index: u32) -> EntityId {
        let mut hasher = Sha256::new();
        match self {
            GvmOrigin::Signer(signer) => {
                // We are only allowing a canonical entity for a signer upon creation
                // in case we want to add multiple entities per signer in the future, we need to
                // use the sequence number to derive the entity id like for the component flow below.
                let entity_id = (*signer).into();
                return entity_id;
            }
            GvmOrigin::Component(component_id) => {
                // Component-owned: unique per sequence number
                // Prefix with 2 to distinguish from signer derivation
                hasher.update([2u8]);
                component_id.hash_digest(&mut hasher);
                hasher.update(sequence_number.to_le_bytes());
                hasher.update(operation_index.to_le_bytes());
            }
        }
        EntityId::from_slice(&hasher.finalize())
    }
}

impl<S: Signer> HashDigest for GvmOrigin<S> {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        state.update((self.discriminant() as u8).to_le_bytes());
        match self {
            GvmOrigin::Signer(signer) => signer.hash_digest(state),
            GvmOrigin::Component(component_id) => component_id.hash_digest(state),
        }
    }
}

pub type DefaultGvmOrigin = GvmOrigin<EntityIdSigner>;

/// The owner of a component in GVM context.
#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    Hash,
    BorshSerialize,
    BorshDeserialize,
    EnumDiscriminants,
    DescribeAbi,
    serde::Serialize,
    serde::Deserialize,
)]
#[cfg_attr(feature = "std", derive(schemars::JsonSchema))]
#[repr(u8)]
#[borsh(use_discriminant = true)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum ComponentOwner {
    Signer(Box<EntityIdSigner>) = 0,
    Component(Box<GvmComponentId>) = 1,
    Canonical = 2,
}

impl From<GvmComponentId> for ComponentOwner {
    fn from(component_id: GvmComponentId) -> Self {
        ComponentOwner::component(component_id)
    }
}

impl From<DefaultGvmOrigin> for ComponentOwner {
    fn from(origin: DefaultGvmOrigin) -> Self {
        match origin {
            DefaultGvmOrigin::Signer(signer) => ComponentOwner::signer(signer),
            DefaultGvmOrigin::Component(component_id) => ComponentOwner::component(component_id),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum ComponentOwnerFromOriginError {
    #[error("Component owner origin must be a component")]
    NotAComponent,
}

impl ComponentOwner {
    pub const fn canonical() -> Self {
        Self::Canonical
    }

    pub fn signer(signer: impl Into<EntityIdSigner>) -> Self {
        Self::Signer(Box::new(signer.into()))
    }

    pub fn component(component_id: GvmComponentId) -> Self {
        Self::Component(Box::new(component_id))
    }

    /// Returns `true` when ownership is not delegated to another component.
    ///
    /// Both `Signer` and `Canonical` satisfy this: neither variant points at a
    /// component owner, even when canonical ownership still refers to the same
    /// entity as the owned component.
    pub fn is_external(&self) -> bool {
        matches!(self, ComponentOwner::Signer(_) | ComponentOwner::Canonical)
    }

    pub fn is_canonical(&self) -> bool {
        matches!(self, ComponentOwner::Canonical)
    }

    pub fn component_id(&self) -> Option<&GvmComponentId> {
        match self {
            ComponentOwner::Signer(_) | ComponentOwner::Canonical => None,
            ComponentOwner::Component(component_id) => Some(component_id),
        }
    }

    /// Resolves this owner into a caller origin for the owning entity.
    ///
    /// `Canonical` stores no signer payload, so it resolves to the signer of
    /// `component_entity_id`.
    pub fn origin(&self, component_entity_id: EntityId) -> DefaultGvmOrigin {
        match self {
            ComponentOwner::Signer(signer) => GvmOrigin::Signer(**signer),
            ComponentOwner::Component(component_id) => GvmOrigin::Component(**component_id),
            ComponentOwner::Canonical => GvmOrigin::from(component_entity_id),
        }
    }

    /// Applies storage normalization for ownership within the given entity.
    ///
    /// This upgrades component owners to `ContractVersion::LATEST` and
    /// canonicalizes same-entity signer ownership.
    pub fn normalize_for_entity(self, component_entity_id: EntityId) -> Self {
        self.with_latest_version()
            .canonicalize_for_entity(component_entity_id)
    }

    /// Converts an account-owner origin into the normalized stored representation.
    ///
    /// This upgrades component owners to `ContractVersion::LATEST` and canonicalizes
    /// same-entity signer ownership.
    pub fn account_owner_from_origin(origin: DefaultGvmOrigin, entity_id: EntityId) -> Self {
        Self::from(origin).normalize_for_entity(entity_id)
    }

    pub fn component_owner_from_origin(
        origin: DefaultGvmOrigin,
    ) -> Result<Self, ComponentOwnerFromOriginError> {
        let owner = Self::from(origin).with_latest_version();
        match owner.component_id() {
            Some(_) => Ok(owner),
            None => Err(ComponentOwnerFromOriginError::NotAComponent),
        }
    }

    /// Returns a new component owner with version set to `ContractVersion::LATEST`
    /// for the `Component` variant.
    pub fn with_latest_version(self) -> Self {
        match self {
            ComponentOwner::Signer(signer) => ComponentOwner::Signer(signer),
            ComponentOwner::Component(component_id) => {
                ComponentOwner::Component(Box::new(component_id.with_latest_version()))
            }
            ComponentOwner::Canonical => ComponentOwner::Canonical,
        }
    }

    /// Replaces explicit signer ownership with canonical ownership when the
    /// signer's entity matches the owned entity.
    pub fn canonicalize_for_entity(self, component_entity_id: EntityId) -> Self {
        match self {
            ComponentOwner::Signer(signer) if EntityId::from(*signer) == component_entity_id => {
                ComponentOwner::Canonical
            }
            other => other,
        }
    }
}

impl HashDigest for ComponentOwner {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        state.update((self.discriminant() as u8).to_le_bytes());
        match self {
            ComponentOwner::Signer(signer) => signer.hash_digest(state),
            ComponentOwner::Component(component_id) => component_id.hash_digest(state),
            ComponentOwner::Canonical => {}
        }
    }
}

/// Status of a component installation.
///
/// Tracks whether a component is still being installed or is ready for use.
#[derive(
    Debug,
    Clone,
    Copy,
    BorshSerialize,
    BorshDeserialize,
    PartialEq,
    Eq,
    Default,
    strum_macros::EnumDiscriminants,
    strum_macros::FromRepr,
)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[repr(u8)]
#[borsh(use_discriminant = true)]
pub enum ComponentInstallationStatus {
    /// Component is currently being installed (not yet ready for calls)
    #[default]
    Installing = 0,
    /// Component installation is complete and ready for use
    Ready = 1,
    /// Future: Component is being uninstalled
    Uninstalling = 2,
}

impl HashDigest for ComponentInstallationStatus {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        state.update((self.discriminant() as u8).to_le_bytes());
    }
}

/// Information about an installed component.
///
/// Contains the essential metadata needed to identify and verify a component:
/// - `gvm_contract`: The GvmContract this component belongs to. For root components (role 0),
///   this equals the component's own identity. For role components, this is the parent root.
/// - `component_code_id`: The unique identifier for the code running in this component.
/// - `owner`: The owner that owns/controls this component.
/// - `status`: The installation status of the component.
/// - `installed_version`: The contract version at which this component was installed.
#[derive(Debug, Clone, PartialEq, Eq, BorshDeserialize, BorshSerialize, bon::Builder)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct InstalledComponentInfo {
    pub gvm_contract: GvmContract,
    pub component_code_id: GvmComponentCodeId,
    pub owner: ComponentOwner,
    pub status: ComponentInstallationStatus,
    pub installed_version: ContractVersion,
}

impl InstalledComponentInfo {
    /// Creates a `GvmComponentId` for this installed component at the given entity and index.
    ///
    /// The version in the returned component ID header is taken from `installed_version`.
    pub fn component_id(
        &self,
        entity_id: EntityId,
        component_index: VmComponentIndex,
    ) -> GvmComponentId {
        let header = GvmComponentHeader::builder()
            .version(self.installed_version)
            .index(GvmComponentIndex::specified(component_index))
            .contract(self.gvm_contract)
            .component_code_id(self.component_code_id)
            .build();
        GvmComponentId::new(entity_id, header)
    }
}

impl HashDigest for InstalledComponentInfo {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        self.gvm_contract.hash_digest(state);
        self.component_code_id.hash_digest(state);
        self.owner.hash_digest(state);
        self.status.hash_digest(state);
        self.installed_version.hash_digest(state);
    }
}

impl GenSafeSerialize for InstalledComponentInfo {}

#[cfg(test)]
mod tests {
    #[cfg(not(feature = "std"))]
    extern crate alloc;

    use super::*;
    #[cfg(not(feature = "std"))]
    use alloc::format;
    use borsh::{from_slice, to_vec};
    use core::cmp::Ordering;

    const GVM_COMPONENT_ID_SHORT_PART_COUNT: usize = 2;
    const GVM_COMPONENT_ID_FULL_PART_COUNT: usize = 4;

    fn fixture_component_entity_id() -> EntityId {
        EntityId::from_u64(0xdeadbeefcafebabe)
    }

    fn fixture_component_index() -> GvmComponentIndex {
        GvmComponentIndex::specified(VmComponentIndex::new(7))
    }

    fn fixture_contract() -> GvmContract {
        GvmContract::new(
            EntityId::from_u64(0x1234567890abcdef),
            GvmComponentIndex::specified(VmComponentIndex::new(3)),
        )
    }

    fn fixture_contract_code_id() -> GvmContractCodeId {
        GvmContractCodeId::new(EntityId::from_u64(0x0badf00d), GvmPushIndex::new(11))
    }

    fn fixture_component_id(component_code_id: GvmComponentCodeId) -> GvmComponentId {
        let header = GvmComponentHeader::builder()
            .version(ContractVersion::LATEST)
            .index(fixture_component_index())
            .contract(fixture_contract())
            .component_code_id(component_code_id)
            .build();
        GvmComponentId::new(fixture_component_entity_id(), header)
    }

    #[test]
    fn gvm_account_component_id_for_uses_account_index_and_supplied_contract() {
        let account = GvmAccount::new(fixture_component_entity_id());
        let contract = fixture_contract();

        let id = account.component_id_for(contract, None);

        assert_eq!(*id.component_entity_id(), fixture_component_entity_id());
        assert_eq!(*id.header().index(), GvmComponentIndex::ACCOUNT);
        assert_eq!(*id.header().contract(), contract);
        assert_eq!(
            *id.header().component_code_id(),
            GvmComponentCodeId::default()
        );
        assert_eq!(*id.header().version(), ContractVersion::LATEST);
    }

    #[test]
    fn gvm_account_component_id_for_uses_supplied_component_code_id() {
        let account = GvmAccount::new(fixture_component_entity_id());
        let contract = fixture_contract();
        let code_id = GvmComponentCodeId::new_root(fixture_contract_code_id())
            .code_id_for_role(ComponentTypeIndex::new(2));

        let id = account.component_id_for(contract, Some(code_id));

        assert_eq!(*id.header().component_code_id(), code_id);
    }

    #[test]
    fn gvm_component_index_serialization_roundtrip() {
        // Account variant
        let original_unspecified = GvmComponentIndex::ACCOUNT;
        let serialized_unspecified =
            to_vec(&original_unspecified).expect("Failed to serialize Account variant");
        let deserialized_unspecified: GvmComponentIndex =
            from_slice(&serialized_unspecified).expect("Failed to deserialize Account variant");
        assert_eq!(original_unspecified, deserialized_unspecified);

        // Specified variant
        let component_index = VmComponentIndex::new(42);
        let original_specified = GvmComponentIndex::specified(component_index);
        let serialized_specified =
            to_vec(&original_specified).expect("Failed to serialize Specified variant");
        let deserialized_specified: GvmComponentIndex =
            from_slice(&serialized_specified).expect("Failed to deserialize Specified variant");
        assert_eq!(original_specified, deserialized_specified);
    }

    #[test]
    fn gvm_contract_display_roundtrip() {
        let deployer = EntityId::from_u64(0x1234567890abcdef);
        let index = GvmComponentIndex::specified(VmComponentIndex::new(42));
        let original = GvmContract::new(deployer, index);

        let s = format!("{original}");
        let parsed: GvmContract = s.parse().expect("Display roundtrip should parse");
        assert_eq!(parsed, original);
    }

    #[test]
    fn gvm_origin_signer() {
        let entity = EntityId::from_u64(123);
        let origin = GvmOrigin::from(entity);
        assert!(origin.is_external());
        assert_eq!(origin.entity_id(), &entity);
        assert_eq!(origin.component_id(), None);
    }

    #[test]
    fn gvm_origin_component() {
        let entity = EntityId::from_u64(456);
        let contract_code_id =
            GvmContractCodeId::new(EntityId::from_u64(789), GvmPushIndex::new(1));
        let root_component_code_id = GvmComponentCodeId::new_root(contract_code_id);
        let system = GvmContract::new(
            entity,
            GvmComponentIndex::specified(VmComponentIndex::new(1)),
        );
        let header = GvmComponentHeader::builder()
            .version(ContractVersion::LATEST)
            .index(GvmComponentIndex::specified(VmComponentIndex::new(1)))
            .contract(system)
            .component_code_id(root_component_code_id)
            .build();
        let component_id = GvmComponentId::new(entity, header);
        let origin = DefaultGvmOrigin::Component(component_id);

        assert!(!origin.is_external());
        assert_eq!(origin.entity_id(), &entity);
        assert_eq!(origin.component_id(), Some(&component_id));
    }

    #[test]
    fn gvm_origin_hash_digest() {
        let entity = EntityId::from_u64(123);
        let signer_origin = GvmOrigin::from(entity);

        let contract_code_id =
            GvmContractCodeId::new(EntityId::from_u64(789), GvmPushIndex::new(1));
        let root_component_code_id = GvmComponentCodeId::new_root(contract_code_id);
        let system = GvmContract::new(
            entity,
            GvmComponentIndex::specified(VmComponentIndex::new(1)),
        );
        let header = GvmComponentHeader::builder()
            .version(ContractVersion::LATEST)
            .index(GvmComponentIndex::specified(VmComponentIndex::new(1)))
            .contract(system)
            .component_code_id(root_component_code_id)
            .build();
        let component_id = GvmComponentId::new(entity, header);
        let component_origin = DefaultGvmOrigin::Component(component_id);

        // Test that different variants produce different hashes
        let mut hasher1 = Sha256::new();
        let mut hasher2 = Sha256::new();

        signer_origin.hash_digest(&mut hasher1);
        component_origin.hash_digest(&mut hasher2);

        let hash1 = hasher1.finalize();
        let hash2 = hasher2.finalize();

        assert_ne!(hash1, hash2);

        // Test that same variants produce same hashes
        let mut hasher3 = Sha256::new();
        signer_origin.hash_digest(&mut hasher3);
        let hash3 = hasher3.finalize();

        let mut hasher4 = Sha256::new();
        signer_origin.hash_digest(&mut hasher4);
        let hash4 = hasher4.finalize();

        assert_eq!(hash3, hash4);
    }

    #[test]
    fn derive_entity_id_signer_ignores_sequence_number() {
        let signer_entity = EntityId::from_u64(123);
        let signer_origin = GvmOrigin::from(signer_entity);

        // Signer derivation ignores sequence_number - always produces the same EntityId
        let entity_0 = signer_origin.derive_new_entity_id(0, 0);
        let entity_1 = signer_origin.derive_new_entity_id(1, 0);
        let entity_999 = signer_origin.derive_new_entity_id(999, 0);

        assert_eq!(entity_0, entity_1);
        assert_eq!(entity_1, entity_999);
    }

    #[test]
    fn derive_entity_id_component_uses_sequence_number() {
        let entity = EntityId::from_u64(456);
        let contract_code_id =
            GvmContractCodeId::new(EntityId::from_u64(789), GvmPushIndex::new(1));
        let root_component_code_id = GvmComponentCodeId::new_root(contract_code_id);
        let system = GvmContract::new(
            entity,
            GvmComponentIndex::specified(VmComponentIndex::new(1)),
        );
        let header = GvmComponentHeader::builder()
            .version(ContractVersion::LATEST)
            .index(GvmComponentIndex::specified(VmComponentIndex::new(1)))
            .contract(system)
            .component_code_id(root_component_code_id)
            .build();
        let component_id = GvmComponentId::new(entity, header);
        let component_origin = DefaultGvmOrigin::Component(component_id);

        // Component derivation uses sequence_number - different numbers produce different EntityIds
        let entity_0 = component_origin.derive_new_entity_id(0, 0);
        let entity_1 = component_origin.derive_new_entity_id(1, 0);
        let entity_2 = component_origin.derive_new_entity_id(2, 0);

        assert_ne!(entity_0, entity_1);
        assert_ne!(entity_1, entity_2);
        assert_ne!(entity_0, entity_2);
    }

    #[test]
    fn derive_entity_id_component_is_deterministic() {
        let entity = EntityId::from_u64(456);
        let contract_code_id =
            GvmContractCodeId::new(EntityId::from_u64(789), GvmPushIndex::new(1));
        let root_component_code_id = GvmComponentCodeId::new_root(contract_code_id);
        let system = GvmContract::new(
            entity,
            GvmComponentIndex::specified(VmComponentIndex::new(1)),
        );
        let header = GvmComponentHeader::builder()
            .version(ContractVersion::LATEST)
            .index(GvmComponentIndex::specified(VmComponentIndex::new(1)))
            .contract(system)
            .component_code_id(root_component_code_id)
            .build();
        let component_id = GvmComponentId::new(entity, header);
        let component_origin = DefaultGvmOrigin::Component(component_id);

        // Same origin + same sequence number = same EntityId (deterministic)
        let first_call = component_origin.derive_new_entity_id(42, 0);
        let second_call = component_origin.derive_new_entity_id(42, 0);

        assert_eq!(first_call, second_call);
    }

    #[test]
    fn derive_entity_id_signer_vs_component_differ() {
        let entity = EntityId::from_u64(123);
        let signer_origin = GvmOrigin::from(entity);

        let contract_code_id =
            GvmContractCodeId::new(EntityId::from_u64(789), GvmPushIndex::new(1));
        let root_component_code_id = GvmComponentCodeId::new_root(contract_code_id);
        let system = GvmContract::new(
            entity,
            GvmComponentIndex::specified(VmComponentIndex::new(1)),
        );
        let header = GvmComponentHeader::builder()
            .version(ContractVersion::LATEST)
            .index(GvmComponentIndex::specified(VmComponentIndex::new(1)))
            .contract(system)
            .component_code_id(root_component_code_id)
            .build();
        let component_id = GvmComponentId::new(entity, header);
        let component_origin = DefaultGvmOrigin::Component(component_id);

        // Signer and component origins produce different EntityIds (prefix distinguishes them)
        let signer_derived = signer_origin.derive_new_entity_id(0, 0);
        let component_derived = component_origin.derive_new_entity_id(0, 0);

        assert_ne!(signer_derived, component_derived);
    }

    #[test]
    fn gvm_component_id_implements_ord() {
        // Create two component IDs with different entity IDs
        let entity_a = EntityId::from_u64(100);
        let entity_b = EntityId::from_u64(200);

        let contract_code_id =
            GvmContractCodeId::new(EntityId::from_u64(789), GvmPushIndex::new(1));
        let root_component_code_id = GvmComponentCodeId::new_root(contract_code_id);
        let system = GvmContract::new(
            entity_a,
            GvmComponentIndex::specified(VmComponentIndex::new(1)),
        );
        let header = GvmComponentHeader::builder()
            .version(ContractVersion::LATEST)
            .index(GvmComponentIndex::specified(VmComponentIndex::new(1)))
            .contract(system)
            .component_code_id(root_component_code_id)
            .build();

        let component_id_a = GvmComponentId::new(entity_a, header);
        let component_id_b = GvmComponentId::new(entity_b, header);

        // Test PartialOrd operators
        assert!(component_id_a < component_id_b);
        assert!(component_id_a <= component_id_b);
        assert!(component_id_b > component_id_a);
        assert!(component_id_b >= component_id_a);

        // Test Ord::cmp
        assert_eq!(component_id_a.cmp(&component_id_b), Ordering::Less);
        assert_eq!(component_id_b.cmp(&component_id_a), Ordering::Greater);
        assert_eq!(component_id_a.cmp(&component_id_a), Ordering::Equal);
    }

    #[test]
    fn gvm_component_id_ordering_is_consistent() {
        // Create component IDs and verify ordering is consistent and transitive
        let entity_a = EntityId::from_u64(1);
        let entity_b = EntityId::from_u64(2);
        let entity_c = EntityId::from_u64(3);

        let contract_code_id =
            GvmContractCodeId::new(EntityId::from_u64(789), GvmPushIndex::new(1));
        let root_component_code_id = GvmComponentCodeId::new_root(contract_code_id);
        let system = GvmContract::new(
            entity_a,
            GvmComponentIndex::specified(VmComponentIndex::new(1)),
        );
        let header = GvmComponentHeader::builder()
            .version(ContractVersion::LATEST)
            .index(GvmComponentIndex::specified(VmComponentIndex::new(1)))
            .contract(system)
            .component_code_id(root_component_code_id)
            .build();

        let component_id_a = GvmComponentId::new(entity_a, header);
        let component_id_b = GvmComponentId::new(entity_b, header);
        let component_id_c = GvmComponentId::new(entity_c, header);

        // Transitivity: if a < b and b < c, then a < c
        // Use small values (1, 2, 3) that maintain LE byte ordering
        assert!(component_id_a < component_id_b);
        assert!(component_id_b < component_id_c);
        assert!(component_id_a < component_id_c);

        // Equal values compare equal
        let component_id_a_copy = GvmComponentId::new(entity_a, header);
        assert_eq!(component_id_a.cmp(&component_id_a_copy), Ordering::Equal);
    }

    #[test]
    fn test_parse_2_part_format() {
        let entity_and_index_part_result =
            fixture_component_id(GvmComponentCodeId::default()).entity_and_index_part();
        let entity_and_index_part =
            entity_and_index_part_result.expect("entity/index part should encode");
        let contract = format!("{}", fixture_contract());
        let input = format!("{entity_and_index_part},{contract}");

        let parsed = GvmComponentId::from_str(&input).expect("2-part format should parse");

        assert_eq!(parsed.component_entity_id(), &fixture_component_entity_id());
        assert_eq!(parsed.header().index(), &fixture_component_index());
        assert_eq!(parsed.header().contract(), &fixture_contract());
        assert_eq!(
            parsed.header().component_code_id(),
            &GvmComponentCodeId::default()
        );
        assert_eq!(parsed.header().version(), &ContractVersion::LATEST);
    }

    #[test]
    fn test_parse_4_part_format() {
        let contract_code_id = fixture_contract_code_id();
        let component_type_index = ComponentTypeIndex::new(5);
        let entity_and_index_part_result =
            fixture_component_id(GvmComponentCodeId::default()).entity_and_index_part();
        let entity_and_index_part =
            entity_and_index_part_result.expect("entity/index part should encode");
        let input = format!(
            "{},{},{},{}",
            entity_and_index_part,
            fixture_contract(),
            contract_code_id,
            component_type_index
        );

        let parsed = GvmComponentId::from_str(&input).expect("4-part format should parse");

        assert_eq!(parsed.component_entity_id(), &fixture_component_entity_id());
        assert_eq!(parsed.header().index(), &fixture_component_index());
        assert_eq!(parsed.header().contract(), &fixture_contract());
        assert_eq!(
            parsed.header().component_code_id(),
            &GvmComponentCodeId::new(
                contract_code_id.pusher_entity,
                contract_code_id.push_index,
                component_type_index,
            )
        );
        assert_eq!(parsed.header().version(), &ContractVersion::LATEST);
    }

    #[test]
    fn test_display_picks_shortest_format() {
        let short = format!("{}", fixture_component_id(GvmComponentCodeId::default()));
        let full_component_id = fixture_component_id(GvmComponentCodeId::new(
            fixture_contract_code_id().pusher_entity,
            fixture_contract_code_id().push_index,
            ComponentTypeIndex::new(5),
        ));
        let full = format!("{full_component_id}");

        assert_eq!(short.split(',').count(), GVM_COMPONENT_ID_SHORT_PART_COUNT);
        assert_eq!(full.split(',').count(), GVM_COMPONENT_ID_FULL_PART_COUNT);
    }

    #[test]
    fn test_display_uses_required_ordering() {
        let contract_code_id = fixture_contract_code_id();
        let component_id = fixture_component_id(GvmComponentCodeId::new(
            contract_code_id.pusher_entity,
            contract_code_id.push_index,
            ComponentTypeIndex::new(5),
        ));
        let entity_and_index_part_result = component_id.entity_and_index_part();
        let entity_and_index_part =
            entity_and_index_part_result.expect("entity/component index part should encode");
        let rendered = format!("{component_id}");
        let parts: Vec<&str> = rendered.split(',').collect();

        assert_eq!(parts.len(), GVM_COMPONENT_ID_FULL_PART_COUNT);
        assert_eq!(parts[0], entity_and_index_part);
        assert_eq!(parts[1], format!("{}", fixture_contract()));
        assert_eq!(parts[2], format!("{contract_code_id}"));
        assert_eq!(parts[3], format!("{}", ComponentTypeIndex::new(5)));
    }

    #[test]
    fn test_full_form_component_id_short_form_matches_expected_prefix() {
        let contract_code_id = fixture_contract_code_id();
        let full_form_component_id = fixture_component_id(GvmComponentCodeId::new(
            contract_code_id.pusher_entity,
            contract_code_id.push_index,
            ComponentTypeIndex::new(5),
        ));
        let full_form = format!("{full_form_component_id}");
        let short_form_component_id =
            full_form_component_id.with_code_id(GvmComponentCodeId::default());
        let short_form = format!("{short_form_component_id}");
        let full_parts: Vec<&str> = full_form.split(',').collect();

        assert_eq!(full_parts.len(), GVM_COMPONENT_ID_FULL_PART_COUNT);
        assert_eq!(short_form, format!("{},{}", full_parts[0], full_parts[1]));
    }

    #[test]
    fn test_roundtrip_2_part() {
        let original = fixture_component_id(GvmComponentCodeId::default());
        let rendered = format!("{original}");
        let parsed = GvmComponentId::from_str(&rendered).expect("2-part roundtrip should parse");

        assert_eq!(parsed, original);
    }

    #[test]
    fn test_roundtrip_4_part() {
        let contract_code_id = fixture_contract_code_id();
        let original = fixture_component_id(GvmComponentCodeId::new(
            contract_code_id.pusher_entity,
            contract_code_id.push_index,
            ComponentTypeIndex::new(5),
        ));
        let rendered = format!("{original}");
        let parsed = GvmComponentId::from_str(&rendered).expect("4-part roundtrip should parse");

        assert_eq!(parsed, original);
    }

    #[test]
    fn test_invalid_part_counts() {
        assert_eq!(
            GvmComponentId::from_str(""),
            Err(GvmComponentIdParseError::InvalidPartCount { actual: 1 })
        );
        assert_eq!(
            GvmComponentId::from_str("grd@1abc"),
            Err(GvmComponentIdParseError::InvalidPartCount { actual: 1 })
        );
        assert_eq!(
            GvmComponentId::from_str("a,b,c"),
            Err(GvmComponentIdParseError::InvalidPartCount { actual: 3 })
        );
        assert_eq!(
            GvmComponentId::from_str("a,b,c,d,e"),
            Err(GvmComponentIdParseError::InvalidPartCount { actual: 5 })
        );
    }

    #[test]
    fn test_invalid_entity_and_index_part_error() {
        let input = format!("not-bech32,{}", fixture_contract());

        assert_eq!(
            GvmComponentId::from_str(&input),
            Err(GvmComponentIdParseError::InvalidEntityAndComponentIndexPart)
        );
    }

    #[test]
    fn test_invalid_contract_part_error() {
        let entity_and_index_part_result =
            fixture_component_id(GvmComponentCodeId::default()).entity_and_index_part();
        let entity_and_index_part =
            entity_and_index_part_result.expect("entity/index part should encode");
        let input = format!("{entity_and_index_part},not-bech32");

        assert_eq!(
            GvmComponentId::from_str(&input),
            Err(GvmComponentIdParseError::InvalidContractPart)
        );
    }

    #[test]
    fn test_invalid_contract_code_id_part_error() {
        let entity_and_index_part_result =
            fixture_component_id(GvmComponentCodeId::default()).entity_and_index_part();
        let entity_and_index_part =
            entity_and_index_part_result.expect("entity/index part should encode");
        let input = format!(
            "{},{},not-bech32,{}",
            entity_and_index_part,
            fixture_contract(),
            ComponentTypeIndex::new(5)
        );

        assert_eq!(
            GvmComponentId::from_str(&input),
            Err(GvmComponentIdParseError::InvalidContractCodeIdPart)
        );
    }

    #[test]
    fn test_invalid_component_type_index_part_error() {
        let contract_code_id = fixture_contract_code_id();
        let entity_and_index_part_result =
            fixture_component_id(GvmComponentCodeId::default()).entity_and_index_part();
        let entity_and_index_part =
            entity_and_index_part_result.expect("entity/index part should encode");
        let input = format!(
            "{},{},{},not-bech32",
            entity_and_index_part,
            fixture_contract(),
            contract_code_id
        );

        assert_eq!(
            GvmComponentId::from_str(&input),
            Err(GvmComponentIdParseError::InvalidComponentTypeIndexPart)
        );
    }

    #[test]
    fn account_owner_from_origin_canonicalizes_same_entity_signer() {
        let entity_id = EntityId::from_u64(7);
        let owner = ComponentOwner::account_owner_from_origin(
            DefaultGvmOrigin::Signer(EntityIdSigner::from(entity_id)),
            entity_id,
        );

        assert_eq!(owner, ComponentOwner::Canonical);
    }

    #[test]
    fn component_owner_origin_reifies_canonical_as_same_entity_signer() {
        let entity_id = EntityId::from_u64(7);
        let owner = ComponentOwner::canonical();

        assert_eq!(owner.origin(entity_id), DefaultGvmOrigin::from(entity_id));
    }

    #[test]
    fn component_owner_origin_preserves_explicit_signer() {
        let owner_entity_id = EntityId::from_u64(7);
        let explicit_signer_entity_id = EntityId::from_u64(8);
        let owner = ComponentOwner::signer(explicit_signer_entity_id);

        assert_eq!(
            owner.origin(owner_entity_id),
            DefaultGvmOrigin::from(explicit_signer_entity_id)
        );
    }

    #[test]
    fn account_owner_from_origin_preserves_external_signer() {
        let account_entity_id = EntityId::from_u64(7);
        let signer_entity_id = EntityId::from_u64(8);
        let owner = ComponentOwner::account_owner_from_origin(
            DefaultGvmOrigin::Signer(EntityIdSigner::from(signer_entity_id)),
            account_entity_id,
        );

        assert_eq!(
            owner,
            ComponentOwner::signer(EntityIdSigner::from(signer_entity_id))
        );
    }

    #[test]
    fn account_owner_from_origin_sets_component_version_to_latest() {
        let entity_id = EntityId::from_u64(7);
        let component_id = GvmComponentId::new(
            entity_id,
            GvmComponentHeader::builder()
                .version(ContractVersion::INITIAL_CODE_VERSION)
                .index(GvmComponentIndex::ACCOUNT)
                .contract(GvmContract::default())
                .component_code_id(GvmComponentCodeId::default())
                .build(),
        );

        let owner = ComponentOwner::account_owner_from_origin(
            DefaultGvmOrigin::Component(component_id),
            entity_id,
        );

        assert_eq!(
            owner,
            ComponentOwner::component(component_id.with_latest_version())
        );
    }

    #[test]
    fn gvm_component_header_with_helpers_replace_only_target_field() {
        let original = GvmComponentHeader::builder()
            .version(ContractVersion::INITIAL_CODE_VERSION)
            .index(fixture_component_index())
            .contract(fixture_contract())
            .component_code_id(GvmComponentCodeId::new(
                fixture_contract_code_id().pusher_entity,
                fixture_contract_code_id().push_index,
                ComponentTypeIndex::new(5),
            ))
            .build();

        let replacement_index = GvmComponentIndex::specified(VmComponentIndex::new(9));
        let replaced_index = original.with_index(replacement_index);
        assert_eq!(replaced_index.index(), &replacement_index);
        assert_eq!(replaced_index.contract(), original.contract());
        assert_eq!(replaced_index.version(), original.version());
        assert_eq!(
            replaced_index.component_code_id(),
            original.component_code_id()
        );

        let replacement_contract = GvmContract::new(
            EntityId::from_u64(999),
            GvmComponentIndex::specified(VmComponentIndex::new(3)),
        );
        let replaced_contract = original.with_contract(replacement_contract);
        assert_eq!(replaced_contract.contract(), &replacement_contract);
        assert_eq!(replaced_contract.index(), original.index());
        assert_eq!(replaced_contract.version(), original.version());
        assert_eq!(
            replaced_contract.component_code_id(),
            original.component_code_id()
        );
    }

    #[test]
    fn gvm_component_id_with_helpers_preserve_component_entity_id() {
        let original = fixture_component_id(GvmComponentCodeId::default());

        let replacement_index = GvmComponentIndex::specified(VmComponentIndex::new(11));
        let changed_index = original.with_index(replacement_index);
        assert_eq!(
            changed_index.component_entity_id(),
            original.component_entity_id()
        );
        assert_eq!(changed_index.header().index(), &replacement_index);

        let replacement_contract = GvmContract::new(
            EntityId::from_u64(111),
            GvmComponentIndex::specified(VmComponentIndex::new(2)),
        );
        let changed_contract = original.with_contract(replacement_contract);
        assert_eq!(
            changed_contract.component_entity_id(),
            original.component_entity_id()
        );
        assert_eq!(changed_contract.header().contract(), &replacement_contract);
    }

    #[test]
    fn component_owner_from_origin_accepts_component() {
        let entity_id = EntityId::from_u64(7);
        let component_id = GvmComponentId::new(
            entity_id,
            GvmComponentHeader::builder()
                .version(ContractVersion::INITIAL_CODE_VERSION)
                .index(GvmComponentIndex::ACCOUNT)
                .contract(GvmContract::default())
                .component_code_id(GvmComponentCodeId::default())
                .build(),
        );

        let owner =
            ComponentOwner::component_owner_from_origin(DefaultGvmOrigin::Component(component_id))
                .expect("component origin should convert to component owner");

        assert_eq!(
            owner,
            ComponentOwner::component(component_id.with_latest_version())
        );
    }

    #[test]
    fn component_owner_from_origin_rejects_signer() {
        let entity_id = EntityId::from_u64(7);

        let err = ComponentOwner::component_owner_from_origin(DefaultGvmOrigin::Signer(
            EntityIdSigner::from(entity_id),
        ))
        .expect_err("signer origin should be rejected");

        assert_eq!(err, ComponentOwnerFromOriginError::NotAComponent);
    }

    #[test]
    fn default_gvm_origin_is_canonical_only_for_same_entity_signer() {
        let entity_id = EntityId::from_u64(7);
        let other_entity_id = EntityId::from_u64(8);
        let signer_origin = DefaultGvmOrigin::Signer(EntityIdSigner::from(entity_id));
        let component_origin = DefaultGvmOrigin::Component(GvmComponentId::account_for(entity_id));

        assert!(signer_origin.is_canonical(entity_id));
        assert!(!signer_origin.is_canonical(other_entity_id));
        assert!(!component_origin.is_canonical(entity_id));
    }

    #[test]
    fn gvm_contract_code_id_from_str_valid() {
        let expected = GvmContractCodeId::new(
            EntityId::from_u64(0x1234567890abcdef),
            GvmPushIndex::new(42),
        );
        let valid_str = format!("{expected}");
        let result = GvmContractCodeId::from_str(&valid_str).expect("should parse Display output");
        assert_eq!(result, expected);
    }

    #[test]
    fn gvm_contract_code_id_from_str_invalid() {
        let invalid_no_colon =
            "0x1234567890abcdef1234567890abcdef1234567890abcdef1234567890abcdef42";
        assert_eq!(
            GvmContractCodeId::from_str(invalid_no_colon),
            Err(DecodeGvmRootPayloadError::InvalidFormat)
        );

        let invalid_extra_colon =
            "0x1234567890abcdef1234567890abcdef1234567890abcdef1234567890abcdef:42:extra";
        assert_eq!(
            GvmContractCodeId::from_str(invalid_extra_colon),
            Err(DecodeGvmRootPayloadError::InvalidFormat)
        );

        // Non-numeric push index
        let invalid_non_numeric =
            "0x1234567890abcdef1234567890abcdef1234567890abcdef1234567890abcdef:abc";
        let result_non_numeric = GvmContractCodeId::from_str(invalid_non_numeric);
        assert_eq!(
            result_non_numeric,
            Err(DecodeGvmRootPayloadError::InvalidFormat)
        );

        // Empty push index
        let invalid_empty = "0x1234567890abcdef1234567890abcdef1234567890abcdef1234567890abcdef:";
        let result_empty = GvmContractCodeId::from_str(invalid_empty);
        assert_eq!(result_empty, Err(DecodeGvmRootPayloadError::InvalidFormat));

        // Push index with leading whitespace (parse::<u32> does not trim whitespace)
        let invalid_leading_ws =
            "0x1234567890abcdef1234567890abcdef1234567890abcdef1234567890abcdef: 42";
        let result_leading_ws = GvmContractCodeId::from_str(invalid_leading_ws);
        assert_eq!(
            result_leading_ws,
            Err(DecodeGvmRootPayloadError::InvalidFormat)
        );

        // Push index with trailing whitespace (parse::<u32> does not trim whitespace)
        let invalid_trailing_ws =
            "0x1234567890abcdef1234567890abcdef1234567890abcdef1234567890abcdef:42 ";
        let result_trailing_ws = GvmContractCodeId::from_str(invalid_trailing_ws);
        assert_eq!(
            result_trailing_ws,
            Err(DecodeGvmRootPayloadError::InvalidFormat)
        );

        // Negative number (u32::parse doesn't accept negatives)
        let invalid_negative =
            "0x1234567890abcdef1234567890abcdef1234567890abcdef1234567890abcdef:-1";
        let result_negative = GvmContractCodeId::from_str(invalid_negative);
        assert_eq!(
            result_negative,
            Err(DecodeGvmRootPayloadError::InvalidFormat)
        );

        // u32 overflow (value larger than u32::MAX)
        let invalid_overflow = format!(
            "0x1234567890abcdef1234567890abcdef1234567890abcdef1234567890abcdef:{}",
            u64::from(u32::MAX) + 1
        );
        let result_overflow = GvmContractCodeId::from_str(&invalid_overflow);
        assert_eq!(
            result_overflow,
            Err(DecodeGvmRootPayloadError::InvalidFormat)
        );

        assert_eq!(
            GvmContractCodeId::from_str(""),
            Err(DecodeGvmRootPayloadError::InvalidFormat)
        );
    }

    #[test]
    fn gvm_contract_code_id_from_str_roundtrip() {
        let entity_id = EntityId::from_u64(12345);
        let push_index = GvmPushIndex::new(42);
        let original = GvmContractCodeId::new(entity_id, push_index);

        // Convert to string and back
        let as_string: String = format!("{original}");
        let parsed =
            GvmContractCodeId::from_str(&as_string).expect("should parse own Display output");

        assert_eq!(original, parsed);
    }

    fn fixture_gvm_account() -> GvmAccount {
        GvmAccount::new(EntityId::from_u64(0xdeadbeefcafebabe))
    }

    #[test]
    fn gvm_account_display_starts_with_grd_hrp() {
        let account = fixture_gvm_account();
        let s = format!("{account}");
        assert!(s.starts_with("grd@1"), "unexpected encoding: {s}");
    }

    #[test]
    fn gvm_account_display_from_str_roundtrip() {
        let account = fixture_gvm_account();
        let s = format!("{account}");
        let parsed = GvmAccount::from_str(&s).expect("parse own Display output");
        assert_eq!(parsed, account);
        assert_eq!(parsed.entity_id(), account.entity_id());
    }

    #[test]
    fn gvm_account_from_str_rejects_non_zero_component_index() {
        // Build a 36-byte payload with component_index = 7 and bech32m-encode it
        // with the GVM HRP. GvmAccount must reject this.
        let mut payload = [0u8; GVM_ROOT_BYTES_LEN];
        payload[0..32].copy_from_slice(EntityId::from_u64(1).as_array());
        payload[32..GVM_ROOT_BYTES_LEN].copy_from_slice(&7u32.to_le_bytes());
        let s = encode_bech32m(GVM_COMPONENT_ID_HRP, &payload).expect("encode");
        let err = GvmAccount::from_str(&s).expect_err("should reject non-account index");
        assert_eq!(
            err,
            GvmAccountParseError::NonAccountComponentIndex { actual: 7 }
        );
    }

    #[test]
    fn gvm_account_from_str_rejects_invalid_format() {
        let err = GvmAccount::from_str("not-a-valid-bech32m").expect_err("should reject");
        assert_eq!(err, GvmAccountParseError::InvalidFormat);
    }

    #[test]
    fn gvm_account_serde_roundtrip_uses_bech32m() {
        let account = fixture_gvm_account();
        let json = serde_json::to_string(&account).expect("serialize");
        // The wire form is the bech32m string in quotes — not 0x-hex.
        assert!(
            json.starts_with("\"grd@1") && json.ends_with('"'),
            "unexpected JSON wire form: {json}"
        );
        let decoded: GvmAccount = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(decoded, account);
    }

    #[test]
    fn gvm_account_borsh_roundtrip_is_32_bytes() {
        let account = fixture_gvm_account();
        let bytes = to_vec(&account).expect("borsh serialize");
        assert_eq!(bytes.len(), 32, "Borsh form must match wrapped EntityId");
        let decoded: GvmAccount = from_slice(&bytes).expect("borsh deserialize");
        assert_eq!(decoded, account);
    }

    #[test]
    fn gvm_account_entity_id_from_into_roundtrip() {
        let entity = EntityId::from_u64(42);
        let account: GvmAccount = entity.into();
        assert_eq!(account.entity_id(), entity);
        let back: EntityId = account.into();
        assert_eq!(back, entity);
    }

    #[test]
    fn gvm_account_component_index_is_zero() {
        let idx: u32 = u32::from(GvmAccount::component_index());
        assert_eq!(idx, 0);
    }

    #[test]
    fn gvm_account_to_gvm_contract_roundtrip() {
        let account = fixture_gvm_account();
        let contract: GvmContract = account.into();
        assert_eq!(contract.deployer(), account.entity_id());
        assert!(contract.component_index().is_account());

        let recovered = GvmAccount::try_from(contract).expect("contract is an account");
        assert_eq!(recovered, account);
    }

    #[test]
    fn gvm_account_try_from_non_account_contract_rejected() {
        let contract = GvmContract::new(
            EntityId::from_u64(1),
            GvmComponentIndex::specified(VmComponentIndex::new(5)),
        );
        let err = GvmAccount::try_from(contract).expect_err("non-account contract must reject");
        assert_eq!(
            err,
            GvmAccountParseError::NonAccountComponentIndex { actual: 5 }
        );
    }

    #[test]
    fn gvm_account_to_gvm_component_id_roundtrip() {
        let account = fixture_gvm_account();
        let component_id: GvmComponentId = account.into();
        assert!(component_id.header().is_account());

        let recovered = GvmAccount::try_from(component_id).expect("component_id is the account");
        assert_eq!(recovered, account);
    }

    #[test]
    fn gvm_account_try_from_non_account_component_id_rejected() {
        let entity_id = EntityId::from_u64(7);
        let header = GvmComponentHeader::builder()
            .version(ContractVersion::LATEST)
            .index(GvmComponentIndex::specified(VmComponentIndex::new(2)))
            .contract(GvmContract::default())
            .component_code_id(GvmComponentCodeId::default())
            .build();
        let component_id = GvmComponentId::new(entity_id, header);
        let err = GvmAccount::try_from(component_id).expect_err("non-zero index must reject");
        assert_eq!(
            err,
            GvmAccountParseError::NonAccountComponentIndex { actual: 2 }
        );
    }

    #[test]
    fn gvm_account_try_from_user_contract_at_index_zero_rejected() {
        // index = 0 but contract is non-default (a user contract is "installed"
        // at the account slot). This is not the built-in account.
        let entity_id = EntityId::from_u64(8);
        let non_default_contract = GvmContract::new(
            EntityId::from_u64(99),
            GvmComponentIndex::specified(VmComponentIndex::new(1)),
        );
        let header = GvmComponentHeader::builder()
            .version(ContractVersion::LATEST)
            .index(GvmComponentIndex::ACCOUNT)
            .contract(non_default_contract)
            .component_code_id(GvmComponentCodeId::default())
            .build();
        let component_id = GvmComponentId::new(entity_id, header);
        let err = GvmAccount::try_from(component_id)
            .expect_err("user contract at slot 0 is not the built-in account");
        assert_eq!(err, GvmAccountParseError::NotBuiltinAccount);
    }

    #[test]
    fn gvm_account_display_matches_gvm_contract_display() {
        let account = fixture_gvm_account();
        let contract: GvmContract = account.into();
        assert_eq!(format!("{account}"), format!("{contract}"));
    }
}
