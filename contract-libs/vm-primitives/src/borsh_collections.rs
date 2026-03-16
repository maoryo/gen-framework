//! Borsh-serializable hash collections with deterministic encoding.
//!
//! # Why This Module Exists
//!
//! This module provides custom wrapper types for hash collections because of a fundamental
//! incompatibility between Borsh's feature flags and our requirement to support both `std`
//! and `no_std` environments simultaneously.
//!
//! ## The Problem: Borsh Feature Conflicts
//!
//! Borsh provides two relevant features:
//! - `borsh/std` - Enables standard library support (required for `std` builds)
//! - `borsh/hashbrown` - Enables `BorshSerialize`/`BorshDeserialize` for `hashbrown::HashMap`
//!
//! **These features are mutually exclusive.** When `borsh/std` is enabled, enabling
//! `borsh/hashbrown` causes a `compile_error!` because Borsh's hashbrown support conflicts
//! with its std HashMap support (they use the same internal serialization logic).
//!
//! ## Our Requirements
//!
//! Smart contracts run in a `no_std` environment (RISC-V), but our tooling, tests, and
//! client SDK run in `std`. We need collections that:
//!
//! 1. Work in both `std` and `no_std` environments
//! 2. Support Borsh serialization for blockchain state persistence
//! 3. Have **deterministic serialization** (same content = same bytes, regardless of
//!    insertion order for hash-based collections)
//!
//! ## The Solution: Custom Wrappers
//!
//! We provide thin wrappers around `indexmap` and `hashbrown` collections with manual
//! `BorshSerialize`/`BorshDeserialize` implementations. This bypasses the Borsh feature
//! conflict entirely while giving us full control over serialization behavior.
//!
//! ## Deterministic Serialization
//!
//! Standard hash collections iterate in arbitrary order (based on hash values), which
//! means serializing the same logical content can produce different bytes. This is
//! unacceptable for blockchain state where byte-level equality matters for consensus.
//!
//! # Available Collections
//!
//! - [`IndexMap`] / [`IndexSet`] - Wrappers around `indexmap` collections with O(n) deterministic
//!   serialization in insertion order. **Recommended for most use cases.**
//! - [`HashMap`] / [`HashSet`] - Wrappers around `hashbrown` collections with O(n log n)
//!   deterministic serialization (sorted). Use when O(1) remove is critical.
//!
//! ## Performance Comparison
//!
//! |     Type     | Lookup | Insert | Remove | Serialization |
//! |--------------|--------|--------|--------|---------------|
//! | IndexMap     |  O(1)  |  O(1)  | O(n)*  |     O(n)      |
//! | IndexSet     |  O(1)  |  O(1)  | O(n)*  |     O(n)      |
//! | HashMap      |  O(1)  |  O(1)  | O(1)   |   O(n log n)  |
//! | HashSet      |  O(1)  |  O(1)  | O(1)   |   O(n log n)  |
//!
//! *IndexMap/IndexSet have `swap_remove()` for O(1) if order change is acceptable.
//!
//! ## Usage
//!
//! All collection methods are available via `Deref`/`DerefMut` coercion to the underlying
//! `indexmap` or `hashbrown` types. Common methods include:
//!
//! - `insert(key, value)` - Insert a key-value pair
//! - `get(key)` / `get_mut(key)` - Get a reference to a value
//! - `contains_key(key)` / `contains(value)` - Check membership
//! - `remove(key)` / `shift_remove(key)` / `swap_remove(key)` - Remove entries
//! - `len()` / `is_empty()` / `clear()` - Size operations
//! - `iter()` / `keys()` / `values()` - Iteration

#[cfg(not(feature = "std"))]
extern crate alloc;

#[cfg(not(feature = "std"))]
use alloc::vec::Vec;

use borsh::io::{Read, Write};
use borsh::{BorshDeserialize, BorshSerialize};
use core::hash::Hash;
use core::ops::{Deref, DerefMut};
use hashbrown::HashMap as InnerHashMap;
use hashbrown::HashSet as InnerHashSet;
use indexmap::IndexMap as InnerIndexMap;
use indexmap::IndexSet as InnerIndexSet;

// ============================================================================
// IndexMap - wrapper around indexmap::IndexMap with Borsh support
// ============================================================================

/// A hash map that preserves insertion order with Borsh serialization support.
///
/// This is a wrapper around [`indexmap::IndexMap`] that provides deterministic Borsh
/// serialization by serializing entries in insertion order. This is the **recommended**
/// hash map type for smart contracts due to its balance of performance and determinism.
///
/// All methods from the underlying `IndexMap` are available via `Deref`/`DerefMut` coercion.
///
/// # Performance
///
/// - **Lookup**: O(1)
/// - **Insert**: O(1)
/// - **Remove** (`shift_remove`): O(n) - preserves order
/// - **Remove** (`swap_remove`): O(1) - changes order
/// - **Serialization**: O(n) - deterministic, preserves insertion order
///
/// # Example
///
/// ```ignore
/// use vm_primitives::IndexMap;
///
/// let mut balances: IndexMap<String, u64> = IndexMap::new();
/// balances.insert("alice".into(), 1000);
/// balances.insert("bob".into(), 500);
///
/// // Iteration order matches insertion order
/// for (name, balance) in balances.iter() {
///     println!("{}: {}", name, balance);
/// }
/// ```
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
#[serde(bound(
    serialize = "InnerIndexMap<K, V, S>: serde::Serialize",
    deserialize = "InnerIndexMap<K, V, S>: serde::Deserialize<'de>"
))]
pub struct IndexMap<K, V, S = ahash::RandomState>(InnerIndexMap<K, V, S>);

impl<K, V> IndexMap<K, V, ahash::RandomState> {
    /// Creates an empty `IndexMap`.
    #[must_use]
    pub fn new() -> Self {
        Self(InnerIndexMap::with_hasher(ahash::RandomState::new()))
    }

    /// Creates an empty `IndexMap` with the specified capacity.
    #[must_use]
    pub fn with_capacity(capacity: usize) -> Self {
        Self(InnerIndexMap::with_capacity_and_hasher(
            capacity,
            ahash::RandomState::new(),
        ))
    }
}

impl<K, V, S> Deref for IndexMap<K, V, S> {
    type Target = InnerIndexMap<K, V, S>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<K, V, S> DerefMut for IndexMap<K, V, S> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl<K, V> FromIterator<(K, V)> for IndexMap<K, V, ahash::RandomState>
where
    K: Hash + Eq,
{
    fn from_iter<T: IntoIterator<Item = (K, V)>>(iter: T) -> Self {
        let mut map = InnerIndexMap::with_hasher(ahash::RandomState::new());
        for (k, v) in iter {
            map.insert(k, v);
        }
        Self(map)
    }
}

impl<K, V, S> IntoIterator for IndexMap<K, V, S> {
    type Item = (K, V);
    type IntoIter = indexmap::map::IntoIter<K, V>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a, K, V, S> IntoIterator for &'a IndexMap<K, V, S> {
    type Item = (&'a K, &'a V);
    type IntoIter = indexmap::map::Iter<'a, K, V>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<K, V, S> BorshSerialize for IndexMap<K, V, S>
where
    K: BorshSerialize,
    V: BorshSerialize,
{
    fn serialize<W: Write>(&self, writer: &mut W) -> borsh::io::Result<()> {
        let len = u32::try_from(self.0.len()).map_err(|_| {
            borsh::io::Error::new(
                borsh::io::ErrorKind::InvalidData,
                "collection length exceeds u32::MAX",
            )
        })?;
        len.serialize(writer)?;
        // Serialize in insertion order (deterministic)
        for (k, v) in &self.0 {
            k.serialize(writer)?;
            v.serialize(writer)?;
        }
        Ok(())
    }
}

impl<K, V> BorshDeserialize for IndexMap<K, V, ahash::RandomState>
where
    K: BorshDeserialize + Eq + Hash,
    V: BorshDeserialize,
{
    fn deserialize_reader<R: Read>(reader: &mut R) -> borsh::io::Result<Self> {
        let len = usize::try_from(u32::deserialize_reader(reader)?).map_err(|_| {
            borsh::io::Error::new(
                borsh::io::ErrorKind::InvalidData,
                "collection length exceeds platform usize",
            )
        })?;
        let mut map = InnerIndexMap::with_capacity_and_hasher(len, ahash::RandomState::new());
        for _ in 0..len {
            let k = K::deserialize_reader(reader)?;
            let v = V::deserialize_reader(reader)?;
            map.insert(k, v);
        }
        Ok(Self(map))
    }
}

impl<K, V, S> PartialEq for IndexMap<K, V, S>
where
    InnerIndexMap<K, V, S>: PartialEq,
{
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl<K, V, S> Eq for IndexMap<K, V, S> where InnerIndexMap<K, V, S>: Eq {}

impl<K, V, S> Hash for IndexMap<K, V, S>
where
    InnerIndexMap<K, V, S>: Hash,
{
    fn hash<H: core::hash::Hasher>(&self, state: &mut H) {
        self.0.hash(state);
    }
}

// ============================================================================
// IndexSet - wrapper around indexmap::IndexSet with Borsh support
// ============================================================================

/// A hash set that preserves insertion order with Borsh serialization support.
///
/// This is a wrapper around [`indexmap::IndexSet`] that provides deterministic Borsh
/// serialization by serializing values in insertion order. This is the **recommended**
/// hash set type for smart contracts due to its balance of performance and determinism.
///
/// All methods from the underlying `IndexSet` are available via `Deref`/`DerefMut` coercion.
///
/// # Performance
///
/// - **Lookup**: O(1)
/// - **Insert**: O(1)
/// - **Remove** (`shift_remove`): O(n) - preserves order
/// - **Remove** (`swap_remove`): O(1) - changes order
/// - **Serialization**: O(n) - deterministic, preserves insertion order
///
/// # Example
///
/// ```ignore
/// use vm_primitives::IndexSet;
///
/// let mut tags: IndexSet<String> = IndexSet::new();
/// tags.insert("rust".into());
/// tags.insert("blockchain".into());
///
/// // Iteration order matches insertion order
/// for tag in tags.iter() {
///     println!("{}", tag);
/// }
/// ```
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
#[serde(bound(
    serialize = "InnerIndexSet<T, S>: serde::Serialize",
    deserialize = "InnerIndexSet<T, S>: serde::Deserialize<'de>"
))]
pub struct IndexSet<T, S = ahash::RandomState>(InnerIndexSet<T, S>);

impl<T> IndexSet<T, ahash::RandomState> {
    /// Creates an empty `IndexSet`.
    #[must_use]
    pub fn new() -> Self {
        Self(InnerIndexSet::with_hasher(ahash::RandomState::new()))
    }

    /// Creates an empty `IndexSet` with the specified capacity.
    #[must_use]
    pub fn with_capacity(capacity: usize) -> Self {
        Self(InnerIndexSet::with_capacity_and_hasher(
            capacity,
            ahash::RandomState::new(),
        ))
    }
}

impl<T, S> Deref for IndexSet<T, S> {
    type Target = InnerIndexSet<T, S>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<T, S> DerefMut for IndexSet<T, S> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl<T> FromIterator<T> for IndexSet<T, ahash::RandomState>
where
    T: Hash + Eq,
{
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        let mut set = InnerIndexSet::with_hasher(ahash::RandomState::new());
        for v in iter {
            set.insert(v);
        }
        Self(set)
    }
}

impl<T, S> IntoIterator for IndexSet<T, S> {
    type Item = T;
    type IntoIter = indexmap::set::IntoIter<T>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a, T, S> IntoIterator for &'a IndexSet<T, S> {
    type Item = &'a T;
    type IntoIter = indexmap::set::Iter<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<T, S> BorshSerialize for IndexSet<T, S>
where
    T: BorshSerialize,
{
    fn serialize<W: Write>(&self, writer: &mut W) -> borsh::io::Result<()> {
        let len = u32::try_from(self.0.len()).map_err(|_| {
            borsh::io::Error::new(
                borsh::io::ErrorKind::InvalidData,
                "collection length exceeds u32::MAX",
            )
        })?;
        len.serialize(writer)?;
        // Serialize in insertion order (deterministic)
        for v in &self.0 {
            v.serialize(writer)?;
        }
        Ok(())
    }
}

impl<T> BorshDeserialize for IndexSet<T, ahash::RandomState>
where
    T: BorshDeserialize + Eq + Hash,
{
    fn deserialize_reader<R: Read>(reader: &mut R) -> borsh::io::Result<Self> {
        let len = usize::try_from(u32::deserialize_reader(reader)?).map_err(|_| {
            borsh::io::Error::new(
                borsh::io::ErrorKind::InvalidData,
                "collection length exceeds platform usize",
            )
        })?;
        let mut set = InnerIndexSet::with_capacity_and_hasher(len, ahash::RandomState::new());
        for _ in 0..len {
            let v = T::deserialize_reader(reader)?;
            set.insert(v);
        }
        Ok(Self(set))
    }
}

impl<T, S> PartialEq for IndexSet<T, S>
where
    InnerIndexSet<T, S>: PartialEq,
{
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl<T, S> Eq for IndexSet<T, S> where InnerIndexSet<T, S>: Eq {}

impl<T, S> Hash for IndexSet<T, S>
where
    InnerIndexSet<T, S>: Hash,
{
    fn hash<H: core::hash::Hasher>(&self, state: &mut H) {
        self.0.hash(state);
    }
}

// ============================================================================
// HashMap - wrapper around hashbrown::HashMap with deterministic Borsh
// ============================================================================

/// A hash map with O(1) operations and deterministic Borsh serialization.
///
/// This is a wrapper around [`hashbrown::HashMap`] that provides deterministic Borsh
/// serialization by sorting keys before serialization. Use this type when O(1) remove
/// operations are critical and you can accept O(n log n) serialization overhead.
///
/// All methods from the underlying `HashMap` are available via `Deref`/`DerefMut` coercion.
///
/// **Note:** Keys must implement `Ord` for Borsh serialization (required for sorting).
///
/// # Performance
///
/// - **Lookup**: O(1)
/// - **Insert**: O(1)
/// - **Remove**: O(1)
/// - **Serialization**: O(n log n) - sorted by key for determinism
///
/// # Example
///
/// ```ignore
/// use vm_primitives::HashMap;
///
/// let mut cache: HashMap<String, u64> = HashMap::new();
/// cache.insert("key1".into(), 42);
/// cache.insert("key2".into(), 100);
/// cache.remove("key1"); // O(1) remove
/// ```
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
#[serde(bound(
    serialize = "InnerHashMap<K, V, S>: serde::Serialize",
    deserialize = "InnerHashMap<K, V, S>: serde::Deserialize<'de>"
))]
pub struct HashMap<K, V, S = ahash::RandomState>(InnerHashMap<K, V, S>);

impl<K, V> HashMap<K, V, ahash::RandomState> {
    /// Creates an empty `HashMap`.
    #[must_use]
    pub fn new() -> Self {
        Self(InnerHashMap::with_hasher(ahash::RandomState::new()))
    }

    /// Creates an empty `HashMap` with the specified capacity.
    #[must_use]
    pub fn with_capacity(capacity: usize) -> Self {
        Self(InnerHashMap::with_capacity_and_hasher(
            capacity,
            ahash::RandomState::new(),
        ))
    }
}

impl<K, V, S> Deref for HashMap<K, V, S> {
    type Target = InnerHashMap<K, V, S>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<K, V, S> DerefMut for HashMap<K, V, S> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl<K, V> FromIterator<(K, V)> for HashMap<K, V, ahash::RandomState>
where
    K: Hash + Eq,
{
    fn from_iter<T: IntoIterator<Item = (K, V)>>(iter: T) -> Self {
        let mut map = InnerHashMap::with_hasher(ahash::RandomState::new());
        for (k, v) in iter {
            map.insert(k, v);
        }
        Self(map)
    }
}

impl<K, V, S> IntoIterator for HashMap<K, V, S> {
    type Item = (K, V);
    type IntoIter = hashbrown::hash_map::IntoIter<K, V>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a, K, V, S> IntoIterator for &'a HashMap<K, V, S> {
    type Item = (&'a K, &'a V);
    type IntoIter = hashbrown::hash_map::Iter<'a, K, V>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<K, V, S> BorshSerialize for HashMap<K, V, S>
where
    K: BorshSerialize + Ord,
    V: BorshSerialize,
{
    fn serialize<W: Write>(&self, writer: &mut W) -> borsh::io::Result<()> {
        let len = u32::try_from(self.0.len()).map_err(|_| {
            borsh::io::Error::new(
                borsh::io::ErrorKind::InvalidData,
                "collection length exceeds u32::MAX",
            )
        })?;
        len.serialize(writer)?;
        // Sort by key for deterministic serialization
        let mut sorted: Vec<_> = self.0.iter().collect();
        sorted.sort_by(|a, b| a.0.cmp(b.0));
        for (k, v) in sorted {
            k.serialize(writer)?;
            v.serialize(writer)?;
        }
        Ok(())
    }
}

impl<K, V> BorshDeserialize for HashMap<K, V, ahash::RandomState>
where
    K: BorshDeserialize + Eq + Hash,
    V: BorshDeserialize,
{
    fn deserialize_reader<R: Read>(reader: &mut R) -> borsh::io::Result<Self> {
        let len = usize::try_from(u32::deserialize_reader(reader)?).map_err(|_| {
            borsh::io::Error::new(
                borsh::io::ErrorKind::InvalidData,
                "collection length exceeds platform usize",
            )
        })?;
        let mut map = InnerHashMap::with_capacity_and_hasher(len, ahash::RandomState::new());
        for _ in 0..len {
            let k = K::deserialize_reader(reader)?;
            let v = V::deserialize_reader(reader)?;
            map.insert(k, v);
        }
        Ok(Self(map))
    }
}

impl<K, V, S> PartialEq for HashMap<K, V, S>
where
    InnerHashMap<K, V, S>: PartialEq,
{
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl<K, V, S> Eq for HashMap<K, V, S> where InnerHashMap<K, V, S>: Eq {}

impl<K, V, S> Hash for HashMap<K, V, S>
where
    InnerHashMap<K, V, S>: Hash,
{
    fn hash<H: core::hash::Hasher>(&self, state: &mut H) {
        self.0.hash(state);
    }
}

// ============================================================================
// HashSet - wrapper around hashbrown::HashSet with deterministic Borsh
// ============================================================================

/// A hash set with O(1) operations and deterministic Borsh serialization.
///
/// This is a wrapper around [`hashbrown::HashSet`] that provides deterministic Borsh
/// serialization by sorting values before serialization. Use this type when O(1) remove
/// operations are critical and you can accept O(n log n) serialization overhead.
///
/// All methods from the underlying `HashSet` are available via `Deref`/`DerefMut` coercion.
///
/// **Note:** Values must implement `Ord` for Borsh serialization (required for sorting).
///
/// # Performance
///
/// - **Lookup**: O(1)
/// - **Insert**: O(1)
/// - **Remove**: O(1)
/// - **Serialization**: O(n log n) - sorted for determinism
///
/// # Example
///
/// ```ignore
/// use vm_primitives::HashSet;
///
/// let mut seen: HashSet<String> = HashSet::new();
/// seen.insert("item1".into());
/// seen.insert("item2".into());
/// seen.remove("item1"); // O(1) remove
/// ```
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
#[serde(bound(
    serialize = "InnerHashSet<T, S>: serde::Serialize",
    deserialize = "InnerHashSet<T, S>: serde::Deserialize<'de>"
))]
pub struct HashSet<T, S = ahash::RandomState>(InnerHashSet<T, S>);

impl<T> HashSet<T, ahash::RandomState> {
    /// Creates an empty `HashSet`.
    #[must_use]
    pub fn new() -> Self {
        Self(InnerHashSet::with_hasher(ahash::RandomState::new()))
    }

    /// Creates an empty `HashSet` with the specified capacity.
    #[must_use]
    pub fn with_capacity(capacity: usize) -> Self {
        Self(InnerHashSet::with_capacity_and_hasher(
            capacity,
            ahash::RandomState::new(),
        ))
    }
}

impl<T, S> Deref for HashSet<T, S> {
    type Target = InnerHashSet<T, S>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<T, S> DerefMut for HashSet<T, S> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl<T> FromIterator<T> for HashSet<T, ahash::RandomState>
where
    T: Hash + Eq,
{
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        let mut set = InnerHashSet::with_hasher(ahash::RandomState::new());
        for v in iter {
            set.insert(v);
        }
        Self(set)
    }
}

impl<T, S> IntoIterator for HashSet<T, S> {
    type Item = T;
    type IntoIter = hashbrown::hash_set::IntoIter<T>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a, T, S> IntoIterator for &'a HashSet<T, S> {
    type Item = &'a T;
    type IntoIter = hashbrown::hash_set::Iter<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<T, S> BorshSerialize for HashSet<T, S>
where
    T: BorshSerialize + Ord,
{
    fn serialize<W: Write>(&self, writer: &mut W) -> borsh::io::Result<()> {
        let len = u32::try_from(self.0.len()).map_err(|_| {
            borsh::io::Error::new(
                borsh::io::ErrorKind::InvalidData,
                "collection length exceeds u32::MAX",
            )
        })?;
        len.serialize(writer)?;
        // Sort for deterministic serialization
        let mut sorted: Vec<_> = self.0.iter().collect();
        sorted.sort();
        for v in sorted {
            v.serialize(writer)?;
        }
        Ok(())
    }
}

impl<T> BorshDeserialize for HashSet<T, ahash::RandomState>
where
    T: BorshDeserialize + Eq + Hash,
{
    fn deserialize_reader<R: Read>(reader: &mut R) -> borsh::io::Result<Self> {
        let len = usize::try_from(u32::deserialize_reader(reader)?).map_err(|_| {
            borsh::io::Error::new(
                borsh::io::ErrorKind::InvalidData,
                "collection length exceeds platform usize",
            )
        })?;
        let mut set = InnerHashSet::with_capacity_and_hasher(len, ahash::RandomState::new());
        for _ in 0..len {
            let v = T::deserialize_reader(reader)?;
            set.insert(v);
        }
        Ok(Self(set))
    }
}

impl<T, S> PartialEq for HashSet<T, S>
where
    InnerHashSet<T, S>: PartialEq,
{
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl<T, S> Eq for HashSet<T, S> where InnerHashSet<T, S>: Eq {}

impl<T, S> Hash for HashSet<T, S>
where
    InnerHashSet<T, S>: Hash,
{
    fn hash<H: core::hash::Hasher>(&self, state: &mut H) {
        self.0.hash(state);
    }
}

// ============================================================================
// Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(not(feature = "std"))]
    use alloc::{
        string::{String, ToString},
        vec,
    };

    #[test]
    fn borsh_hash_map_deterministic_serialization() {
        // Insert in different orders, should serialize the same
        let mut map1 = HashMap::new();
        map1.insert("a".to_string(), 1u64);
        map1.insert("b".to_string(), 2u64);
        map1.insert("c".to_string(), 3u64);

        let mut map2 = HashMap::new();
        map2.insert("c".to_string(), 3u64);
        map2.insert("a".to_string(), 1u64);
        map2.insert("b".to_string(), 2u64);

        let bytes1 = borsh::to_vec(&map1).expect("serialization should succeed");
        let bytes2 = borsh::to_vec(&map2).expect("serialization should succeed");

        assert_eq!(
            bytes1, bytes2,
            "maps with same content should serialize identically"
        );
    }

    #[test]
    fn borsh_hash_map_roundtrip() {
        let mut map = HashMap::new();
        map.insert("key1".to_string(), 100u64);
        map.insert("key2".to_string(), 200u64);

        let bytes = borsh::to_vec(&map).expect("serialization should succeed");
        let deserialized: HashMap<String, u64> =
            borsh::from_slice(&bytes).expect("deserialization should succeed");

        assert_eq!(deserialized.len(), 2);
        assert_eq!(deserialized.get("key1"), Some(&100));
        assert_eq!(deserialized.get("key2"), Some(&200));
    }

    #[test]
    fn borsh_hash_set_deterministic_serialization() {
        let mut set1 = HashSet::new();
        set1.insert("a".to_string());
        set1.insert("b".to_string());
        set1.insert("c".to_string());

        let mut set2 = HashSet::new();
        set2.insert("c".to_string());
        set2.insert("a".to_string());
        set2.insert("b".to_string());

        let bytes1 = borsh::to_vec(&set1).expect("serialization should succeed");
        let bytes2 = borsh::to_vec(&set2).expect("serialization should succeed");

        assert_eq!(
            bytes1, bytes2,
            "sets with same content should serialize identically"
        );
    }

    #[test]
    fn borsh_hash_set_roundtrip() {
        let mut set = HashSet::new();
        set.insert("value1".to_string());
        set.insert("value2".to_string());

        let bytes = borsh::to_vec(&set).expect("serialization should succeed");
        let deserialized: HashSet<String> =
            borsh::from_slice(&bytes).expect("deserialization should succeed");

        assert_eq!(deserialized.len(), 2);
        assert!(deserialized.contains("value1"));
        assert!(deserialized.contains("value2"));
    }

    #[test]
    fn index_map_roundtrip() {
        let mut map = IndexMap::new();
        map.insert("c".to_string(), 3u64);
        map.insert("a".to_string(), 1u64);
        map.insert("b".to_string(), 2u64);

        let bytes = borsh::to_vec(&map).expect("serialization should succeed");
        let deserialized: IndexMap<String, u64> =
            borsh::from_slice(&bytes).expect("deserialization should succeed");

        assert_eq!(deserialized.len(), 3);
        // Verify order is preserved (insertion order: c, a, b)
        let keys: Vec<_> = deserialized.keys().collect();
        assert_eq!(keys, vec!["c", "a", "b"]);
    }

    #[test]
    fn index_map_preserves_insertion_order() {
        let mut map1 = IndexMap::new();
        map1.insert("c".to_string(), 3u64);
        map1.insert("a".to_string(), 1u64);
        map1.insert("b".to_string(), 2u64);

        let mut map2 = IndexMap::new();
        map2.insert("a".to_string(), 1u64);
        map2.insert("b".to_string(), 2u64);
        map2.insert("c".to_string(), 3u64);

        let bytes1 = borsh::to_vec(&map1).expect("serialization should succeed");
        let bytes2 = borsh::to_vec(&map2).expect("serialization should succeed");

        // Different insertion order = different serialization
        assert_ne!(
            bytes1, bytes2,
            "maps with different insertion order should serialize differently"
        );
    }

    #[test]
    fn index_set_roundtrip() {
        let mut set = IndexSet::new();
        set.insert("c".to_string());
        set.insert("a".to_string());
        set.insert("b".to_string());

        let bytes = borsh::to_vec(&set).expect("serialization should succeed");
        let deserialized: IndexSet<String> =
            borsh::from_slice(&bytes).expect("deserialization should succeed");

        assert_eq!(deserialized.len(), 3);
        // Verify order is preserved (insertion order: c, a, b)
        let values: Vec<_> = deserialized.iter().collect();
        assert_eq!(values, vec!["c", "a", "b"]);
    }

    #[test]
    fn serde_index_map_roundtrip() {
        let mut map = IndexMap::new();
        map.insert("alice".to_string(), 100u64);
        map.insert("bob".to_string(), 200u64);

        let json = serde_json::to_string(&map).expect("serde serialization should succeed");
        let deserialized: IndexMap<String, u64> =
            serde_json::from_str(&json).expect("serde deserialization should succeed");

        assert_eq!(deserialized, map);
        let keys: Vec<_> = deserialized.keys().collect();
        assert_eq!(keys, vec!["alice", "bob"]);
    }

    #[test]
    fn serde_index_set_roundtrip() {
        let mut set = IndexSet::new();
        set.insert("x".to_string());
        set.insert("y".to_string());
        set.insert("z".to_string());

        let json = serde_json::to_string(&set).expect("serde serialization should succeed");
        let deserialized: IndexSet<String> =
            serde_json::from_str(&json).expect("serde deserialization should succeed");

        assert_eq!(deserialized, set);
        let values: Vec<_> = deserialized.iter().collect();
        assert_eq!(values, vec!["x", "y", "z"]);
    }

    #[test]
    fn serde_hash_map_roundtrip() {
        let mut map = HashMap::new();
        map.insert("key1".to_string(), 10u64);
        map.insert("key2".to_string(), 20u64);

        let json = serde_json::to_string(&map).expect("serde serialization should succeed");
        let deserialized: HashMap<String, u64> =
            serde_json::from_str(&json).expect("serde deserialization should succeed");

        assert_eq!(deserialized, map);
    }

    #[test]
    fn serde_hash_set_roundtrip() {
        let mut set = HashSet::new();
        set.insert("a".to_string());
        set.insert("b".to_string());

        let json = serde_json::to_string(&set).expect("serde serialization should succeed");
        let deserialized: HashSet<String> =
            serde_json::from_str(&json).expect("serde deserialization should succeed");

        assert_eq!(deserialized, set);
    }
}
