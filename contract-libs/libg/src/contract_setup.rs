// All items in this file are used by external systems (allocator, critical sections, constructors, panic handler)
// and are not called directly from Rust code
#![allow(dead_code)]

#[cfg(target_arch = "riscv32")]
use alloc::format;
#[cfg(target_arch = "riscv32")]
use alloc::string::ToString;
#[cfg(target_arch = "riscv32")]
use core::panic::PanicInfo;
use core::task::{Context, Poll};

#[cfg(target_arch = "riscv32")]
use ctor_bare::register_ctor;
#[cfg(target_arch = "riscv32")]
use ecalls::types::ExecutionError;
#[cfg(target_arch = "riscv32")]
pub use embedded_alloc::Heap;
use futures_task::noop_waker_ref; // safe, no-std
use pin_utils::pin_mut;

#[cfg(target_arch = "riscv32")]
use crate::EcallClient;

#[cfg(target_arch = "riscv32")]
#[global_allocator]
pub static HEAP: Heap = Heap::empty();

/*
Initialize critical section for embedded-alloc. Critical section is the global system
lock mechanism, and embedded-alloc assume there is one. We don't need it to actually do anything
since in reality, in our case, we are single threaded on a virtual hardware.
*/
#[cfg(target_arch = "riscv32")]
critical_section::set_impl!(CriticalSection);
#[cfg(target_arch = "riscv32")]
pub struct CriticalSection;
#[cfg(target_arch = "riscv32")]
#[expect(unsafe_code)]
// SAFETY: contracts are guaranteed to execute in a single-threaded context.
unsafe impl critical_section::Impl for CriticalSection {
    unsafe fn acquire() -> critical_section::RawRestoreState {}
    unsafe fn release(_restore_state: critical_section::RawRestoreState) {}
}

#[cfg(target_arch = "riscv32")]
#[expect(unsafe_code)]
// SAFETY: contracts are guaranteed to execute in a single-threaded context.
unsafe extern "C" {
    #[link_name = "_heap_start"]
    static _heap_start: u32;
    #[link_name = "_heap_end"]
    static _heap_end: u32;
}

/* Important note: the real object of ctor is not to put something we know that everyone will
run (as the heap setup), but rather to setup other less obvious inits.
 */
#[cfg(target_arch = "riscv32")]
#[register_ctor]
#[unsafe(no_mangle)]
pub fn heap_setup() {
    #[expect(unsafe_code)]
    // SAFETY: contracts are guaranteed to execute in a single-threaded.
    unsafe {
        let hstart: usize = core::ptr::addr_of!(_heap_start) as usize;
        let hend: usize = core::ptr::addr_of!(_heap_end) as usize;
        HEAP.init(hstart, hend - hstart);
    }
}

#[cfg(target_arch = "riscv32")]
#[panic_handler]
fn panic(info: &PanicInfo<'_>) -> ! {
    // Extract the panic message
    let msg = info.message().to_string();

    // Add location information if available
    let message = if let Some(location) = info.location() {
        format!(
            "{} at {}:{}:{}",
            msg,
            location.file(),
            location.line(),
            location.column()
        )
    } else {
        msg
    };

    let _ = EcallClient::panic(ExecutionError::UnhandledPanic(message));
    loop {
        core::hint::spin_loop()
    }
}

// Basic block_on to allow us to use the async syntax without a real async environment
// Polls the given future exactly once and panics if it is not ready.
// All async function must complete in a single poll.
pub fn block_on_sync<F: Future>(fut: F) -> F::Output {
    let waker = noop_waker_ref();
    let mut cx = Context::from_waker(waker);
    pin_mut!(fut);
    match fut.as_mut().poll(&mut cx) {
        Poll::Ready(v) => v,
        Poll::Pending => panic!("Future returned Pending in block_on_sync"),
    }
}

/// Macro to define the entry point for a contract
/// This must be the first function in .text (in the ELF file)
/// Used for single-entry-point contracts (e.g., contract_math, contract_kv)
///
/// # Usage
/// - `contract_entry!(main_fn)` - generates entry point named `_entry_point`
/// - `contract_entry!(main_fn, custom_name)` - generates entry point named `custom_name`
#[macro_export]
macro_rules! contract_entry {
    ($main_fn:ident) => {
        $crate::contract_entry!($main_fn, _entry_point);
    };
    ($main_fn:ident, $entry_name:ident) => {
        #[unsafe(link_section = ".text.init")]
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $entry_name(
            _arg_len: i32,
            _arg_bytes: *const u8,
            const_execution_metadata_len: i32,
            const_execution_metadata_bytes: *const u8,
        ) -> u32 {
            _ = $crate::EcallClient::debug_message("> set up execution context");
            let const_execution_metadata = unsafe {
                $crate::c_arg_bytes_to_slice(
                    const_execution_metadata_len,
                    const_execution_metadata_bytes,
                )
            };
            $crate::execution_context::init_execution_ctx(const_execution_metadata);
            let _ = $crate::EcallClient::debug_message("> initialized execution context");
            let res = $main_fn();
            let _ = $crate::execution_context::ExecutionContext::debug_message(
                "> tear down execution context",
            );
            let res = res.to_le_bytes().to_vec();
            $crate::execution_context::yield_execution_ctx(res);
            0
        }
    };
}
