#![no_std]
#![cfg_attr(target_arch = "riscv32", no_main)]

//! # Collection Storage Test Contract
//!
//! This crate contains a test contract demonstrating storage operations
//! for all supported collection types: IndexMap, IndexSet, HashMap, HashSet,
//! Vec, VecDeque, and BTreeMap.
//!
//! ## Collection Recommendations
//!
//! | Collection     | Lookup   | Insert | Remove | Serialization | Use Case |
//! |----------------|----------|--------|--------|---------------|----------|
//! | IndexMap       | O(1)     | O(1)   | O(n)*  | O(n)          | Key-value storage (recommended) |
//! | IndexSet       | O(1)     | O(1)   | O(n)*  | O(n)          | Unique values (recommended) |
//! | HashMap        | O(1)     | O(1)   | O(1)   | O(n log n)    | When O(1) remove is critical |
//! | HashSet        | O(1)     | O(1)   | O(1)   | O(n log n)    | When O(1) remove is critical |
//! | BTreeMap       | O(log n) |O(log n)|O(log n)| O(n)          | Sorted key-value storage |
//! | Vec            | O(1)     | O(1)   | O(n)   | O(n)          | Ordered list |
//! | VecDeque       | O(1)     | O(1)   | O(1)** | O(n)          | Queue/deque operations |
//!
//! *IndexMap's `swap_remove()` is O(1) if order change is acceptable.
//! **VecDeque only has O(1) remove from front/back.

extern crate alloc;

use genie::contract;

/// Implementation of the collection storage protocol
///
/// Demonstrates storing and manipulating various collection types in contract storage.
#[contract]
pub mod collection_storage {
    /// Root role implementation for collection storage functionality
    pub mod root {
        use alloc::string::String;
        use genie::prelude::Storage;
        use genie::{
            BTreeMap, HashMap, HashSet, IndexMap, IndexSet, Result, Vec, VecDeque, deploy, public,
            view,
        };

        /// Root implementation struct for collection storage operations.
        /// Contains all supported collection types.
        #[derive(Default)]
        pub struct CollectionStorage {
            index_map: IndexMap<String, u64>,
            index_set: IndexSet<String>,
            borsh_hash_map: HashMap<String, u64>,
            borsh_hash_set: HashSet<String>,
            vec_data: Vec<u64>,
            vec_deque: VecDeque<u64>,
            btree_map: BTreeMap<String, u64>,
        }

        impl CollectionStorage {
            /// Deploys the collection storage system with empty collections
            #[deploy]
            pub async fn deploy() -> Result<Self> {
                Ok(Self::default())
            }

            // ========== IndexMap Methods ==========

            /// Inserts a key-value pair into the IndexMap
            #[public]
            pub fn indexmap_insert(&mut self, key: String, value: u64) -> Result<Option<u64>> {
                let previous = self.index_map.insert(key, value);
                Storage::save_self(self)?;
                Ok(previous)
            }

            /// Gets the value associated with a key from the IndexMap
            #[view]
            pub fn indexmap_get(&self, key: String) -> Result<Option<u64>> {
                Ok(self.index_map.get(&key).copied())
            }

            /// Removes a key from the IndexMap (preserves order, O(n))
            #[public]
            pub fn indexmap_remove(&mut self, key: String) -> Result<Option<u64>> {
                let removed = self.index_map.shift_remove(&key);
                Storage::save_self(self)?;
                Ok(removed)
            }

            /// Removes a key from the IndexMap using swap_remove (O(1), changes order)
            #[public]
            pub fn indexmap_swap_remove(&mut self, key: String) -> Result<Option<u64>> {
                let removed = self.index_map.swap_remove(&key);
                Storage::save_self(self)?;
                Ok(removed)
            }

            /// Returns the number of entries in the IndexMap
            #[view]
            pub fn indexmap_len(&self) -> Result<u64> {
                Ok(self.index_map.len() as u64)
            }

            /// Checks if a key exists in the IndexMap
            #[view]
            pub fn indexmap_contains_key(&self, key: String) -> Result<bool> {
                Ok(self.index_map.contains_key(&key))
            }

            // ========== IndexSet Methods ==========

            /// Inserts a value into the IndexSet
            #[public]
            pub fn indexset_insert(&mut self, value: String) -> Result<bool> {
                let inserted = self.index_set.insert(value);
                Storage::save_self(self)?;
                Ok(inserted)
            }

            /// Removes a value from the IndexSet (preserves order, O(n))
            #[public]
            pub fn indexset_remove(&mut self, value: String) -> Result<bool> {
                let removed = self.index_set.shift_remove(&value);
                Storage::save_self(self)?;
                Ok(removed)
            }

            /// Removes a value from the IndexSet using swap_remove (O(1), changes order)
            #[public]
            pub fn indexset_swap_remove(&mut self, value: String) -> Result<bool> {
                let removed = self.index_set.swap_remove(&value);
                Storage::save_self(self)?;
                Ok(removed)
            }

            /// Checks if a value exists in the IndexSet
            #[view]
            pub fn indexset_contains(&self, value: String) -> Result<bool> {
                Ok(self.index_set.contains(&value))
            }

            /// Returns the number of entries in the IndexSet
            #[view]
            pub fn indexset_len(&self) -> Result<u64> {
                Ok(self.index_set.len() as u64)
            }

            // ========== HashMap Methods ==========

            /// Inserts a key-value pair into the HashMap
            #[public]
            pub fn borsh_hashmap_insert(&mut self, key: String, value: u64) -> Result<Option<u64>> {
                let previous = self.borsh_hash_map.insert(key, value);
                Storage::save_self(self)?;
                Ok(previous)
            }

            /// Gets the value associated with a key from the HashMap
            #[view]
            pub fn borsh_hashmap_get(&self, key: String) -> Result<Option<u64>> {
                Ok(self.borsh_hash_map.get(&key).copied())
            }

            /// Removes a key from the HashMap (O(1))
            #[public]
            pub fn borsh_hashmap_remove(&mut self, key: String) -> Result<Option<u64>> {
                let removed = self.borsh_hash_map.remove(&key);
                Storage::save_self(self)?;
                Ok(removed)
            }

            /// Returns the number of entries in the HashMap
            #[view]
            pub fn borsh_hashmap_len(&self) -> Result<u64> {
                Ok(self.borsh_hash_map.len() as u64)
            }

            /// Checks if a key exists in the HashMap
            #[view]
            pub fn borsh_hashmap_contains_key(&self, key: String) -> Result<bool> {
                Ok(self.borsh_hash_map.contains_key(&key))
            }

            // ========== HashSet Methods ==========

            /// Inserts a value into the HashSet
            #[public]
            pub fn borsh_hashset_insert(&mut self, value: String) -> Result<bool> {
                let inserted = self.borsh_hash_set.insert(value);
                Storage::save_self(self)?;
                Ok(inserted)
            }

            /// Removes a value from the HashSet (O(1))
            #[public]
            pub fn borsh_hashset_remove(&mut self, value: String) -> Result<bool> {
                let removed = self.borsh_hash_set.remove(&value);
                Storage::save_self(self)?;
                Ok(removed)
            }

            /// Checks if a value exists in the HashSet
            #[view]
            pub fn borsh_hashset_contains(&self, value: String) -> Result<bool> {
                Ok(self.borsh_hash_set.contains(&value))
            }

            /// Returns the number of entries in the HashSet
            #[view]
            pub fn borsh_hashset_len(&self) -> Result<u64> {
                Ok(self.borsh_hash_set.len() as u64)
            }

            // ========== Vec Methods ==========

            /// Pushes a value onto the Vec
            #[public]
            pub fn vec_push(&mut self, value: u64) -> Result<()> {
                self.vec_data.push(value);
                Storage::save_self(self)?;
                Ok(())
            }

            /// Pops a value from the Vec
            #[public]
            pub fn vec_pop(&mut self) -> Result<Option<u64>> {
                let popped = self.vec_data.pop();
                Storage::save_self(self)?;
                Ok(popped)
            }

            /// Gets a value at an index from the Vec
            #[view]
            pub fn vec_get(&self, index: u64) -> Result<Option<u64>> {
                Ok(self.vec_data.get(index as usize).copied())
            }

            /// Returns the length of the Vec
            #[view]
            pub fn vec_len(&self) -> Result<u64> {
                Ok(self.vec_data.len() as u64)
            }

            /// Clears all values from the Vec
            #[public]
            pub fn vec_clear(&mut self) -> Result<()> {
                self.vec_data.clear();
                Storage::save_self(self)?;
                Ok(())
            }

            // ========== VecDeque Methods ==========

            /// Pushes a value to the front of the VecDeque
            #[public]
            pub fn vec_deque_push_front(&mut self, value: u64) -> Result<()> {
                self.vec_deque.push_front(value);
                Storage::save_self(self)?;
                Ok(())
            }

            /// Pushes a value to the back of the VecDeque
            #[public]
            pub fn vec_deque_push_back(&mut self, value: u64) -> Result<()> {
                self.vec_deque.push_back(value);
                Storage::save_self(self)?;
                Ok(())
            }

            /// Pops a value from the front of the VecDeque
            #[public]
            pub fn vec_deque_pop_front(&mut self) -> Result<Option<u64>> {
                let popped = self.vec_deque.pop_front();
                Storage::save_self(self)?;
                Ok(popped)
            }

            /// Pops a value from the back of the VecDeque
            #[public]
            pub fn vec_deque_pop_back(&mut self) -> Result<Option<u64>> {
                let popped = self.vec_deque.pop_back();
                Storage::save_self(self)?;
                Ok(popped)
            }

            /// Returns the length of the VecDeque
            #[view]
            pub fn vec_deque_len(&self) -> Result<u64> {
                Ok(self.vec_deque.len() as u64)
            }

            // ========== BTreeMap Methods ==========

            /// Inserts a key-value pair into the BTreeMap
            #[public]
            pub fn btreemap_insert(&mut self, key: String, value: u64) -> Result<Option<u64>> {
                let previous = self.btree_map.insert(key, value);
                Storage::save_self(self)?;
                Ok(previous)
            }

            /// Gets the value associated with a key from the BTreeMap
            #[view]
            pub fn btreemap_get(&self, key: String) -> Result<Option<u64>> {
                Ok(self.btree_map.get(&key).copied())
            }

            /// Removes a key from the BTreeMap
            #[public]
            pub fn btreemap_remove(&mut self, key: String) -> Result<Option<u64>> {
                let removed = self.btree_map.remove(&key);
                Storage::save_self(self)?;
                Ok(removed)
            }

            /// Returns the number of entries in the BTreeMap
            #[view]
            pub fn btreemap_len(&self) -> Result<u64> {
                Ok(self.btree_map.len() as u64)
            }

            /// Checks if a key exists in the BTreeMap
            #[view]
            pub fn btreemap_contains_key(&self, key: String) -> Result<bool> {
                Ok(self.btree_map.contains_key(&key))
            }

            // ========== Collection Return Methods ==========
            // These methods return entire collections to test ABI serialization

            /// Returns the entire IndexMap
            #[view]
            pub fn get_index_map(&self) -> Result<IndexMap<String, u64>> {
                Ok(self.index_map.clone())
            }

            /// Returns the entire IndexSet
            #[view]
            pub fn get_index_set(&self) -> Result<IndexSet<String>> {
                Ok(self.index_set.clone())
            }

            /// Returns the entire HashMap
            #[view]
            pub fn get_borsh_hash_map(&self) -> Result<HashMap<String, u64>> {
                Ok(self.borsh_hash_map.clone())
            }

            /// Returns the entire HashSet
            #[view]
            pub fn get_borsh_hash_set(&self) -> Result<HashSet<String>> {
                Ok(self.borsh_hash_set.clone())
            }

            /// Returns the entire VecDeque
            #[view]
            pub fn get_vec_deque(&self) -> Result<VecDeque<u64>> {
                Ok(self.vec_deque.clone())
            }

            /// Returns the entire BTreeMap
            #[view]
            pub fn get_btree_map(&self) -> Result<BTreeMap<String, u64>> {
                Ok(self.btree_map.clone())
            }

            // ========== Collection Input Methods ==========
            // These methods accept entire collections to test ABI deserialization

            /// Sets the entire IndexMap
            #[public]
            pub fn set_index_map(&mut self, map: IndexMap<String, u64>) -> Result<()> {
                self.index_map = map;
                Ok(())
            }

            /// Sets the entire IndexSet
            #[public]
            pub fn set_index_set(&mut self, set: IndexSet<String>) -> Result<()> {
                self.index_set = set;
                Ok(())
            }

            /// Sets the entire HashMap
            #[public]
            pub fn set_borsh_hash_map(&mut self, map: HashMap<String, u64>) -> Result<()> {
                self.borsh_hash_map = map;
                Ok(())
            }

            /// Sets the entire HashSet
            #[public]
            pub fn set_borsh_hash_set(&mut self, set: HashSet<String>) -> Result<()> {
                self.borsh_hash_set = set;
                Ok(())
            }

            /// Sets the entire VecDeque
            #[public]
            pub fn set_vec_deque(&mut self, deque: VecDeque<u64>) -> Result<()> {
                self.vec_deque = deque;
                Ok(())
            }

            /// Sets the entire BTreeMap
            #[public]
            pub fn set_btree_map(&mut self, map: BTreeMap<String, u64>) -> Result<()> {
                self.btree_map = map;
                Ok(())
            }
        }
    }
}
