// ============================================================================
// Step 8: Collections & Storage — IndexMap Fields and Manual Storage API
// ============================================================================
//
// WHAT'S NEW IN THIS STEP:
//   DEMO: A player scoreboard that uses two storage strategies side by side.
//   The main scores are kept in an `IndexMap` struct field (auto-persisted),
//   while detailed per-player audit logs use the manual `Storage::save_by_key`
//   / `load_by_key` API for data that is too large to load on every activation.
//
//   - `IndexMap<K, V>` as a struct field (auto-persisted, appears in ABI)
//   - Manual `Storage::save_by_key / load_by_key / delete_by_key` for dynamic data
//   - `StorageKey` — construct keys from arbitrary bytes
//   - When to use struct fields vs. manual Storage API
//
// TWO STORAGE STRATEGIES:
//
//   1. STRUCT FIELDS (preferred):
//      Fields on your component struct are automatically serialized (Borsh)
//      before/after every activation. They appear in the contract's ABI.
//      Use for your main state: balances, configs, maps, lists.
//
//   2. MANUAL STORAGE API:
//      `Storage::save_by_key(key, value)` / `Storage::load_by_key::<T>(key)`
//      Use for data that is too large to load every activation, or keyed by dynamic
//      values that don't belong in the main struct.
//
// GENIE COLLECTIONS:
//   Genie re-exports Borsh-serializable collections: IndexMap, IndexSet,
//   HashMap, HashSet, BTreeMap, Vec, VecDeque. Use them as struct fields
//   just like regular Rust types.
//
//   IndexMap is recommended for most key-value needs:
//     - O(1) lookup and insert
//     - Preserves insertion order
//     - O(1) removal with `swap_remove()` (order changes) or O(n) with `shift_remove()`
// ============================================================================

#![no_std]

extern crate alloc;
use genie::contract;

#[contract]
pub mod collections_and_storage {
    pub mod root {
        use alloc::string::String;
        use alloc::vec;
        use borsh::{BorshDeserialize, BorshSerialize};
        use genie::prelude::Storage;
        use genie::{IndexMap, Result, StorageKey, Vec, deploy, event_type, owner, public, view};

        // ---- Events ----

        #[event_type]
        pub struct ScoreUpdated {
            pub player: String,
            pub new_score: u64,
        }

        // ---- Types for manual storage ----

        // Stored per-player via manual Storage API (not in the main struct).
        // Must derive BorshSerialize/BorshDeserialize for Storage::save/load.
        #[derive(BorshSerialize, BorshDeserialize, Clone)]
        pub struct AuditEntry {
            pub points_added: u64,
            pub new_total: u64,
        }

        #[derive(BorshSerialize, BorshDeserialize, Clone, Default)]
        pub struct AuditLog {
            pub entries: Vec<AuditEntry>,
        }

        // ---- Component ----

        pub struct ScoreboardStorage {
            // IndexMap as a struct field — auto-persisted, appears in ABI.
            // Great for moderate-sized key-value data.
            scores: IndexMap<String, u64>,
            total_updates: u64,
        }

        impl ScoreboardStorage {
            #[deploy]
            pub async fn deploy() -> Result<Self> {
                Ok(Self {
                    scores: IndexMap::new(),
                    total_updates: 0,
                })
            }

            // Helper: build a StorageKey from a player name.
            // Manual storage keys are arbitrary byte slices.
            fn audit_key(player: &str) -> StorageKey {
                let mut key_bytes = vec![b'a', b'u', b'd', b'i', b't', b':'];
                key_bytes.extend_from_slice(player.as_bytes());
                StorageKey::from(key_bytes.as_slice())
            }

            #[public]
            pub fn add_score(&mut self, player: String, points: u64) -> Result<u64> {
                // Update the IndexMap (struct field — auto-saved after this method).
                let current = self.scores.get(&player).copied().unwrap_or(0);
                let new_total = current.saturating_add(points);
                self.scores.insert(player.clone(), new_total);
                self.total_updates = self.total_updates.saturating_add(1);

                // Append to the per-player audit log via manual Storage API.
                // Not loaded on every activation — only when we `load_by_key` this key.
                // You must `save_by_key` after mutating; changes are not auto-persisted.
                let mut log: AuditLog =
                    Storage::load_by_key::<AuditLog>(Self::audit_key(&player)).unwrap_or_default();
                log.entries.push(AuditEntry {
                    points_added: points,
                    new_total,
                });
                // save_by_key takes ownership of both key and value.
                Storage::save_by_key(Self::audit_key(&player), log)?;

                ScoreUpdated {
                    player,
                    new_score: new_total,
                }
                .emit();

                Ok(new_total)
            }

            #[view]
            pub fn get_score(&self, player: String) -> Result<Option<u64>> {
                Ok(self.scores.get(&player).copied())
            }

            // Read the per-player audit log from manual storage.
            #[view]
            pub fn get_audit_log(&self, player: String) -> Result<AuditLog> {
                let key = Self::audit_key(&player);
                Ok(Storage::load_by_key::<AuditLog>(key).unwrap_or_default())
            }

            #[owner]
            pub fn remove_player(&mut self, player: String) -> Result<Option<u64>> {
                // `swap_remove` is O(1) but changes the order of remaining entries.
                // Use `shift_remove` if order matters (O(n)).
                let removed_score = self.scores.swap_remove(&player);

                // Clean up the manual storage for this player.
                let key = Self::audit_key(&player);
                drop(Storage::delete_by_key::<AuditLog>(key));

                Ok(removed_score)
            }

            #[view]
            pub fn get_total_updates(&self) -> Result<u64> {
                Ok(self.total_updates)
            }

            #[view]
            pub fn get_player_count(&self) -> Result<u64> {
                Ok(self.scores.len() as u64)
            }
        }
    }
}
