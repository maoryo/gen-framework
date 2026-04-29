use rand::{TryRngCore, rngs::OsRng};
use thiserror::Error;
use zeroize::{Zeroize, Zeroizing};

/// Errors that can occur while generating a BIP-39 mnemonic phrase.
#[derive(Error, Debug)]
pub enum MnemonicGenerationError {
    #[error("unsupported mnemonic word count: {0}; expected 12 or 24")]
    UnsupportedWordCount(usize),
    #[error("failed to read OS randomness: {0}")]
    OsRandom(#[source] rand::rand_core::OsError),
    #[error("failed to build mnemonic: {0}")]
    BuildMnemonic(#[from] bip39::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MnemonicWordCount {
    Words12,
    Words24,
}

impl MnemonicWordCount {
    pub const fn into_usize(self) -> usize {
        match self {
            Self::Words12 => 12,
            Self::Words24 => 24,
        }
    }

    const fn entropy_len(self) -> usize {
        match self {
            Self::Words12 => 16,
            Self::Words24 => 32,
        }
    }
}

impl TryFrom<usize> for MnemonicWordCount {
    type Error = MnemonicGenerationError;

    fn try_from(value: usize) -> Result<Self, Self::Error> {
        match value {
            12 => Ok(Self::Words12),
            24 => Ok(Self::Words24),
            _ => Err(MnemonicGenerationError::UnsupportedWordCount(value)),
        }
    }
}

pub struct MnemonicPhrase(bip39::Mnemonic);

const _: fn() = || {
    fn assert_zeroize<T: Zeroize>() {}

    assert_zeroize::<MnemonicPhrase>();
};

impl MnemonicPhrase {
    fn new(mnemonic: bip39::Mnemonic) -> Self {
        Self(mnemonic)
    }

    pub fn with_phrase<T>(&self, use_phrase: impl FnOnce(&str) -> T) -> T {
        let phrase = Zeroizing::new(self.0.to_string());
        use_phrase(phrase.as_str())
    }

    pub fn words(&self) -> impl Iterator<Item = &'static str> + Clone + '_ {
        self.0.words()
    }

    pub fn word_count(&self) -> usize {
        self.0.word_count()
    }
}

impl std::fmt::Debug for MnemonicPhrase {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("MnemonicPhrase(<redacted>)")
    }
}

impl std::fmt::Display for MnemonicPhrase {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("<redacted mnemonic>")
    }
}

impl Zeroize for MnemonicPhrase {
    fn zeroize(&mut self) {
        self.0.zeroize();
    }
}

/// Generates a new English BIP-39 mnemonic phrase for CLI wallet creation.
pub fn generate_mnemonic_phrase(
    word_count: MnemonicWordCount,
) -> Result<MnemonicPhrase, MnemonicGenerationError> {
    let mut entropy = Zeroizing::new(vec![0u8; word_count.entropy_len()]);
    let mut rng = OsRng;
    rng.try_fill_bytes(entropy.as_mut_slice())
        .map_err(MnemonicGenerationError::OsRandom)?;
    let mnemonic = bip39::Mnemonic::from_entropy_in(bip39::Language::English, entropy.as_slice())?;
    Ok(MnemonicPhrase::new(mnemonic))
}

/// Parses an existing English BIP-39 mnemonic phrase.
pub fn parse_mnemonic_phrase(phrase: &str) -> Result<MnemonicPhrase, bip39::Error> {
    bip39::Mnemonic::parse_in_normalized(bip39::Language::English, phrase).map(MnemonicPhrase::new)
}

#[cfg(test)]
mod tests {
    use super::*;
    use googletest::prelude::*;
    use rstest::rstest;

    #[test]
    fn mnemonic_word_count_accepts_supported_values() {
        assert_eq!(
            MnemonicWordCount::try_from(12usize).expect("12 words should be supported"),
            MnemonicWordCount::Words12
        );
        assert_eq!(
            MnemonicWordCount::try_from(24usize).expect("24 words should be supported"),
            MnemonicWordCount::Words24
        );
    }

    #[test]
    fn parse_mnemonic_phrase_accepts_valid_fixture() {
        let mnemonic = parse_mnemonic_phrase(
            "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about",
        )
        .expect("fixture mnemonic should parse");

        assert_eq!(mnemonic.word_count(), 12);
    }

    #[rstest]
    #[case(15usize)]
    #[case(18usize)]
    #[case(21usize)]
    fn mnemonic_word_count_rejects_unsupported_values(#[case] unsupported_word_count: usize) {
        let result = MnemonicWordCount::try_from(unsupported_word_count);

        assert_that!(
            result,
            err(pat!(MnemonicGenerationError::UnsupportedWordCount(_)))
        );
    }

    #[rstest]
    #[case(MnemonicWordCount::Words12)]
    #[case(MnemonicWordCount::Words24)]
    fn generated_mnemonic_matches_requested_word_count(#[case] word_count: MnemonicWordCount) {
        let mnemonic =
            generate_mnemonic_phrase(word_count).expect("mnemonic generation should succeed");

        assert_eq!(mnemonic.word_count(), word_count.into_usize());
    }

    #[rstest]
    #[case(MnemonicWordCount::Words12)]
    #[case(MnemonicWordCount::Words24)]
    fn mnemonic_debug_output_is_redacted(#[case] word_count: MnemonicWordCount) {
        let mnemonic =
            generate_mnemonic_phrase(word_count).expect("mnemonic generation should succeed");
        let debug_output = format!("{mnemonic:?}");

        assert_eq!(debug_output, "MnemonicPhrase(<redacted>)");
    }

    #[rstest]
    #[case(MnemonicWordCount::Words12)]
    #[case(MnemonicWordCount::Words24)]
    fn mnemonic_display_output_is_redacted(#[case] word_count: MnemonicWordCount) {
        let mnemonic =
            generate_mnemonic_phrase(word_count).expect("mnemonic generation should succeed");
        let display_output = format!("{mnemonic}");

        assert_eq!(display_output, "<redacted mnemonic>");
    }

    #[rstest]
    #[case(MnemonicWordCount::Words12)]
    #[case(MnemonicWordCount::Words24)]
    fn generated_mnemonic_uses_english_word_list(#[case] word_count: MnemonicWordCount) {
        let mnemonic =
            generate_mnemonic_phrase(word_count).expect("mnemonic generation should succeed");
        let english_words = bip39::Language::English
            .word_list()
            .iter()
            .collect::<Vec<_>>();

        assert_that!(
            mnemonic.words().collect::<Vec<_>>(),
            subset_of(english_words)
        );
    }
}
