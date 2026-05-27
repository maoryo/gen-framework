// TODO(SEC-63, SEC-64, SEC-65, SEC-72, SEC-73): Pending security review of cryptographic dependencies
// (bip39, hmac, slip10_ed25519) by the Security Arbitrators council.
use std::fmt::{self, Display, Formatter};
use std::str::FromStr;

use thiserror::Error;

const HARDENED_BIT: u32 = 1 << 31;
const BIP44_PURPOSE_VALUE: u32 = 44;
const BIP44_PATH_SEGMENT_COUNT: usize = 6; // m / purpose' / coin_type' / account' / change / address_index == 6 segments
// Temporary project-specific coin type for Gen based on ASCII sums:
// `G = 71`, `E = 69`, `N = 78`, so `71 + 69 + 78 = 218`.
// Replace this with an officially assigned SLIP-0044 coin type before public freeze.
const GEN_COIN_TYPE_VALUE: u32 = 218;
const DEFAULT_BIP44_PATH_EXAMPLE: &str = "m/44'/218'/0'/0/0";

/// Errors that can occur while deriving Ed25519 keys from mnemonic material.
#[derive(Error, Debug)]
pub enum EddsaDerivationError {
    /// The BIP-39 mnemonic phrase could not be parsed.
    #[error("invalid mnemonic: {0}")]
    InvalidMnemonic(#[source] bip39::Error),

    /// The textual BIP-44 path does not match the expected Gen CLI format.
    #[error(
        "BIP-44 derivation path must have 6 segments in the form m/purpose'/coin_type'/account'/change/address_index (for example: {DEFAULT_BIP44_PATH_EXAMPLE})"
    )]
    InvalidDerivationPathFormat,

    /// The textual BIP-44 path uses a purpose other than `44'`.
    #[error("BIP-44 derivation path purpose must be 44'")]
    InvalidDerivationPathPurpose,

    /// A hardened component is missing its trailing `'` marker.
    #[error("{component} must end with a hardening marker (')")]
    MissingDerivationPathHardeningMarker { component: &'static str },

    /// An unhardened component incorrectly ends with a trailing `'` marker.
    #[error("{component} must not end with a hardening marker (')")]
    UnexpectedDerivationPathHardeningMarker { component: &'static str },

    /// A path component could not be parsed as a non-negative integer.
    #[error("{component} must be an unsigned integer in the BIP-44 derivation path")]
    InvalidDerivationPathInteger { component: &'static str },

    /// A BIP-44 path segment already has the hardened bit (`1 << 31`) set.
    #[error("invalid {component}: {value} already has the hardened bit set")]
    InvalidDerivationPathComponent { component: &'static str, value: u32 },

    /// The raw bytes produced by SLIP-0010 derivation were rejected by the
    /// Ed25519 private-key constructor.
    #[error("derived private key bytes were rejected: {0}")]
    InvalidDerivedKey(#[source] super::EddsaError),
}

/// `defmt::Format` is gated behind the same optional `defmt` feature as
/// [`super::EddsaError`] (kept off the no_std / smart-contract paths
/// through gen-framework). `bip39::Error` is external open-Display, so
/// it goes through `defmt::Display2Format`; [`super::EddsaError`] is
/// formatted directly via its own gated impl.
#[cfg(feature = "defmt")]
impl defmt::Format for EddsaDerivationError {
    fn format(&self, f: defmt::Formatter<'_>) {
        match self {
            Self::InvalidMnemonic(e) => {
                defmt::write!(f, "invalid mnemonic: {}", defmt::Display2Format(e))
            }
            Self::InvalidDerivationPathFormat => defmt::write!(
                f,
                "BIP-44 derivation path must have 6 segments in the form m/purpose'/coin_type'/account'/change/address_index (for example: {})",
                DEFAULT_BIP44_PATH_EXAMPLE,
            ),
            Self::InvalidDerivationPathPurpose => {
                defmt::write!(f, "BIP-44 derivation path purpose must be 44'")
            }
            Self::MissingDerivationPathHardeningMarker { component } => {
                defmt::write!(f, "{} must end with a hardening marker (')", component)
            }
            Self::UnexpectedDerivationPathHardeningMarker { component } => {
                defmt::write!(f, "{} must not end with a hardening marker (')", component)
            }
            Self::InvalidDerivationPathInteger { component } => defmt::write!(
                f,
                "{} must be an unsigned integer in the BIP-44 derivation path",
                component
            ),
            Self::InvalidDerivationPathComponent { component, value } => defmt::write!(
                f,
                "invalid {}: {} already has the hardened bit set",
                component,
                value
            ),
            Self::InvalidDerivedKey(e) => {
                defmt::write!(f, "derived private key bytes were rejected: {}", e)
            }
        }
    }
}

/// BIP-44 purpose. Gen only supports the canonical `44'` purpose.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Bip44Purpose;

impl Bip44Purpose {
    pub const BIP44: Self = Self;

    pub const fn get(self) -> u32 {
        BIP44_PURPOSE_VALUE
    }
}

macro_rules! bip44_segment_type {
    ($name:ident, $component:literal) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub struct $name(u32);

        impl $name {
            pub const ZERO: Self = Self(0);

            pub fn new(value: u32) -> Result<Self, EddsaDerivationError> {
                if value & HARDENED_BIT != 0 {
                    return Err(EddsaDerivationError::InvalidDerivationPathComponent {
                        component: $component,
                        value,
                    });
                }
                Ok(Self(value))
            }

            pub const fn get(self) -> u32 {
                self.0
            }
        }

        impl TryFrom<u32> for $name {
            type Error = EddsaDerivationError;

            fn try_from(value: u32) -> Result<Self, Self::Error> {
                Self::new(value)
            }
        }
    };
}

bip44_segment_type!(Bip44CoinType, "coin type");
bip44_segment_type!(Bip44Account, "account");
bip44_segment_type!(Bip44Change, "change");
bip44_segment_type!(Bip44AddressIndex, "address index");

impl Bip44CoinType {
    pub const GEN: Self = Self(GEN_COIN_TYPE_VALUE);
}

impl Bip44Change {
    pub const EXTERNAL: Self = Self(0);
    pub const INTERNAL: Self = Self(1);
}

/// A validated BIP-44 derivation path: `m / 44' / coin_type' / account' / change / address_index`.
///
/// The purpose is fixed to `44` and each remaining segment is wrapped in a
/// dedicated newtype so argument mixups become type errors instead of latent bugs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Bip44Path {
    coin_type: Bip44CoinType,
    account: Bip44Account,
    change: Bip44Change,
    address_index: Bip44AddressIndex,
}

impl Bip44Path {
    pub const fn new(
        coin_type: Bip44CoinType,
        account: Bip44Account,
        change: Bip44Change,
        address_index: Bip44AddressIndex,
    ) -> Self {
        Self {
            coin_type,
            account,
            change,
            address_index,
        }
    }

    /// Returns the BIP-44 purpose field (`44`).
    pub const fn purpose(&self) -> Bip44Purpose {
        Bip44Purpose::BIP44
    }

    /// Returns the coin-type field for Gen.
    pub const fn coin_type(&self) -> Bip44CoinType {
        self.coin_type
    }

    /// Returns the account index.
    pub const fn account(&self) -> Bip44Account {
        self.account
    }

    /// Returns the change index.
    pub const fn change(&self) -> Bip44Change {
        self.change
    }

    /// Returns the address index.
    pub const fn address_index(&self) -> Bip44AddressIndex {
        self.address_index
    }

    /// Returns the raw path segments expected by the SLIP-0010 Ed25519 derivation layer.
    pub fn segments(&self) -> [u32; 5] {
        [
            self.purpose().get(),
            self.coin_type.get(),
            self.account.get(),
            self.change.get(),
            self.address_index.get(),
        ]
    }
}

impl Display for Bip44Path {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "m/{}'/{}'/{}'/{}/{}",
            self.purpose().get(),
            self.coin_type.get(),
            self.account.get(),
            self.change.get(),
            self.address_index.get()
        )
    }
}

impl FromStr for Bip44Path {
    type Err = EddsaDerivationError;

    /// Parses a textual Gen BIP-44 derivation path into a validated [`Bip44Path`].
    ///
    /// The input must be a slash-delimited path in the form
    /// `m/44'/coin_type'/account'/change/address_index`, where:
    /// - `purpose`, `coin_type`, and `account` are hardened segments ending in `'`
    /// - `change` and `address_index` are unhardened unsigned integers
    ///
    /// Leading and trailing whitespace is ignored before parsing.
    ///
    /// On success, returns a [`Bip44Path`] with typed components that can be passed
    /// directly into the Ed25519 derivation flow. On failure, returns an
    /// [`EddsaDerivationError`] describing whether the format, purpose, hardening,
    /// or integer parsing was invalid.
    fn from_str(path: &str) -> Result<Self, Self::Err> {
        let normalized_path = path.trim();
        let segments = normalized_path.split('/').collect::<Vec<_>>();
        if segments.len() != BIP44_PATH_SEGMENT_COUNT || segments.first().copied() != Some("m") {
            return Err(EddsaDerivationError::InvalidDerivationPathFormat);
        }

        let purpose = parse_hardened_segment(segments[1], "purpose")?;
        if purpose != BIP44_PURPOSE_VALUE {
            return Err(EddsaDerivationError::InvalidDerivationPathPurpose);
        }

        let coin_type = Bip44CoinType::new(parse_hardened_segment(segments[2], "coin type")?)?;
        let account = Bip44Account::new(parse_hardened_segment(segments[3], "account")?)?;
        let change = Bip44Change::new(parse_unhardened_segment(segments[4], "change")?)?;
        let address_index =
            Bip44AddressIndex::new(parse_unhardened_segment(segments[5], "address index")?)?;

        Ok(Self::new(coin_type, account, change, address_index))
    }
}

fn parse_hardened_segment(
    segment: &str,
    component: &'static str,
) -> Result<u32, EddsaDerivationError> {
    let Some(value) = segment.strip_suffix('\'') else {
        return Err(EddsaDerivationError::MissingDerivationPathHardeningMarker { component });
    };

    value
        .parse::<u32>()
        .map_err(|_| EddsaDerivationError::InvalidDerivationPathInteger { component })
}

fn parse_unhardened_segment(
    segment: &str,
    component: &'static str,
) -> Result<u32, EddsaDerivationError> {
    if segment.ends_with('\'') {
        return Err(EddsaDerivationError::UnexpectedDerivationPathHardeningMarker { component });
    }

    segment
        .parse::<u32>()
        .map_err(|_| EddsaDerivationError::InvalidDerivationPathInteger { component })
}

/// Default BIP-44 derivation path for Gen Ed25519 keys.
pub const DEFAULT_BIP44_DERIVATION_PATH: Bip44Path = Bip44Path::new(
    Bip44CoinType::GEN,
    Bip44Account::ZERO,
    Bip44Change::EXTERNAL,
    Bip44AddressIndex::ZERO,
);

#[cfg(test)]
mod tests {
    use googletest::prelude::*;
    use rstest::rstest;

    use super::*;
    use crate::eddsa::EddsaPrivateKey;

    fn derive_slip10(seed: &[u8], path: &[u32]) -> EddsaPrivateKey {
        let key_bytes = slip10_ed25519::derive_ed25519_private_key(seed, path);
        EddsaPrivateKey::from_bytes(&key_bytes).expect("slip10 produced valid key bytes")
    }

    #[rstest]
    #[case(
        "000102030405060708090a0b0c0d0e0f",
        vec![],
        "2b4be7f19ee27bbf30c667b642d5f4aa69fd169872f8fc3059c08ebae2eb19e7"
    )]
    #[case(
        "000102030405060708090a0b0c0d0e0f",
        vec![0],
        "68e0fe46dfb67e368c75379acec591dad19df3cde26e63b93a8e704f1dade7a3"
    )]
    #[case(
        "000102030405060708090a0b0c0d0e0f",
        vec![0, 1],
        "b1d0bad404bf35da785a64ca1ac54b2617211d2777696fbffaf208f746ae84f2"
    )]
    #[case(
        "000102030405060708090a0b0c0d0e0f",
        vec![0, 1, 2],
        "92a5b23c0b8a99e37d07df3fb9966917f5d06e02ddbd909c7e184371463e9fc9"
    )]
    #[case(
        "000102030405060708090a0b0c0d0e0f",
        vec![0, 1, 2, 2],
        "30d1dc7e5fc04c31219ab25a27ae00b50f6fd66622f6e9c913253d6511d1e662"
    )]
    #[case(
        "000102030405060708090a0b0c0d0e0f",
        vec![0, 1, 2, 2, 1_000_000_000],
        "8f94d394a8e8fd6b1bc2f3f49f5c47e385281d5c17e65324b0f62483e37e8793"
    )]
    #[case(
        "fffcf9f6f3f0edeae7e4e1dedbd8d5d2cfccc9c6c3c0bdbab7b4b1aeaba8a5a29f9c999693908d8a8784817e7b7875726f6c696663605d5a5754514e4b484542",
        vec![],
        "171cb88b1b3c1db25add599712e36245d75bc65a1a5c9e18d76f9f2b1eab4012"
    )]
    #[case(
        "fffcf9f6f3f0edeae7e4e1dedbd8d5d2cfccc9c6c3c0bdbab7b4b1aeaba8a5a29f9c999693908d8a8784817e7b7875726f6c696663605d5a5754514e4b484542",
        vec![0],
        "1559eb2bbec5790b0c65d8693e4d0875b1747f4970ae8b650486ed7470845635"
    )]
    #[case(
        "fffcf9f6f3f0edeae7e4e1dedbd8d5d2cfccc9c6c3c0bdbab7b4b1aeaba8a5a29f9c999693908d8a8784817e7b7875726f6c696663605d5a5754514e4b484542",
        vec![0, 2_147_483_647],
        "ea4f5bfe8694d8bb74b7b59404632fd5968b774ed545e810de9c32a4fb4192f4"
    )]
    #[case(
        "fffcf9f6f3f0edeae7e4e1dedbd8d5d2cfccc9c6c3c0bdbab7b4b1aeaba8a5a29f9c999693908d8a8784817e7b7875726f6c696663605d5a5754514e4b484542",
        vec![0, 2_147_483_647, 1],
        "3757c7577170179c7868353ada796c839135b3d30554bbb74a4b1e4a5a58505c"
    )]
    #[case(
        "fffcf9f6f3f0edeae7e4e1dedbd8d5d2cfccc9c6c3c0bdbab7b4b1aeaba8a5a29f9c999693908d8a8784817e7b7875726f6c696663605d5a5754514e4b484542",
        vec![0, 2_147_483_647, 1, 2_147_483_646],
        "5837736c89570de861ebc173b1086da4f505d4adb387c6a1b1342d5e4ac9ec72"
    )]
    #[case(
        "fffcf9f6f3f0edeae7e4e1dedbd8d5d2cfccc9c6c3c0bdbab7b4b1aeaba8a5a29f9c999693908d8a8784817e7b7875726f6c696663605d5a5754514e4b484542",
        vec![0, 2_147_483_647, 1, 2_147_483_646, 2],
        "551d333177df541ad876a60ea71f00447931c0a9da16f227c11ea080d7391b8d"
    )]
    fn slip10_test_vectors(
        #[case] seed_hex: &str,
        #[case] path: Vec<u32>,
        #[case] expected_private_key_hex: &str,
    ) {
        let seed = hex::decode(seed_hex).expect("valid hex");
        let key = derive_slip10(&seed, &path);

        assert_eq!(hex::encode(key.to_bytes()), expected_private_key_hex);
    }

    fn new_coin_type(value: u32) -> std::result::Result<(), EddsaDerivationError> {
        Bip44CoinType::new(value).map(|_| ())
    }

    fn new_account(value: u32) -> std::result::Result<(), EddsaDerivationError> {
        Bip44Account::new(value).map(|_| ())
    }

    fn new_change(value: u32) -> std::result::Result<(), EddsaDerivationError> {
        Bip44Change::new(value).map(|_| ())
    }

    fn new_address_index(value: u32) -> std::result::Result<(), EddsaDerivationError> {
        Bip44AddressIndex::new(value).map(|_| ())
    }

    #[rstest]
    #[case("coin type", new_coin_type)]
    #[case("account", new_account)]
    #[case("change", new_change)]
    #[case("address index", new_address_index)]
    fn bip44_components_reject_pre_hardened_values(
        #[case] component: &'static str,
        #[case] constructor: fn(u32) -> std::result::Result<(), EddsaDerivationError>,
    ) {
        let result = constructor(HARDENED_BIT);

        assert_that!(
            result,
            err(pat!(EddsaDerivationError::InvalidDerivationPathComponent {
                component: eq(&component),
                value: eq(&HARDENED_BIT),
            }))
        );
    }

    #[test]
    fn bip44_path_getters_return_typed_components() {
        let path = Bip44Path::new(
            Bip44CoinType::GEN,
            Bip44Account::new(1).expect("valid account"),
            Bip44Change::new(2).expect("valid change"),
            Bip44AddressIndex::new(3).expect("valid address index"),
        );

        assert_eq!(path.purpose(), Bip44Purpose::BIP44);
        assert_eq!(path.coin_type(), Bip44CoinType::GEN);
        assert_eq!(path.account(), Bip44Account::new(1).expect("valid account"));
        assert_eq!(path.change(), Bip44Change::new(2).expect("valid change"));
        assert_eq!(
            path.address_index(),
            Bip44AddressIndex::new(3).expect("valid address index")
        );
        assert_eq!(path.segments(), [44, Bip44CoinType::GEN.get(), 1, 2, 3]);
        assert_eq!(
            path.to_string(),
            format!("m/44'/{}'/1'/2/3", Bip44CoinType::GEN.get())
        );
    }

    #[test]
    fn default_bip44_derivation_path_matches_expected_segments() {
        assert_eq!(
            DEFAULT_BIP44_DERIVATION_PATH.segments(),
            [44, Bip44CoinType::GEN.get(), 0, 0, 0]
        );
        assert_eq!(
            DEFAULT_BIP44_DERIVATION_PATH.to_string(),
            format!("m/44'/{}'/0'/0/0", Bip44CoinType::GEN.get())
        );
    }

    #[test]
    fn bip44_path_parses_valid_string_representation() {
        let path = format!("m/44'/{}'/1'/0/7", Bip44CoinType::GEN.get())
            .parse::<Bip44Path>()
            .expect("valid path");

        assert_eq!(path.coin_type(), Bip44CoinType::GEN);
        assert_eq!(path.account(), Bip44Account::new(1).expect("valid account"));
        assert_eq!(path.change(), Bip44Change::EXTERNAL);
        assert_eq!(
            path.address_index(),
            Bip44AddressIndex::new(7).expect("valid address index")
        );
    }

    #[test]
    fn bip44_path_rejects_invalid_format() {
        assert_that!(
            "44'/218'/0'/0/0".parse::<Bip44Path>(),
            err(pat!(EddsaDerivationError::InvalidDerivationPathFormat))
        );
    }

    #[test]
    fn bip44_path_rejects_non_bip44_purpose() {
        assert_that!(
            "m/45'/218'/0'/0/0".parse::<Bip44Path>(),
            err(pat!(EddsaDerivationError::InvalidDerivationPathPurpose))
        );
    }

    #[test]
    fn bip44_path_rejects_hardened_change_segment() {
        assert_that!(
            "m/44'/218'/0'/0'/7".parse::<Bip44Path>(),
            err(pat!(
                EddsaDerivationError::UnexpectedDerivationPathHardeningMarker {
                    component: eq(&"change"),
                }
            ))
        );
    }
}
