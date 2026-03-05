use borsh::{BorshDeserialize, BorshSerialize};
use zerocopy::byteorder::{LittleEndian, U32};
use zerocopy_derive::{FromBytes, Immutable, IntoBytes, KnownLayout};

/// Little-endian `u32` wrapper used for zerocopy-compatible storage fields.
#[derive(
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    FromBytes,
    IntoBytes,
    KnownLayout,
    Immutable,
)]
#[repr(transparent)]
pub struct U32Le(U32<LittleEndian>);

impl U32Le {
    /// Creates a new little-endian encoded value.
    pub const fn new(value: u32) -> Self {
        Self(U32::new(value))
    }

    /// Returns the decoded host-endian value.
    pub fn get(self) -> u32 {
        self.0.get()
    }
}

impl core::fmt::Debug for U32Le {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{value}", value = self.get())
    }
}

impl BorshSerialize for U32Le {
    fn serialize<W: borsh::io::Write>(&self, writer: &mut W) -> Result<(), borsh::io::Error> {
        self.get().serialize(writer)
    }
}

impl BorshDeserialize for U32Le {
    fn deserialize_reader<R: borsh::io::Read>(reader: &mut R) -> Result<Self, borsh::io::Error> {
        Ok(Self::new(u32::deserialize_reader(reader)?))
    }
}

impl serde::Serialize for U32Le {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_u32(self.get())
    }
}

impl<'de> serde::Deserialize<'de> for U32Le {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        Ok(Self::new(<u32 as serde::Deserialize>::deserialize(
            deserializer,
        )?))
    }
}

impl gen_contract_metadata::DescribeAbi for U32Le {
    fn describe() -> gen_contract_metadata::abi::abi_v1::AbiTypeInfo {
        <u32 as gen_contract_metadata::DescribeAbi>::describe()
    }
}

#[cfg(feature = "std")]
impl schemars::JsonSchema for U32Le {
    fn schema_name() -> String {
        <u32 as schemars::JsonSchema>::schema_name()
    }

    fn json_schema(generator: &mut schemars::r#gen::SchemaGenerator) -> schemars::schema::Schema {
        <u32 as schemars::JsonSchema>::json_schema(generator)
    }

    fn is_referenceable() -> bool {
        <u32 as schemars::JsonSchema>::is_referenceable()
    }
}

impl From<u32> for U32Le {
    fn from(value: u32) -> Self {
        Self::new(value)
    }
}

impl From<U32Le> for u32 {
    fn from(value: U32Le) -> Self {
        value.get()
    }
}

#[cfg(feature = "defmt")]
impl defmt::Format for U32Le {
    fn format(&self, f: defmt::Formatter<'_>) {
        defmt::write!(f, "{=u32}", self.get());
    }
}
