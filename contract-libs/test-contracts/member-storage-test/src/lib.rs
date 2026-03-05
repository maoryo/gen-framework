#![no_std]

extern crate alloc;

use genie::contract;

// Types module with helper structs - separate from component modules
pub mod types;

/// Test contract to verify member storage across async yield points.
///
/// This contract tests that component struct members are properly saved and loaded
/// when execution yields (async calls, spawns) and resumes.
#[contract]
pub mod member_storage_test {
    pub mod root {
        use alloc::boxed::Box;
        use alloc::string::ToString;
        use genie::prelude::{Component, Debug};
        use genie::{
            CallbackResult, Result, deploy, error_type, installation_request, owner, private, view,
        };

        // Import types from the separate types module
        use crate::types::{MemberSnapshot, NestedData};

        /// Errors for the member storage test contract
        #[error_type]
        pub enum MemberStorageError {
            #[error("Value mismatch")]
            ValueMismatch,
            #[error("Intentional failure")]
            IntentionalFailure,
        }

        /// The main component struct with various member types to test storage.
        /// Uses lightweight types to minimize memory allocation.
        pub struct MemberStorageRoot {
            /// Numeric marker instead of String - tests storage without heap allocation
            text_marker: u32,
            /// u64 counter - tests primitive numeric storage
            counter: u64,
            /// Optional value - tests Option type storage
            optional_value: Option<u32>,
            /// Fixed-size buffer - tests array storage without heap
            byte_buffer: [u8; 4],
            /// Buffer length tracker
            buffer_len: u8,
            /// Nested struct - tests complex type storage
            nested_data: NestedData,
            /// Checkpoint counter instead of Vec<String>
            checkpoint_count: u8,
            /// Fixed-size snapshot array instead of Vec
            snapshots: [MemberSnapshot; 8],
            /// Number of snapshots captured
            snapshot_count: u8,
            /// Box member - tests Box storage
            boxed_value: Box<u64>,
        }

        impl MemberStorageRoot {
            #[deploy]
            pub async fn deploy() -> Result<Self> {
                Ok(Self {
                    text_marker: 1,
                    counter: 0,
                    optional_value: None,
                    byte_buffer: [1, 2, 3, 0],
                    buffer_len: 3,
                    nested_data: NestedData {
                        inner_counter: 100,
                        inner_flags: [true, false, true],
                    },
                    checkpoint_count: 0,
                    snapshots: [MemberSnapshot::default(); 8],
                    snapshot_count: 0,
                    boxed_value: Box::new(42),
                })
            }

            fn capture_snapshot(&mut self, checkpoint_id: u8) {
                Debug::log(checkpoint_id);
                Debug::log(self.counter);

                if (self.snapshot_count as usize) < self.snapshots.len() {
                    self.snapshots[self.snapshot_count as usize] = MemberSnapshot {
                        text_marker: self.text_marker,
                        counter: self.counter,
                        optional_value: self.optional_value,
                        buffer_len: self.buffer_len,
                        nested_data_counter: self.nested_data.inner_counter,
                        checkpoint_id,
                    };
                    self.snapshot_count = self.snapshot_count.saturating_add(1);
                }
                self.checkpoint_count = self.checkpoint_count.saturating_add(1);
            }

            fn modify_all_members(&mut self, marker: u32, increment: u64) {
                self.text_marker = marker;
                self.counter = self.counter.saturating_add(increment);
                self.optional_value = Some(u32::try_from(self.counter).unwrap_or(u32::MAX));
                if self.buffer_len < 4 {
                    self.byte_buffer[self.buffer_len as usize] = (self.counter % 256) as u8;
                    self.buffer_len = self.buffer_len.saturating_add(1);
                }
                self.nested_data.inner_counter =
                    self.nested_data.inner_counter.saturating_add(increment);
            }

            /// Target function for async calls - returns a simple marker
            #[private]
            pub fn async_target(label: u32) -> Result<u32> {
                Debug::log(label);
                Ok(label.saturating_add(100))
            }

            /// Target function for spawn calls
            #[private]
            pub fn spawn_target(&mut self, label: u32) -> Result<u32> {
                Debug::log(self.counter);

                self.capture_snapshot(10); // spawn_target_entry
                self.modify_all_members(1000, 1000);
                self.capture_snapshot(11); // spawn_target_exit

                Ok(label.saturating_add(200))
            }

            /// Callback for spawn
            #[private]
            pub fn spawn_callback(
                &mut self,
                result: CallbackResult<u32>,
                original_label: u32,
            ) -> Result<()> {
                Debug::log(self.counter);
                drop((result, original_label));

                self.capture_snapshot(20); // callback_entry
                self.modify_all_members(2000, 10000);
                self.capture_snapshot(21); // callback_exit

                Ok(())
            }

            /// Main test function that exercises all async patterns
            #[owner]
            pub async fn test_member_storage_across_yields(&mut self) -> Result<()> {
                // Checkpoint 1: Initial state after deploy
                self.capture_snapshot(1); // test_start

                // Modify before first async call
                self.modify_all_members(10, 10);
                self.capture_snapshot(2); // before_async1

                // First async call
                let me = Component::current_operation_context().to;
                let client = super::MemberStorageTestClient::new(me);
                let _result1 = client.root.remote.async_target(1).await?;

                // Checkpoint after first async
                self.capture_snapshot(3); // after_async1

                // Modify before second async call
                self.modify_all_members(20, 100);
                self.capture_snapshot(4); // before_async2

                // Second async call
                let _result2 = client.root.remote.async_target(2).await?;

                // Checkpoint after second async
                self.capture_snapshot(5); // after_async2

                // Modify before spawn
                self.modify_all_members(30, 500);
                self.capture_snapshot(6); // before_spawn

                // Spawn with callback
                client
                    .root
                    .remote
                    .spawn_target(3)
                    .spawn()
                    .on_result(client.root.callbacks.spawn_callback);

                // Final state before returning
                self.capture_snapshot(7); // test_end_before_spawn

                Ok(())
            }

            /// View function to get snapshot count
            #[view]
            pub fn get_snapshot_count(&self) -> Result<u8> {
                Ok(self.snapshot_count)
            }

            /// View function to get a specific snapshot
            #[view]
            pub fn get_snapshot(&self, index: u8) -> Result<MemberSnapshot> {
                if (index as usize) < self.snapshots.len() {
                    Ok(self.snapshots[index as usize])
                } else {
                    Ok(MemberSnapshot::default())
                }
            }

            /// View function to get current state
            #[view]
            pub fn get_current_state(&self) -> Result<MemberSnapshot> {
                Ok(MemberSnapshot {
                    text_marker: self.text_marker,
                    counter: self.counter,
                    optional_value: self.optional_value,
                    buffer_len: self.buffer_len,
                    nested_data_counter: self.nested_data.inner_counter,
                    checkpoint_id: 0,
                })
            }

            /// Simple test - just modify and return, no async
            #[owner]
            pub fn test_simple_modify(&mut self) -> Result<MemberSnapshot> {
                self.modify_all_members(99, 1);
                Ok(MemberSnapshot {
                    text_marker: self.text_marker,
                    counter: self.counter,
                    optional_value: self.optional_value,
                    buffer_len: self.buffer_len,
                    nested_data_counter: self.nested_data.inner_counter,
                    checkpoint_id: 99,
                })
            }

            /// Stores a value larger than the ecall return buffer (64 KB + 1 bytes).
            /// The write itself succeeds because storage_set args flow from user
            /// to kernel and are not subject to the return-buffer limit.
            #[owner]
            pub fn store_oversized_value(&mut self) -> Result<()> {
                let key = genie::ExecutionContext::str2key("oversized_test");
                let large_value = alloc::vec![42u8; 1024 * 64 + 1];
                genie::ExecutionContext::storage_set(&key, &large_value);
                Ok(())
            }

            /// Attempts to read the oversized value back from storage via
            /// `storage_get` ecall. Should fail because the borsh-serialized
            /// return exceeds the 64 KB return buffer.
            #[view]
            pub fn read_oversized_value() -> Result<u32> {
                let key = genie::ExecutionContext::str2key("oversized_test");
                let data = genie::ExecutionContext::storage_get(&key).map_err(|e| {
                    genie::GenieError::StorageError(alloc::format!("Storage read failed: {e:?}"))
                })?;
                Ok(data.map_or(0, |d| d.len() as u32))
            }

            /// Called when a component requests installation.
            #[installation_request]
            pub async fn installation_request(
                &mut self,
                _component_type: RootComponent,
            ) -> Result<()> {
                Ok(())
            }
        }
    }
}
