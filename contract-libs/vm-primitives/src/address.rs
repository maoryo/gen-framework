//! Bech32m encoding and decoding for address-like strings.
//!
//! Intended for use anywhere in the system that needs human-readable,
//! checksummed encoding of bytes with a configurable HRP (human-readable prefix).

#[cfg(not(feature = "std"))]
extern crate alloc;

#[cfg(not(feature = "std"))]
use alloc::{string::String, vec::Vec};

use bech32::{
    primitives::decode::CheckedHrpstring,
    {Bech32m, Hrp, encode},
};
use thiserror::Error;

/// Error when encoding or decoding bech32m.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum Bech32AddressError {
    /// Invalid HRP or invalid bech32m string (e.g. bad checksum, wrong variant).
    #[error("Invalid bech32m: invalid HRP or encoding")]
    InvalidFormat,
    /// Decoded string has a different HRP than expected.
    #[error("HRP mismatch: expected different human-readable prefix")]
    HrpMismatch,
}

/// Encodes bytes as a bech32m string with the given HRP.
///
/// # Arguments
///
/// * `hrp` - Human-readable prefix (e.g. `"grd@"`).
/// * `bytes` - Payload bytes to encode.
///
/// # Errors
///
/// Returns `Bech32AddressError::InvalidFormat` if `hrp` is invalid or encoding fails.
pub fn encode_bech32m(hrp: &str, bytes: &[u8]) -> Result<String, Bech32AddressError> {
    let parsed_hrp = Hrp::parse(hrp).map_err(|_| Bech32AddressError::InvalidFormat)?;
    encode::<Bech32m>(parsed_hrp, bytes).map_err(|_| Bech32AddressError::InvalidFormat)
}

/// Decodes a bech32m string to bytes, validating that the HRP matches.
///
/// # Arguments
///
/// * `hrp` - Expected human-readable prefix (e.g. `"grd@"`).
/// * `s` - Bech32m string to decode.
///
/// # Errors
///
/// Returns `Bech32AddressError::InvalidFormat` if the string is not valid bech32m.
/// Returns `Bech32AddressError::HrpMismatch` if the decoded HRP does not match `hrp`.
pub fn decode_bech32m(hrp: &str, s: &str) -> Result<Vec<u8>, Bech32AddressError> {
    let expected_hrp = Hrp::parse(hrp).map_err(|_| Bech32AddressError::InvalidFormat)?;
    let p = CheckedHrpstring::new::<Bech32m>(s).map_err(|_| Bech32AddressError::InvalidFormat)?;
    if p.hrp() != expected_hrp {
        return Err(Bech32AddressError::HrpMismatch);
    }
    Ok(p.byte_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_decode_roundtrip_with_custom_hrp() {
        let hrp = "custom";
        let bytes: &[u8] = &[0xde, 0xad, 0xbe, 0xef];
        let encoded = encode_bech32m(hrp, bytes).expect("encode");
        let decoded = decode_bech32m(hrp, &encoded).expect("decode");
        assert_eq!(decoded, bytes);
    }

    #[test]
    fn decode_rejects_wrong_hrp() {
        let encoded = encode_bech32m("grd@", &[1, 2, 3]).expect("encode");
        let result = decode_bech32m("other", &encoded);
        assert!(matches!(result, Err(Bech32AddressError::HrpMismatch)));
    }

    #[test]
    fn decode_rejects_invalid_bech32m() {
        let result = decode_bech32m("grd@", "grd@1invalidchecksum");
        assert!(matches!(result, Err(Bech32AddressError::InvalidFormat)));
    }
}
