use borsh::{BorshDeserialize, BorshSerialize};
use core::fmt;
use zerocopy_derive::{FromBytes, Immutable, IntoBytes, KnownLayout};

/// Error returned when entity nonce arithmetic would overflow.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EntityNonceOverflow;

impl fmt::Display for EntityNonceOverflow {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Entity nonce overflow")
    }
}

#[cfg(feature = "defmt")]
impl defmt::Format for EntityNonceOverflow {
    fn format(&self, f: defmt::Formatter<'_>) {
        defmt::write!(f, "EntityNonceOverflow")
    }
}

/// A nonce value used for replay protection in external activations.
///
/// Entity nonces prevent replay attacks by ensuring that each external activation
/// from an entity has a unique nonce value. The nonce must be greater than the
/// entity's current nonce for the activation to be considered valid.
///
/// Unlike sequence numbers which track all activations, nonces are specifically
/// used for external activations to prevent malicious replay of transactions.
#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Default,
    Copy,
    FromBytes,
    IntoBytes,
    Immutable,
    KnownLayout,
    BorshDeserialize,
    BorshSerialize,
)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[repr(transparent)]
pub struct EntityNonce(pub(crate) u128);

impl EntityNonce {
    /// Creates a new entity nonce.
    ///
    /// # Arguments
    ///
    /// * `value` - The nonce value for replay protection
    ///
    /// # Returns
    ///
    /// A new `EntityNonce` with the specified value
    ///
    /// # Examples
    ///
    /// ```
    /// # use vm_primitives::EntityNonce;
    /// let nonce = EntityNonce::new(42);
    /// ```
    pub const fn new(value: u128) -> Self {
        Self(value)
    }

    /// Returns a new nonce incremented by one.
    ///
    /// This is typically called when processing a valid external activation
    /// to update the entity's nonce and prevent replay of that activation.
    ///
    /// # Returns
    ///
    /// A `Result` containing:
    /// - `Ok(EntityNonce)` - A new nonce with value incremented by one
    /// - `Err(EntityNonceOverflow)` - If incrementing would cause overflow
    ///
    /// # Errors
    ///
    /// Returns `EntityNonceOverflow` if incrementing would cause
    /// integer overflow. This is an exceptional condition that should not occur
    /// in normal nonce generation.
    ///
    /// # Examples
    ///
    /// ```
    /// # use vm_primitives::{EntityNonce, EntityNonceOverflow};
    /// let nonce = EntityNonce::new(5);
    /// let next_nonce = nonce.increment_by_one()?;
    /// // next_nonce is now 6
    ///
    /// // Handle potential overflow
    /// let nonce2 = EntityNonce::new(42);
    /// match nonce2.increment_by_one() {
    ///     Ok(next_nonce) => println!("Next nonce: {:?}", next_nonce),
    ///     Err(e) => eprintln!("Overflow error: {:?}", e),
    /// }
    /// # Ok::<(), EntityNonceOverflow>(())
    /// ```
    pub fn increment_by_one(self) -> Result<Self, EntityNonceOverflow> {
        Ok(Self(self.0.checked_add(1).ok_or(EntityNonceOverflow)?))
    }

    /// Converts the nonce to little-endian bytes for efficient hashing.
    ///
    /// This method is useful for cryptographic operations and creating
    /// hash-based identifiers that include the nonce value. The bytes are
    /// explicitly in little-endian format as per system requirements.
    ///
    /// # Returns
    ///
    /// A 16-byte array containing the nonce in little-endian format
    ///
    /// # Examples
    ///
    /// ```
    /// # use vm_primitives::EntityNonce;
    /// let nonce = EntityNonce::new(0x123456789ABCDEF0);
    /// let bytes = nonce.to_le_bytes();
    /// // bytes contains the nonce in little-endian format
    /// ```
    pub const fn to_le_bytes(&self) -> [u8; 16] {
        self.0.to_le_bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_entity_nonce_increment() {
        let start: u128 = u128::MAX - 1;
        let seq = EntityNonce::new(start);
        let seq = seq
            .increment_by_one()
            .expect("Increment should not error out it is still a valid value.");
        assert_eq!(seq.0, u128::MAX);
        seq.increment_by_one()
            .expect_err("Expected an overflow error.");
    }

    #[test]
    fn test_entity_nonce_to_le_bytes() {
        let start: u128 = 0x0f0e0d0c0b0a09080706050403020100u128;
        let mut bytes = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 0xa, 0xb, 0xc, 0xd, 0xe, 0xf];
        assert_eq!(EntityNonce::new(start).to_le_bytes(), bytes);
        bytes.reverse();
        assert_ne!(EntityNonce::new(start).to_le_bytes(), bytes);
    }
}
