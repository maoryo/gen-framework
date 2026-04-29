use borsh::{BorshDeserialize, BorshSerialize};
use digest::Digest;
use gen_digest::HashDigest;
use serde::{Deserialize, Serialize};
use strum::IntoDiscriminant;
use strum_macros::{EnumDiscriminants, EnumString};

// String constants for access modifiers (used by macros and external code)
pub const PUBLIC: &str = "public";
pub const VIEW: &str = "view";
pub const OWNER: &str = "owner";
pub const PRIVATE: &str = "private";
pub const RUNTIME_ONLY: &str = "runtime_only";

/// Visibility level for a contract method: public, view, owner, private, or runtime_only.
#[cfg_attr(feature = "std", derive(schemars::JsonSchema))]
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Serialize,
    Deserialize,
    BorshSerialize,
    BorshDeserialize,
    EnumDiscriminants,
    EnumString,
)]
#[repr(u8)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case", ascii_case_insensitive)]
#[borsh(use_discriminant = true)]
pub enum AccessModifier {
    Public = 0,
    View = 1,
    Owner = 2,
    Private = 3,
    RuntimeOnly = 4,
}

impl HashDigest for AccessModifier {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        state.update((self.discriminant() as u8).to_le_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rstest::rstest;

    #[cfg(feature = "std")]
    use std::str::FromStr;

    #[cfg(not(feature = "std"))]
    use alloc::vec;
    #[cfg(not(feature = "std"))]
    use core::str::FromStr;

    #[rstest]
    #[case(0, AccessModifier::Public)]
    #[case(1, AccessModifier::View)]
    #[case(2, AccessModifier::Owner)]
    #[case(3, AccessModifier::Private)]
    #[case(4, AccessModifier::RuntimeOnly)]
    fn test_borsh_discriminant_values(#[case] discriminant: u8, #[case] expected: AccessModifier) {
        // Borsh with use_discriminant=true serializes enum variants as their u8 discriminant
        let serialized = borsh::to_vec(&expected).expect("Serialization should succeed");
        assert_eq!(serialized, vec![discriminant]);

        // Deserialize back
        let deserialized = AccessModifier::try_from_slice(&[discriminant])
            .expect("Deserialization should succeed");
        assert_eq!(deserialized, expected);
    }

    #[rstest]
    #[case(5)]
    #[case(100)]
    #[case(255)]
    fn test_borsh_invalid_discriminants(#[case] invalid_value: u8) {
        let result = AccessModifier::try_from_slice(&[invalid_value]);
        assert!(result.is_err());
    }

    #[rstest]
    #[case("public", AccessModifier::Public)]
    #[case("view", AccessModifier::View)]
    #[case("owner", AccessModifier::Owner)]
    #[case("private", AccessModifier::Private)]
    #[case("runtime_only", AccessModifier::RuntimeOnly)]
    #[case("PUBLIC", AccessModifier::Public)]
    #[case("VIEW", AccessModifier::View)]
    #[case("OWNER", AccessModifier::Owner)]
    #[case("PRIVATE", AccessModifier::Private)]
    #[case("RUNTIME_ONLY", AccessModifier::RuntimeOnly)]
    #[case("Public", AccessModifier::Public)]
    #[case("View", AccessModifier::View)]
    #[case("Owner", AccessModifier::Owner)]
    #[case("Private", AccessModifier::Private)]
    #[case("Runtime_Only", AccessModifier::RuntimeOnly)]
    fn test_try_from_valid(#[case] input: &str, #[case] expected: AccessModifier) {
        assert_eq!(AccessModifier::from_str(input), Ok(expected));
    }

    #[rstest]
    #[case("invalid")]
    #[case("")]
    fn test_try_from_invalid_strings(#[case] input: &str) {
        assert!(AccessModifier::from_str(input).is_err());
    }

    #[rstest]
    #[case("public", AccessModifier::Public)]
    #[case("view", AccessModifier::View)]
    #[case("owner", AccessModifier::Owner)]
    #[case("private", AccessModifier::Private)]
    #[case("runtime_only", AccessModifier::RuntimeOnly)]
    fn test_round_trip_string(#[case] string: &str, #[case] expected: AccessModifier) {
        let modifier = AccessModifier::from_str(string).expect("Valid string");
        assert_eq!(modifier, expected);
    }
}
