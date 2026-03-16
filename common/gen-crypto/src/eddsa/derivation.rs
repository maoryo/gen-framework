// TODO(SEC-63, SEC-64, SEC-65): Pending security review of cryptographic dependencies
// (bip39, hmac, slip10_ed25519) by the Security Arbitrators council.
use thiserror::Error;

const HARDENED_BIT: u32 = 1 << 31;
const BIP44_PURPOSE_VALUE: u32 = 44;
const GEN_COIN_TYPE_VALUE: u32 = 9000;

/// Errors that can occur while deriving Ed25519 keys from mnemonic material.
#[derive(Error, Debug)]
pub enum EddsaDerivationError {
    /// The BIP-39 mnemonic phrase could not be parsed.
    #[error("invalid mnemonic: {0}")]
    InvalidMnemonic(#[source] bip39::Error),

    /// A BIP-44 path segment already has the hardened bit (`1 << 31`) set.
    #[error("invalid {component}: {value} already has the hardened bit set")]
    InvalidDerivationPathComponent { component: &'static str, value: u32 },

    /// The raw bytes produced by SLIP-0010 derivation were rejected by the
    /// Ed25519 private-key constructor.
    #[error("derived private key bytes were rejected: {0}")]
    InvalidDerivedKey(#[source] super::EddsaError),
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

/// A validated BIP-44 derivation path: `m / 44' / coin_type' / account' / change' / address_index'`.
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

    /// Returns the coin-type field (for Gen, typically `9000`).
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

/// Default BIP-44 derivation path for Gen Ed25519 keys: `m/44'/9000'/0'/0'/0'`.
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
            Bip44CoinType::new(9000).expect("valid coin type"),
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
        assert_eq!(path.segments(), [44, 9000, 1, 2, 3]);
    }

    #[test]
    fn default_bip44_derivation_path_matches_expected_segments() {
        assert_eq!(
            DEFAULT_BIP44_DERIVATION_PATH.segments(),
            [44, 9000, 0, 0, 0]
        );
    }
}
