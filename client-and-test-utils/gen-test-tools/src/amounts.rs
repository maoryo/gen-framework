//! Token amount conversion utilities.

use client_sdk::types::AmountInSubunits;

/// Converts a token amount (in whole tokens) to subunits using `decimals`.
///
/// # Arguments
///
/// * `tokens` - Amount in whole tokens
/// * `decimals` - Token decimal precision (number of decimal places)
///
/// # Panics
///
/// Panics if the decimal scaling factor or the multiplication overflows `u128`.
pub fn tokens_to_subunits(tokens: u128, decimals: u8) -> AmountInSubunits {
    let multiplier = 10u128
        .checked_pow(decimals as u32)
        .expect("decimal scaling factor should fit in u128");
    AmountInSubunits::new(
        tokens
            .checked_mul(multiplier)
            .expect("token amount should fit in subunits"),
    )
}
