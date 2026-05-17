use borsh::{BorshDeserialize, BorshSerialize};
use core::fmt;
use digest::Digest;
use gen_digest::HashDigest;
use strum_macros::Display;

/// Unique identifier for virtual machines within the Gen blockchain system.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, BorshSerialize, BorshDeserialize, Display)]
#[repr(u8)]
#[non_exhaustive]
#[borsh(use_discriminant = true)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum VmId {
    /// The root VM ID used for entity-wide metadata and base operations.
    Root = 0,
    /// GCI (Gen Coin Implementation) - Mock coin transfers for testing purposes.
    Gci = 1,
    /// EVM (Ethereum Virtual Machine) - Ethereum-compatible smart contracts.
    Evm = 2,
    /// GVM (Gen Virtual Machine) - Gen-native high-performance execution environment.
    Gvm = 3,
    /// GSS (Gen System Service) - Provides services to other virtual machines.
    Gss = 4,
    /// Test VM - Synthetic VM compiled only with the `test-utils` feature for
    /// shard-as-unit black-box tests. Activations carry a self-describing
    /// payload (succeed / fail / continuation) the engine executes verbatim.
    /// Not present in production builds.
    #[cfg(feature = "test-utils")]
    Test = 5,
}

impl HashDigest for VmId {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        state.update((*self as u8).to_le_bytes());
    }
}

/// Error returned when converting from a raw byte to `VmId` fails.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VmIdConversionError(pub u8);

impl fmt::Display for VmIdConversionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid VmId discriminant {}", self.0)
    }
}

impl core::error::Error for VmIdConversionError {}

impl TryFrom<u8> for VmId {
    type Error = VmIdConversionError;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(VmId::Root),
            1 => Ok(VmId::Gci),
            2 => Ok(VmId::Evm),
            3 => Ok(VmId::Gvm),
            4 => Ok(VmId::Gss),
            #[cfg(feature = "test-utils")]
            5 => Ok(VmId::Test),
            other => Err(VmIdConversionError(other)),
        }
    }
}
