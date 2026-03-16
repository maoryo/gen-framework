use tiny_keccak::Hasher;
use vm_primitives::H256;

/// Computes the Keccak-256 (SHA-3 variant) hash of the input byte slice.
///
/// This function returns a 32-byte (`H256`) hash of the input, using the
/// Keccak-256 hashing algorithm — the version used by Ethereum for
/// address generation, transaction signing, and other cryptographic purposes.
///
/// # Arguments
/// * `input` - A byte slice (`&[u8]`) containing the data to be hashed.
///
/// # Returns
/// A `H256` hash (32 bytes) representing the Keccak-256 digest of the input.
///
/// # See Also
/// - [Keccak on Wikipedia](https://en.wikipedia.org/wiki/SHA-3#Keccak)
/// - [Ethereum Yellow Paper, Appendix B](https://ethereum.github.io/yellowpaper/paper.pdf)
///
/// # Note
///
/// Do **not** confuse Keccak-256 with SHA3-256 — they differ in padding,
/// and using the wrong variant can lead to incompatibility with Ethereum
/// or other Keccak-based systems.
pub fn keccak256(input: &[u8]) -> H256 {
    let mut keccak = tiny_keccak::Keccak::v256();
    let mut output = H256::zero();
    keccak.update(input);
    keccak.finalize(output.as_mut());
    output
}

#[cfg(test)]
mod tests {

    use super::*;

    #[test]
    fn test_keccak256() {
        let message = b"test message for keccak 256 hashing";
        assert_eq!(
            keccak256(message),
            H256::from_slice(
                &hex::decode("e01d3eae118dacd7128dccbea104803ab77be68b403bcab3f2d8687717786417")
                    .unwrap()
            )
        );
    }
}
