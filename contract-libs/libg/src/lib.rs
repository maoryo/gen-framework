#![cfg_attr(target_arch = "riscv32", no_std)]
#![cfg_attr(target_arch = "riscv32", no_main)]

#[cfg(target_arch = "riscv32")]
extern crate alloc;

pub mod contract_setup;
pub mod execution_context;

pub use execution_context::StorageCallback;
pub use futures_task;
pub use pin_utils;

// Generated ecall stubs (must be included before c_arg_bytes_to_slice to have EcallClient and ExecutionError in scope)
include!(concat!(env!("OUT_DIR"), "/ecall_stubs.rs"));

/// Converts C-style arguments to a Rust slice.
///
/// # Safety
/// The caller must ensure that `arg_bytes` points to valid memory that remains
/// valid for the lifetime of the returned slice. This function is intended to be
/// called from extern "C" functions where `arg_bytes` points to stack memory
/// that is valid until the calling function exits.
#[expect(unsafe_code)]
pub unsafe fn c_arg_bytes_to_slice<'a>(arg_len: i32, arg_bytes: *const u8) -> &'a [u8] {
    #[cfg(target_arch = "riscv32")]
    use alloc::string::ToString;

    // Convert the input parameters to a byte slice
    if arg_len < 0 || arg_len > 0 && arg_bytes.is_null() {
        let _ = EcallClient::panic(ExecutionError::BadParameters(
            "Error: wrong input length".to_string(),
        ));
    }

    // Safety: We validated non-null and expected length is 8
    // The caller guarantees that arg_bytes points to valid memory
    unsafe { core::slice::from_raw_parts(arg_bytes, arg_len as usize) }
}
