mod conversions;
mod eddsa_signer;
mod signer;

#[cfg(test)]
mod tests;

pub use eddsa_signer::{EddsaSigner, EddsaSignerOpError};
pub use gen_crypto::eddsa::{
    Bip44Account, Bip44AddressIndex, Bip44Change, Bip44CoinType, Bip44Path, Bip44Purpose,
    DEFAULT_BIP44_DERIVATION_PATH,
};
pub use gen_crypto::seed::{SEED_LENGTH_IN_BYTES, Seed};
pub use signer::{GenPublicKey, GenSigner, SignerError};
