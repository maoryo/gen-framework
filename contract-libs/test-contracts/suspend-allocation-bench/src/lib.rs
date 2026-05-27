#![no_std]

extern crate alloc;

use genie::contract;

#[contract]
pub mod suspend_allocation_bench {
    use alloc::string::ToString;
    use genie::error_type;

    #[error_type]
    pub enum SuspendAllocationBenchError {
        #[error("Arithmetic overflow")]
        ArithmeticOverflow,
        #[error("Byte count conversion failed")]
        ByteCountConversionFailed,
        #[error("Data-section counter mismatch")]
        DataSectionCounterMismatch,
        #[error("Live buffer contents mismatch after resume")]
        LiveBufferContentsMismatch,
    }

    pub mod root {
        use alloc::vec;

        use genie::prelude::Component;
        use genie::{GvmComponentId, Result, deploy, installation_request, owner, public, view};
        use portable_atomic::{AtomicU32, Ordering};

        use super::SuspendAllocationBenchError;

        const HEAVY_WORK_AFTER_RESUME_STACK_COUNTER: u32 = 3;
        const HEAVY_WORK_BEFORE_AWAIT_STACK_COUNTER: u32 = 2;
        // Large transient working set used before suspend. It is intentionally dropped
        // before the actual suspend point, so it does not contribute to suspended state size.
        const LARGE_LIVE_BYTES_IN_BYTES: usize = 48 * 1024;
        // Smaller live set that remains allocated across the suspend/resume boundary.
        const SMALL_LIVE_BYTES_IN_BYTES: usize = 16 * 1024;
        // Matches the contract heap size in contract_memory_layout.x.
        const MAX_HEAP_BYTES_IN_BYTES: usize = 64 * 1024;
        const HEAVY_WORK_TOUCH_PASSES: u32 = 4;
        // Temporary throwaway workspace allocated repeatedly to create allocator churn.
        // Unlike the live sets, these buffers are recreated each round and immediately dropped.
        // Must fit alongside SMALL_LIVE in MAX_HEAP, with headroom for `embedded-alloc` bookkeeping.
        // With MAX_HEAP=64K and SMALL_LIVE=16K, 32K sits comfortably below the 48K budget.
        const HEAVY_WORK_SCRATCH_BYTES_IN_BYTES: usize = 32 * 1024;
        const HEAVY_WORK_SCRATCH_ROUNDS: u32 = 8;

        static ROOT_HEAVY_WORK_DATA_SECTION_COUNTER: AtomicU32 = AtomicU32::new(1);
        static ROOT_PING_PONG_DATA_SECTION_COUNTER: AtomicU32 = AtomicU32::new(1);

        pub struct SuspendAllocationBenchRoot {
            last_ping_pong_bounce_count: u32,
            last_heavy_work_checksum: u64,
            last_small_live_bytes_in_bytes: u32,
        }

        impl SuspendAllocationBenchRoot {
            #[deploy]
            pub async fn deploy() -> Result<Self> {
                Ok(Self {
                    last_ping_pong_bounce_count: 0,
                    last_heavy_work_checksum: 0,
                    last_small_live_bytes_in_bytes: 0,
                })
            }

            #[installation_request]
            pub async fn installation_request(
                &mut self,
                _component_type: SuspendAllocationBenchComponents,
            ) -> Result<()> {
                Ok(())
            }

            #[owner]
            pub async fn run_ping_pong(
                &mut self,
                worker_component_id: GvmComponentId,
                bounce_count: u32,
            ) -> Result<u32> {
                self.last_ping_pong_bounce_count = bounce_count;
                ROOT_PING_PONG_DATA_SECTION_COUNTER.store(bounce_count, Ordering::Relaxed);
                let root_component_id = Component::current_operation_context().to;
                Self::ping_from_root(worker_component_id, root_component_id, bounce_count).await
            }

            #[public]
            pub async fn ping(
                worker_component_id: GvmComponentId,
                bounce_count: u32,
            ) -> Result<u32> {
                let root_component_id = Component::current_operation_context().to;
                Self::ping_from_root(worker_component_id, root_component_id, bounce_count).await
            }

            #[owner]
            pub async fn heavy_work(&mut self, worker_component_id: GvmComponentId) -> Result<u64> {
                let heap_churn_checksum = Self::run_heap_churn_before_suspend()?;

                let before_await_stack_counter = HEAVY_WORK_BEFORE_AWAIT_STACK_COUNTER;
                ROOT_HEAVY_WORK_DATA_SECTION_COUNTER
                    .store(before_await_stack_counter, Ordering::Relaxed);
                Self::verify_data_section_counter(
                    &ROOT_HEAVY_WORK_DATA_SECTION_COUNTER,
                    before_await_stack_counter,
                )?;
                let mut live_small = vec![103_u8; SMALL_LIVE_BYTES_IN_BYTES];
                let suspend_checksum =
                    Self::touch_buffer(&mut live_small, 107, heap_churn_checksum)?;
                let expected_live_small = live_small.clone();

                let client = super::SuspendAllocationBenchClient::new(worker_component_id);
                let small_live_bytes_in_bytes = u32::try_from(SMALL_LIVE_BYTES_IN_BYTES)
                    .map_err(|_| SuspendAllocationBenchError::ByteCountConversionFailed)?;
                let scratch_budget_in_bytes = MAX_HEAP_BYTES_IN_BYTES
                    .checked_sub(SMALL_LIVE_BYTES_IN_BYTES)
                    .ok_or(SuspendAllocationBenchError::ArithmeticOverflow)?;
                if HEAVY_WORK_SCRATCH_BYTES_IN_BYTES > scratch_budget_in_bytes {
                    return Err(SuspendAllocationBenchError::ArithmeticOverflow.into());
                }

                let after_resume_stack_counter = HEAVY_WORK_AFTER_RESUME_STACK_COUNTER;
                ROOT_HEAVY_WORK_DATA_SECTION_COUNTER
                    .store(after_resume_stack_counter, Ordering::Relaxed);
                let resume_checksum = client
                    .worker
                    .remote
                    .resume_after_heavy_work(suspend_checksum)
                    .await?;
                Self::verify_data_section_counter(
                    &ROOT_HEAVY_WORK_DATA_SECTION_COUNTER,
                    after_resume_stack_counter,
                )?;
                Self::verify_buffer_matches_expected(&live_small, &expected_live_small)?;
                let final_checksum = Self::touch_buffer(&mut live_small, 109, resume_checksum)?;

                self.last_heavy_work_checksum = final_checksum;
                self.last_small_live_bytes_in_bytes = small_live_bytes_in_bytes;

                Ok(final_checksum)
            }

            #[view]
            pub fn get_last_ping_pong_bounce_count(&self) -> Result<u32> {
                Ok(self.last_ping_pong_bounce_count)
            }

            #[view]
            pub fn get_last_heavy_work_checksum(&self) -> Result<u64> {
                Ok(self.last_heavy_work_checksum)
            }

            #[view]
            pub fn get_last_small_live_bytes_in_bytes(&self) -> Result<u32> {
                Ok(self.last_small_live_bytes_in_bytes)
            }

            async fn ping_from_root(
                worker_component_id: GvmComponentId,
                root_component_id: GvmComponentId,
                bounce_count: u32,
            ) -> Result<u32> {
                if bounce_count == 0 {
                    return Ok(0);
                }

                ROOT_PING_PONG_DATA_SECTION_COUNTER.store(bounce_count, Ordering::Relaxed);
                Self::verify_data_section_counter(
                    &ROOT_PING_PONG_DATA_SECTION_COUNTER,
                    bounce_count,
                )?;
                let next_bounce_count = bounce_count
                    .checked_sub(1)
                    .ok_or(SuspendAllocationBenchError::ArithmeticOverflow)?;
                ROOT_PING_PONG_DATA_SECTION_COUNTER.store(next_bounce_count, Ordering::Relaxed);
                let client = super::SuspendAllocationBenchClient::new(worker_component_id);
                let completed_bounces = client
                    .worker
                    .remote
                    .pong(root_component_id, next_bounce_count)
                    .await?;
                Self::verify_data_section_counter(
                    &ROOT_PING_PONG_DATA_SECTION_COUNTER,
                    next_bounce_count,
                )?;

                completed_bounces
                    .checked_add(1)
                    .ok_or(SuspendAllocationBenchError::ArithmeticOverflow.into())
            }

            fn run_heap_churn_before_suspend() -> Result<u64> {
                // Exercise a large temporary working set, then release it before we build
                // the smaller live state that survives until suspend.
                let mut large_live = vec![11_u8; LARGE_LIVE_BYTES_IN_BYTES];
                let mut checksum = 0_u64;
                checksum = Self::touch_buffer(&mut large_live, 29, checksum)?;

                drop(large_live);
                let mut live_small = vec![47_u8; SMALL_LIVE_BYTES_IN_BYTES];
                checksum = Self::touch_buffer(&mut live_small, 53, checksum)?;
                checksum = Self::churn_scratch_allocations(checksum)?;
                drop(live_small);

                let mut large_live_second_pass = vec![59_u8; LARGE_LIVE_BYTES_IN_BYTES];
                Self::touch_buffer(&mut large_live_second_pass, 79, checksum)
            }

            fn verify_data_section_counter(
                data_section_counter: &AtomicU32,
                expected_stack_counter: u32,
            ) -> Result<()> {
                let current_data_section_counter = data_section_counter.load(Ordering::Relaxed);
                if current_data_section_counter != expected_stack_counter {
                    return Err(SuspendAllocationBenchError::DataSectionCounterMismatch.into());
                }

                Ok(())
            }

            fn churn_scratch_allocations(initial_checksum: u64) -> Result<u64> {
                let mut checksum = initial_checksum;
                let mut round_index = 0_u32;

                while round_index < HEAVY_WORK_SCRATCH_ROUNDS {
                    let round_offset = u8::try_from(round_index % 31)
                        .map_err(|_| SuspendAllocationBenchError::ByteCountConversionFailed)?;
                    // Allocate short-lived scratch memory to stress allocation/free behavior
                    // without increasing the final suspended footprint.
                    let mut scratch_buffer = vec![round_offset; HEAVY_WORK_SCRATCH_BYTES_IN_BYTES];
                    checksum = Self::touch_buffer(
                        &mut scratch_buffer,
                        round_offset.saturating_add(1),
                        checksum,
                    )?;
                    round_index = round_index
                        .checked_add(1)
                        .ok_or(SuspendAllocationBenchError::ArithmeticOverflow)?;
                }

                Ok(checksum)
            }

            fn verify_buffer_matches_expected(buffer: &[u8], expected_buffer: &[u8]) -> Result<()> {
                if buffer != expected_buffer {
                    return Err(SuspendAllocationBenchError::LiveBufferContentsMismatch.into());
                }

                Ok(())
            }

            fn touch_buffer(
                buffer: &mut [u8],
                phase_seed: u8,
                initial_checksum: u64,
            ) -> Result<u64> {
                let mut checksum = initial_checksum;
                let mut pass_index = 0_u32;

                while pass_index < HEAVY_WORK_TOUCH_PASSES {
                    let pass_offset = u8::try_from(pass_index % 31)
                        .map_err(|_| SuspendAllocationBenchError::ByteCountConversionFailed)?;
                    checksum = Self::touch_single_buffer(
                        buffer,
                        phase_seed.saturating_add(pass_offset),
                        checksum,
                    )?;
                    pass_index = pass_index
                        .checked_add(1)
                        .ok_or(SuspendAllocationBenchError::ArithmeticOverflow)?;
                }

                Ok(checksum)
            }

            fn touch_single_buffer(
                buffer: &mut [u8],
                phase_seed: u8,
                initial_checksum: u64,
            ) -> Result<u64> {
                let mut checksum = initial_checksum;
                let mut byte_index = 0_usize;

                while byte_index < buffer.len() {
                    let byte_offset = u8::try_from(byte_index % 251)
                        .map_err(|_| SuspendAllocationBenchError::ByteCountConversionFailed)?;
                    let updated_byte = phase_seed.saturating_add(byte_offset);
                    buffer[byte_index] = updated_byte;
                    checksum = checksum
                        .checked_add(u64::from(updated_byte))
                        .ok_or(SuspendAllocationBenchError::ArithmeticOverflow)?;
                    byte_index = byte_index
                        .checked_add(1)
                        .ok_or(SuspendAllocationBenchError::ArithmeticOverflow)?;
                }

                Ok(checksum)
            }
        }
    }

    pub mod worker {
        use genie::prelude::Component;
        use genie::{GvmComponentId, Result, install, public};
        use portable_atomic::{AtomicU32, Ordering};

        use super::SuspendAllocationBenchError;

        static WORKER_PING_PONG_DATA_SECTION_COUNTER: AtomicU32 = AtomicU32::new(1);

        pub struct SuspendAllocationBenchWorker;

        impl SuspendAllocationBenchWorker {
            #[install]
            pub async fn install() -> Result<Self> {
                Ok(Self)
            }

            #[public]
            pub async fn pong(root_component_id: GvmComponentId, bounce_count: u32) -> Result<u32> {
                if bounce_count == 0 {
                    return Ok(0);
                }

                WORKER_PING_PONG_DATA_SECTION_COUNTER.store(bounce_count, Ordering::Relaxed);
                Self::verify_data_section_counter(bounce_count)?;
                let next_bounce_count = bounce_count
                    .checked_sub(1)
                    .ok_or(SuspendAllocationBenchError::ArithmeticOverflow)?;
                WORKER_PING_PONG_DATA_SECTION_COUNTER.store(next_bounce_count, Ordering::Relaxed);
                let worker_component_id = Component::current_operation_context().to;
                let client = super::SuspendAllocationBenchClient::new(root_component_id);
                let completed_bounces = client
                    .root
                    .remote
                    .ping(worker_component_id, next_bounce_count)
                    .await?;
                Self::verify_data_section_counter(next_bounce_count)?;

                completed_bounces
                    .checked_add(1)
                    .ok_or(SuspendAllocationBenchError::ArithmeticOverflow.into())
            }

            #[public]
            pub fn resume_after_heavy_work(checksum: u64) -> Result<u64> {
                checksum
                    .checked_add(1)
                    .ok_or(SuspendAllocationBenchError::ArithmeticOverflow.into())
            }

            fn verify_data_section_counter(expected_stack_counter: u32) -> Result<()> {
                let current_data_section_counter =
                    WORKER_PING_PONG_DATA_SECTION_COUNTER.load(Ordering::Relaxed);
                if current_data_section_counter != expected_stack_counter {
                    return Err(SuspendAllocationBenchError::DataSectionCounterMismatch.into());
                }

                Ok(())
            }
        }
    }
}
