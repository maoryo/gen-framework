// This file is shared between the contract user code and the rust_executor.
// It defines the ecall interface and the error types.
// We have two build.rs files that generate the ecall_wrappers for the kernel side (gvm-engine/build.rs) and ecall_stubs for
// the user side (rust-risc/build.rs).
// We also have a proc macro that generates the ecall dispatching code in the kernel side (ecall-macros/src/lib.rs).
// The proc macro reads the EcallCode variant and generates the code that calls the appropriate wrapper
// function when the ecall is called.

use strum_macros::{EnumCount, EnumIter, FromRepr};

use crate::types::{
    ComponentCallResult, ExecutionError, NextExecutionStep, PendingChanges, StorageKeyType, VmBytes,
};

#[derive(Debug, Eq, PartialEq, FromRepr, EnumIter, EnumCount)]
#[repr(i32)]
pub enum EcallError {
    ReturnSizeTooLarge = 1,
    StorageGetError = 2,
    InternalError = 3,
    NoCallResult = 4,
    NextComponentCallAlreadySet = 5,
    UnsupportedEcallCode = 6,
}

impl TryFrom<u32> for EcallError {
    type Error = ();
    fn try_from(value: u32) -> Result<Self, Self::Error> {
        match value {
            1 => Ok(EcallError::ReturnSizeTooLarge),
            2 => Ok(EcallError::StorageGetError),
            3 => Ok(EcallError::InternalError),
            4 => Ok(EcallError::NoCallResult),
            5 => Ok(EcallError::NextComponentCallAlreadySet),
            6 => Ok(EcallError::UnsupportedEcallCode),
            _ => Err(()),
        }
    }
}

#[derive(Debug, Eq, PartialEq, FromRepr, EnumIter, EnumCount)]
#[repr(i32)]
pub enum EcallCode {
    // Allows the user code to send a text message to the debug log
    DebugMessage = 100,
    // Queries the actual storage for a specific key, which may or may not exist
    StorageGet = 1000,
    // Checks the actual storage for only for the existence of key, without fetching it yet
    StorageExists = 1001,
    // Queries multiple keys at once
    //StorageBatchQuery = 1002,
    // Send a request to the blockchain (TBD)
    //BlockchainRequest = 2000,
    // Yields execution back to the kernel, with all the required data
    YieldExecution = 3000,
    // Allows the user code to initiate a "panic" which will be handled by the RiscVM and revert execution
    Panic = 3001,
    // Fetch the ComponentCallResult (if any) for the previously finished component call
    GetCallResult = 3002,
}

// Note: this trait is implemented by a specific RISC executor
// Each function should expand into two parts:
//  - a user-code stub, without &mut self (a static function)
//  - a server-side implementation, with &mut self
// The code generation macros and build script assume that the EcallImplementation trait has
// a function for each EcallCode variant which name is the snake_case of the EcallCode variant.
// For example, EcallCode::DebugMessage will have a function called debug_message.
//
// `storage_get` and `storage_exists` are async because the kernel-side implementation
// awaits the storage layer. The trait is only used with generic dispatch (never `dyn`),
// so the lack of `Send` auto-trait bound on the returned future is acceptable.
#[expect(
    async_fn_in_trait,
    reason = "trait is consumed via generics only, never as a trait object; user-side stubs are generated separately and intentionally sync"
)]
pub trait EcallImplementation {
    // Execution-continuing ecalls

    // Emit a log message
    fn debug_message(&mut self, msg: &str) -> Result<(), EcallError>;
    // Retrieve a value from storage. If the key doesn't exist, return None
    async fn storage_get(&mut self, key: &StorageKeyType) -> Result<Option<VmBytes>, EcallError>;
    // Check if a key exists in storage
    async fn storage_exists(&mut self, key: &StorageKeyType) -> Result<bool, EcallError>;

    // Execution-halting ecalls

    // Yield normal execution back to the kernel:
    //  - all storage modifications will be submitted to kernel, potentially modifying the state
    //  - all component calls will be submitted to the kernel, potentially creating activations
    //  - an optional return value will trigger ending the current execution
    //
    // If there is at least one RemoteCall component call, the kernel will wait for all responses before
    // resuming execution. In this case, return_value is ignored.
    // If there are no RemoteCall and no InternalCall in component_calls, then the current execution is
    // finished. If return_value is None, no value is returned.
    // If there is a valid return value, it will trigger any return activations as required.
    fn yield_execution(
        &mut self,
        pending_changes: PendingChanges,
        next_step: NextExecutionStep,
    ) -> Result<(), EcallError>;
    // Signal the kernel to abort current execution with the given error.
    fn panic(&mut self, error: ExecutionError) -> Result<(), EcallError>;

    // Get the result of the previously finished component call (if any)
    fn get_call_result(&mut self) -> Result<Option<ComponentCallResult>, EcallError>;
}
