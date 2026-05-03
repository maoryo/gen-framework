use borsh::{BorshDeserialize, BorshSerialize};
use core::cmp::Ordering;
use core::fmt;
use core::str::FromStr;
use gen_contract_metadata_macros::DescribeAbi;

/// Amount in base units for fungible values across the GVM.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    Hash,
    PartialOrd,
    Ord,
    DescribeAbi,
)]
#[cfg_attr(
    feature = "std",
    derive(serde::Serialize, serde::Deserialize, schemars::JsonSchema)
)]
#[cfg_attr(feature = "std", serde(transparent))]
pub struct Amount(u128);

impl fmt::Display for Amount {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl FromStr for Amount {
    type Err = core::num::ParseIntError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        u128::from_str(s).map(Self)
    }
}

impl Amount {
    /// Creates a new amount from a raw `u128` value.
    pub const fn new(value: u128) -> Self {
        Self(value)
    }

    /// Returns `true` when this amount is exactly zero.
    pub const fn is_zero(self) -> bool {
        self.0 == 0
    }

    /// Checked addition. Returns `None` on overflow.
    pub fn checked_add(self, other: Self) -> Option<Self> {
        self.0.checked_add(other.0).map(Self)
    }

    /// Checked multiplication. Returns `None` on overflow.
    pub fn checked_mul(self, other: Self) -> Option<Self> {
        self.0.checked_mul(other.0).map(Self)
    }

    /// Checked subtraction. Returns `None` on underflow.
    pub fn checked_sub(self, other: Self) -> Option<Self> {
        self.0.checked_sub(other.0).map(Self)
    }

    /// Checked division. Returns `None` on division by zero.
    pub fn checked_div(self, other: Self) -> Option<Self> {
        self.0.checked_div(other.0).map(Self)
    }

    /// Checked remainder. Returns `None` on division by zero.
    pub fn checked_rem(self, other: Self) -> Option<Self> {
        self.0.checked_rem(other.0).map(Self)
    }
}

impl PartialOrd<u128> for Amount {
    fn partial_cmp(&self, other: &u128) -> Option<Ordering> {
        self.0.partial_cmp(other)
    }
}

impl PartialEq<u128> for Amount {
    fn eq(&self, other: &u128) -> bool {
        self.0 == *other
    }
}

impl From<u128> for Amount {
    fn from(value: u128) -> Self {
        Self(value)
    }
}

impl From<u64> for Amount {
    fn from(value: u64) -> Self {
        Self(u128::from(value))
    }
}

impl From<u32> for Amount {
    fn from(value: u32) -> Self {
        Self(u128::from(value))
    }
}

impl From<Amount> for u128 {
    fn from(value: Amount) -> Self {
        value.0
    }
}

#[cfg(test)]
mod tests {
    use super::Amount;
    use core::str::FromStr;

    #[test]
    fn amount_new_returns_wrapped_value() {
        assert_eq!(Amount::new(42), Amount::from(42u128));
    }

    #[test]
    fn amount_is_zero_returns_true_only_for_zero() {
        assert!(Amount::new(0).is_zero());
        assert!(!Amount::new(1).is_zero());
        assert!(!Amount::new(u128::MAX).is_zero());
    }

    #[test]
    fn amount_from_str_roundtrips_with_display() {
        let amount = Amount::from_str("123456789").expect("amount parsing should succeed");

        assert_eq!(amount, Amount::from(123456789u128));
        assert_eq!(amount.to_string(), "123456789");
    }

    #[test]
    fn amount_checked_add_returns_sum_and_none_on_overflow() {
        assert_eq!(
            Amount::new(4).checked_add(Amount::new(5)),
            Some(Amount::new(9))
        );
        assert_eq!(Amount::new(u128::MAX).checked_add(Amount::new(1)), None);
    }

    #[test]
    fn amount_checked_mul_returns_product_and_none_on_overflow() {
        assert_eq!(
            Amount::new(4).checked_mul(Amount::new(5)),
            Some(Amount::new(20))
        );
        assert_eq!(Amount::new(u128::MAX).checked_mul(Amount::new(2)), None);
    }

    #[test]
    fn amount_checked_sub_returns_difference_and_none_on_underflow() {
        assert_eq!(
            Amount::new(9).checked_sub(Amount::new(4)),
            Some(Amount::new(5))
        );
        assert_eq!(Amount::new(4).checked_sub(Amount::new(9)), None);
    }

    #[test]
    fn amount_checked_div_returns_quotient_and_none_on_zero() {
        assert_eq!(
            Amount::new(20).checked_div(Amount::new(5)),
            Some(Amount::new(4))
        );
        assert_eq!(Amount::new(20).checked_div(Amount::new(0)), None);
    }

    #[test]
    fn amount_checked_rem_returns_remainder_and_none_on_zero() {
        assert_eq!(
            Amount::new(22).checked_rem(Amount::new(5)),
            Some(Amount::new(2))
        );
        assert_eq!(Amount::new(22).checked_rem(Amount::new(0)), None);
    }

    #[cfg(feature = "std")]
    #[test]
    fn amount_json_uses_numeric_representation() {
        let amount = Amount::new(123456789);

        let json = serde_json::to_string(&amount).expect("json serialization should succeed");
        let decoded: Amount =
            serde_json::from_str(&json).expect("json deserialization should succeed");

        assert_eq!(json, "123456789");
        assert_eq!(decoded, amount);
    }

    #[cfg(feature = "std")]
    #[test]
    fn amount_json_schema_uses_integer_type() {
        let schema = schemars::schema_for!(Amount);
        let schema_json =
            serde_json::to_value(&schema).expect("schema serialization should succeed");

        assert_eq!(
            schema_json
                .pointer("/type")
                .and_then(serde_json::Value::as_str),
            Some("integer")
        );
    }
}
