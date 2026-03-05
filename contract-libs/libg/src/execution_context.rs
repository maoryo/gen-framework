use core::cell::RefCell;
#[cfg(target_arch = "riscv32")]
extern crate alloc;
#[cfg(target_arch = "riscv32")]
use alloc::format;
#[cfg(target_arch = "riscv32")]
use alloc::string::String;
use gen_contract_metadata::abi::GENIE_SELF_STORAGE_KEY;
use vm_primitives::string_to_storage_key;

/// The "loader interface" is a low-level wrapper around user-code ecalls, which
/// allows to maintain context before yielding execution back.
/// The user doesn't *have* to use it, but it simplifies a lot of things.
#[cfg(target_arch = "riscv32")]
use alloc::vec::Vec;
use critical_section::Mutex;
use ecalls::{
    interface::EcallError,
    types::{
        ComponentCallResult, ConstExecutionMetadata, ExecutionError, NextExecutionStep,
        PendingChanges, SpawnComponentCall, StorageKeyType, StorageModification, StorageValueType,
        UserEvent,
    },
};
use hashbrown::{HashMap, HashSet};

use crate::EcallClient;

/// Type alias for prologue/epilogue callbacks.
///
/// - Epilogue: Called before yielding execution (saves component fields to storage)
/// - Prologue: Called after resuming execution (reloads component fields from storage)
///
/// These callbacks panic on failure as storage errors are critical framework errors.
pub type StorageCallback = fn();

/// A wrapper around a raw pointer that explicitly implements Send.
///
/// # Safety
///
/// This is safe because genie contracts execute single-threaded in the GVM.
/// The critical_section Mutex provides synchronization and the pointer is
/// only accessed within the same execution context.
struct SendPtr(*mut ());

/// # Safety
///
/// Genie contracts are guaranteed to execute in a single-threaded context.
/// The pointer contained within `SendPtr` is only ever accessed within a single
/// method execution context and is protected by the `critical_section` mutex,
/// which ensures safe interior mutability. Thus, implementing `Send` for
/// `SendPtr` is sound under this execution model.
#[expect(unsafe_code)]
/// Safety: contracts are guaranteed to execute in a single-threaded context.
unsafe impl Send for SendPtr {}

/// Holds the self pointer and storage callbacks for component method execution.
/// This enables automatic storage synchronization across async yield points.
struct ComponentSelfContext {
    /// Type-erased pointer to the component instance (*mut T stored as *mut ())
    self_ptr: SendPtr,
    /// Called before yield: saves component fields to storage
    epilogue: Option<StorageCallback>,
    /// Called after resume: reloads component fields from storage into *self
    prologue: Option<StorageCallback>,
}

impl ComponentSelfContext {
    const fn new() -> Self {
        Self {
            self_ptr: SendPtr(core::ptr::null_mut()),
            epilogue: None,
            prologue: None,
        }
    }

    fn clear(&mut self) {
        self.self_ptr = SendPtr(core::ptr::null_mut());
        self.epilogue = None;
        self.prologue = None;
    }

    fn is_initialized(&self) -> bool {
        !self.self_ptr.0.is_null()
    }
}

/// Global storage for the component self context.
/// Separate from EXEC_CTX because it holds raw pointers which don't implement Debug/Clone.
static COMPONENT_SELF_CTX: Mutex<RefCell<ComponentSelfContext>> =
    Mutex::new(RefCell::new(ComponentSelfContext::new()));
// RISC-V inline-asm helpers are used conditionally

// Represents a single cache entry.
// In general, when searching the cache, there are three options:
//  - Exists(Some(_)) - this is the latest known value of the existing key
//  - Exists(None) - this value exists, but we don't have its value (yet)
//  - Missing - this key is known to be missing
//  - None - unknown (need to ask the kernel)
#[derive(Debug, Clone)]
enum StorageCacheEntry {
    // We know it exists in the storage, and possibly have its value
    Exists(Option<StorageValueType>),
    // We know it doesn't exist in the storage
    Missing,
}

// Helper context for the user code - responsible for caching values and
// aggregating changes until execution is yielded back to the kernel
#[derive(Debug, Clone)]
pub struct ExecutionContext {
    spawn_calls: Vec<SpawnComponentCall>,
    storage_cache: HashMap<StorageKeyType, StorageCacheEntry>,
    pending_set: HashMap<StorageKeyType, StorageValueType>,
    pending_delete: HashSet<StorageKeyType>,
    emitted_events: Vec<UserEvent>,
    const_execution_metadata: ConstExecutionMetadata,
}

impl ExecutionContext {
    pub fn new(const_execution_metadata: ConstExecutionMetadata) -> Self {
        Self {
            spawn_calls: Vec::new(),
            storage_cache: HashMap::new(),
            pending_set: HashMap::new(),
            pending_delete: HashSet::new(),
            emitted_events: Vec::new(),
            const_execution_metadata,
        }
    }
    pub fn new_with_serialized_const_execution_metadata(
        const_execution_metadata_bytes: &[u8],
    ) -> Self {
        if const_execution_metadata_bytes.is_empty() {
            Self::panic_during_initialization("Empty const execution info");
        }

        match borsh::from_slice(const_execution_metadata_bytes) {
            Ok(const_execution_metadata) => Self::new(const_execution_metadata),
            Err(e) => {
                let error_msg = format!("Error deserializing const execution info: {e}");
                Self::panic_during_initialization(&error_msg);
            }
        }
    }

    pub fn panic_during_initialization(error_msg: &str) -> ! {
        _ = EcallClient::debug_message(error_msg);
        _ = EcallClient::panic(ExecutionError::BadParameters(error_msg.into()));
        unreachable!("{}", error_msg);
    }

    pub fn str2key(key: &str) -> StorageKeyType {
        string_to_storage_key(key)
    }

    fn _const_execution_metadata(&self) -> &ConstExecutionMetadata {
        &self.const_execution_metadata
    }

    fn _storage_get(&mut self, key: &StorageKeyType) -> Result<Option<&Vec<u8>>, EcallError> {
        // If the key is pending delete, return None
        if self.pending_delete.contains(key) {
            return Ok(None);
        }
        // If the key is pending set, return the latest value
        if let Some(v) = self.pending_set.get(key) {
            return Ok(Some(v));
        }

        // Check if we need to fetch from kernel
        let needs_fetch = match self.storage_cache.get(key) {
            Some(StorageCacheEntry::Exists(Some(_))) => false,
            Some(StorageCacheEntry::Missing) => false,
            _ => true, // Either doesn't exist in cache or exists but with None value
        };

        if needs_fetch {
            match EcallClient::storage_get(key) {
                Ok(opt_value) => {
                    let new_entry = match opt_value {
                        Some(v) => StorageCacheEntry::Exists(Some(v)),
                        None => StorageCacheEntry::Missing,
                    };
                    self.storage_cache.insert(*key, new_entry);
                }
                Err(e) => {
                    let msg: String = format!("Error storage_get: {key:?}, error: {e:?}");
                    EcallClient::debug_message(&msg)?;
                    return Err(e);
                }
            }
        }

        // Now get the value
        match self.storage_cache.get(key) {
            Some(StorageCacheEntry::Exists(Some(v))) => Ok(Some(v)),
            _ => Ok(None),
        }
    }

    fn _storage_exists(&mut self, key: &StorageKeyType) -> Result<bool, EcallError> {
        // If the key has a pending delete => false
        if self.pending_delete.contains(key) {
            return Ok(false);
        }
        // If the key has a pending set => true
        if self.pending_set.contains_key(key) {
            return Ok(true);
        }

        // Check if we need to fetch from kernel
        let needs_fetch = match self.storage_cache.get(key) {
            Some(StorageCacheEntry::Exists(_)) => false,
            Some(StorageCacheEntry::Missing) => false,
            None => true,
        };

        if needs_fetch {
            let new_entry = if EcallClient::storage_exists(key)? {
                StorageCacheEntry::Exists(None)
            } else {
                StorageCacheEntry::Missing
            };
            self.storage_cache.insert(*key, new_entry);
        }

        // Return the cached value
        Ok(matches!(
            self.storage_cache.get(key),
            Some(StorageCacheEntry::Exists(_))
        ))
    }

    fn _storage_set(&mut self, key: &StorageKeyType, val: &StorageValueType) {
        self.pending_set.insert(*key, val.clone());
        self.pending_delete.remove(key);
    }

    fn _storage_delete(&mut self, key: &StorageKeyType) {
        self.pending_delete.insert(*key);
        self.pending_set.remove(key);
    }

    fn _emit_event(&mut self, event: UserEvent) {
        self.emitted_events.push(event);
    }

    fn _queue_spawn_component_call(&mut self, spawn_component_call: SpawnComponentCall) {
        self.spawn_calls.push(spawn_component_call);
    }

    /// Drains all pending changes and returns them as a PendingChanges struct.
    /// This also clears the storage cache.
    fn drain_pending_changes(&mut self) -> PendingChanges {
        // Drain all pending changes - if execution resumes, they will start aggregating new ones
        let mut storage_modifications =
            Vec::with_capacity(self.pending_set.len() + self.pending_delete.len());
        for (key, value) in self.pending_set.drain() {
            storage_modifications.push(StorageModification::StorageSet(key, value));
        }
        for key in self.pending_delete.drain() {
            storage_modifications.push(StorageModification::StorageDelete(key));
        }

        // TODO: only do this if we need to preserve state (async call)
        // https://linear.app/genlabs/issue/GF-251/libg-executioncontext-should-only-clear-cache-on-async-calls
        self.storage_cache.clear();

        PendingChanges {
            spawn_calls: core::mem::take(&mut self.spawn_calls),
            storage_changes: storage_modifications,
            emitted_events: core::mem::take(&mut self.emitted_events),
        }
    }
}

// Define a singleton ExecutionContext, protected by a Mutex, so that the user code and error handlers
// can use it via static function. This is mainly needed because of Rust (we can use unsafe as well).
static EXEC_CTX: Mutex<RefCell<Option<ExecutionContext>>> = Mutex::new(RefCell::new(None));

pub fn init_execution_ctx(const_execution_metadata: &[u8]) {
    critical_section::with(|cs| {
        let mut ctx_ref = EXEC_CTX.borrow(cs).borrow_mut();
        *ctx_ref = Some(
            ExecutionContext::new_with_serialized_const_execution_metadata(
                const_execution_metadata,
            ),
        );
    })
}

pub fn with_execution_ctx<R>(f: impl FnOnce(&mut ExecutionContext) -> R) -> R {
    critical_section::with(|cs| {
        let mut ctx_ref = EXEC_CTX.borrow(cs).borrow_mut();
        let ctx = ctx_ref
            .as_mut()
            .expect("global ExecutionContext not initialized");
        f(ctx)
    })
}

pub fn yield_execution_ctx(res: Vec<u8>) {
    // TODO: what happens if this fails?
    // https://linear.app/genlabs/issue/GF-252/handle-libg-executioncontext-failure-on-yield-or-panic

    // Prepare the yield data while holding the borrow
    let pending_changes = with_execution_ctx(|ctx| ctx.drain_pending_changes());

    let next_step = NextExecutionStep::Finish {
        call_result: Ok(res),
    };

    // Release the borrow before making the ecall to avoid reentrancy issues
    let _ = EcallClient::yield_execution(pending_changes, next_step);
}

impl ExecutionContext {
    pub fn debug_message(msg: &str) {
        let _ = EcallClient::debug_message(msg);
    }

    /// Returns a reference to the constant execution metadata.
    ///
    /// # Safety
    ///
    /// This function uses unsafe code to return a `'static` reference. This is safe because:
    /// - The `ExecutionContext` is stored in a static variable (`EXEC_CTX`) and never moved or dropped
    /// - The `const_execution_metadata` field is only set during initialization via `init_execution_ctx`
    /// - The `const_execution_metadata` field is never modified after initialization
    /// - Therefore, the reference remains valid for the program's entire lifetime
    pub fn const_execution_metadata() -> &'static ConstExecutionMetadata {
        let metadata_ptr = with_execution_ctx(|ctx| {
            let ptr: *const ConstExecutionMetadata = ctx._const_execution_metadata();
            ptr
        });
        #[expect(unsafe_code)]
        // SAFETY: The ExecutionContext is stored in a static variable and never moved or dropped.
        // The const_execution_metadata field is only set during initialization and never modified
        // afterward, so this reference remains valid for the program's lifetime.
        unsafe {
            &*metadata_ptr
        }
    }

    pub fn storage_get(key: &StorageKeyType) -> Result<Option<Vec<u8>>, EcallError> {
        with_execution_ctx(|ctx| ctx._storage_get(key).map(|opt| opt.cloned()))
    }

    pub fn storage_exists(key: &StorageKeyType) -> Result<bool, EcallError> {
        with_execution_ctx(|ctx| ctx._storage_exists(key))
    }

    pub fn storage_set(key: &StorageKeyType, val: &StorageValueType) {
        with_execution_ctx(|ctx| ctx._storage_set(key, val))
    }

    pub fn storage_delete(key: &StorageKeyType) {
        with_execution_ctx(|ctx| ctx._storage_delete(key))
    }

    pub fn emit_event(event: UserEvent) {
        with_execution_ctx(|ctx| ctx._emit_event(event))
    }

    pub fn queue_spawn_component_call(spawn_component_call: SpawnComponentCall) {
        with_execution_ctx(|ctx| ctx._queue_spawn_component_call(spawn_component_call))
    }

    pub fn yield_execution(
        next_step: NextExecutionStep,
    ) -> Result<ComponentCallResult, EcallError> {
        // Run epilogue before yield: save component fields to storage
        // This ensures all in-memory changes are persisted before we yield execution
        Self::run_epilogue();

        // Prepare the yield data while holding the borrow
        let pending_changes = with_execution_ctx(|ctx| ctx.drain_pending_changes());

        // Release the borrow before making the ecall to avoid reentrancy issues
        EcallClient::yield_execution(pending_changes, next_step)?;

        // fetch_call_result is #[inline(never)] so the ecall return buffer
        // (64 KB) stays in its own stack frame, not in ours during suspend.
        let result = Self::fetch_call_result()?;

        // Run prologue after resume: reload component fields from storage
        // This updates the self pointer with fresh data that may have changed during yield
        Self::run_prologue();

        Ok(result)
    }

    /// Wrapper that keeps `EcallClient::get_call_result()` in a separate stack
    /// frame. The ecall stub allocates a large on-stack return buffer; without
    /// this barrier the optimizer inlines it into `yield_execution`, inflating
    /// the frame that is live during VM suspend by 64 KB.
    #[inline(never)]
    fn fetch_call_result() -> Result<ComponentCallResult, EcallError> {
        match EcallClient::get_call_result() {
            Ok(Some(result)) => Ok(result),
            Ok(None) => Err(EcallError::NoCallResult),
            Err(e) => Err(e),
        }
    }

    pub fn panic(error: ExecutionError) {
        // TODO: what happens if this fails?
        // https://linear.app/genlabs/issue/GF-252/handle-libg-executioncontext-failure-on-yield-or-panic
        let _ = EcallClient::panic(error);
    }

    /// Sets the self pointer for the current component method execution.
    ///
    /// This stores a raw pointer to the component instance, allowing prologue/epilogue
    /// callbacks to update the instance data across async yield points.
    ///
    /// # Threading Model
    ///
    /// Genie contracts execute **single-threaded** within the GVM. There is no concurrent
    /// access from multiple threads. The `critical_section::Mutex` provides synchronization
    /// against potential interrupt handlers, not against other threads.
    ///
    /// # Lifetime Requirements
    ///
    /// The pointer stored here is a raw pointer with no lifetime tracking. The caller must
    /// guarantee that:
    ///
    /// 1. The `instance` reference remains valid for the **entire method execution**,
    ///    including across any async yield points.
    /// 2. `clear_self_ptr()` is called **before** the pointed-to value goes out of scope.
    /// 3. No other code moves, drops, or invalidates the instance while the pointer is set.
    ///
    /// # Usage Contract
    ///
    /// This function is called by generated wrapper code at method entry. The typical
    /// execution flow is:
    ///
    /// ```text
    /// 1. Wrapper method creates stack instance
    /// 2. set_self_ptr(&mut instance)
    /// 3. set_epilogue/set_prologue callbacks
    /// 4. Execute method body (may yield/resume multiple times - each calling epilogue/prologue callbacks)
    /// 5. clear_self_ptr() + clear_callbacks()
    /// 6. Instance goes out of scope
    /// ```
    ///
    /// Violating this contract (e.g., calling `get_self_ptr` after `clear_self_ptr` or after
    /// the instance is dropped) results in undefined behavior.
    pub fn set_self_ptr<T>(instance: &mut T) {
        critical_section::with(|cs| {
            let mut ctx = COMPONENT_SELF_CTX.borrow(cs).borrow_mut();
            let ptr: *mut T = instance;
            ctx.self_ptr = SendPtr(ptr.cast::<()>());
        })
    }

    /// Returns the self pointer cast to the expected type.
    ///
    /// # Safety
    ///
    /// This function is `unsafe` because the returned pointer has no lifetime guarantees.
    /// The caller must uphold the following invariants:
    ///
    /// ## Type Safety
    ///
    /// - **Type `T` must exactly match** the type passed to `set_self_ptr<T>()`.
    ///   Calling with a different type causes undefined behavior (wrong memory layout).
    ///
    /// ## Pointer Validity
    ///
    /// - **The pointer must still be valid**: `clear_self_ptr()` must not have been called,
    ///   and the original instance must still be alive on the stack.
    /// - **No aliasing violations**: The caller must ensure that dereferencing the pointer
    ///   does not create overlapping mutable references. In practice, this means only one
    ///   `&mut T` derived from this pointer may exist at a time.
    ///
    /// ## Threading Model
    ///
    /// - **Single-threaded execution**: Genie contracts run single-threaded in the GVM.
    ///   The pointer is never accessed concurrently from multiple threads.
    /// - **No cross-thread sharing**: The pointer is only valid within the same execution
    ///   context. It must not be stored in globals or passed to other execution contexts.
    ///
    /// ## Lifetime Scope
    ///
    /// The pointer is only valid during the window between `set_self_ptr()` and
    /// `clear_self_ptr()` calls. This window corresponds to a single method execution:
    ///
    /// ```text
    /// set_self_ptr(&mut instance)    <-- pointer becomes valid
    ///     ... method execution ...
    ///     ... async yields/resumes ...
    ///     ... get_self_ptr() calls OK here ...
    /// clear_self_ptr()               <-- pointer becomes invalid
    /// ```
    ///
    /// Calling this function outside that window (before `set_self_ptr` or after
    /// `clear_self_ptr`) will either panic (null check) or return an invalid pointer.
    ///
    /// # Panics
    ///
    /// Panics if the self pointer was not set (null pointer). This is a safety check
    /// to catch framework bugs where callbacks are invoked without proper initialization.
    #[expect(unsafe_code)]
    // SAFETY: see above
    pub unsafe fn get_self_ptr<T>() -> *mut T {
        critical_section::with(|cs| {
            let ctx = COMPONENT_SELF_CTX.borrow(cs).borrow();
            if ctx.self_ptr.0.is_null() {
                panic!("Component self pointer not initialized - this is a framework bug");
            }
            ctx.self_ptr.0 as *mut T
        })
    }

    /// Clears the self pointer, marking it as no longer valid.
    ///
    /// This **must** be called at the end of method execution, **before** the
    /// component instance goes out of scope. Failure to call this function
    /// leaves a dangling pointer that would cause undefined behavior if
    /// `get_self_ptr` is called later.
    ///
    /// # Safety Contract
    ///
    /// After calling this function:
    /// - Any pointers previously returned by `get_self_ptr` are **invalidated**
    /// - Dereferencing those pointers is undefined behavior
    /// - Calling `get_self_ptr` will panic (null pointer check)
    ///
    /// This function is safe to call because it only nullifies the stored pointer;
    /// it does not dereference or drop anything.
    pub fn clear_self_ptr() {
        critical_section::with(|cs| {
            let mut ctx = COMPONENT_SELF_CTX.borrow(cs).borrow_mut();
            ctx.self_ptr = SendPtr(core::ptr::null_mut());
        })
    }

    /// Sets the epilogue callback (called before yielding execution).
    ///
    /// The epilogue saves all component fields to storage before an async yield,
    /// ensuring pending changes are committed.
    ///
    /// # Panics
    ///
    /// Panics if the epilogue callback is already set. This indicates a programming
    /// error where callbacks were not properly cleared between method invocations.
    pub fn set_epilogue(callback: StorageCallback) {
        critical_section::with(|cs| {
            let mut ctx = COMPONENT_SELF_CTX.borrow(cs).borrow_mut();
            if ctx.epilogue.is_some() {
                panic!("Epilogue callback already set - unexpected framework behavior");
            }
            ctx.epilogue = Some(callback);
        })
    }

    /// Sets the prologue callback (called after resuming from yield).
    ///
    /// The prologue reloads all component fields from storage after an async
    /// resume, updating the self pointer with fresh data.
    ///
    /// # Panics
    ///
    /// Panics if the prologue callback is already set. This indicates a programming
    /// error where callbacks were not properly cleared between method invocations.
    pub fn set_prologue(callback: StorageCallback) {
        critical_section::with(|cs| {
            let mut ctx = COMPONENT_SELF_CTX.borrow(cs).borrow_mut();
            if ctx.prologue.is_some() {
                panic!("Prologue callback already set - unexpected framework behavior");
            }
            ctx.prologue = Some(callback);
        })
    }

    /// Clears the self pointer and both prologue/epilogue callbacks.
    ///
    /// This should be called at the end of method execution to ensure
    /// clean teardown of the component context.
    pub fn clear_callbacks() {
        critical_section::with(|cs| {
            COMPONENT_SELF_CTX.borrow(cs).borrow_mut().clear();
        })
    }

    /// Checks if component self context is initialized.
    ///
    /// Returns true if a self pointer has been set, indicating that
    /// prologue/epilogue callbacks should be invoked during yield.
    pub fn has_self_context() -> bool {
        critical_section::with(|cs| {
            let ctx = COMPONENT_SELF_CTX.borrow(cs).borrow();
            ctx.is_initialized()
        })
    }

    /// Executes the epilogue callback if set.
    ///
    /// Called internally before yielding execution to save component state.
    ///
    /// # Panics
    ///
    /// Panics if an epilogue callback is set but the self context is not initialized,
    /// or if the callback fails to save component state.
    pub fn run_epilogue() {
        let (epilogue, is_initialized) = critical_section::with(|cs| {
            let ctx = COMPONENT_SELF_CTX.borrow(cs).borrow();
            (ctx.epilogue, ctx.is_initialized())
        });
        if let Some(callback) = epilogue {
            if !is_initialized {
                panic!(
                    "Epilogue callback set but self context not initialized - unexpected framework behavior"
                );
            }
            callback();
        }
    }

    /// Executes the prologue callback if set.
    ///
    /// Called internally after resuming from yield to reload component state.
    ///
    /// # Panics
    ///
    /// Panics if a prologue callback is set but the self context is not initialized,
    /// or if the callback fails to load component state.
    pub fn run_prologue() {
        let (prologue, is_initialized) = critical_section::with(|cs| {
            let ctx = COMPONENT_SELF_CTX.borrow(cs).borrow();
            (ctx.prologue, ctx.is_initialized())
        });
        if let Some(callback) = prologue {
            if !is_initialized {
                panic!(
                    "Prologue callback set but self context not initialized - unexpected framework behavior"
                );
            }
            callback();
        }
    }

    // =========================================================================
    // Component Storage Helpers
    // =========================================================================
    //
    // These methods encapsulate the prologue/epilogue/save logic for component
    // storage management. They are called by macro-generated code to reduce the
    // amount of inline unsafe code in the generated entry points.

    /// Sets up the prologue callback for a component type.
    ///
    /// The prologue is called after resuming from an async yield to reload
    /// the component's state from storage into the self pointer.
    ///
    /// # Type Parameters
    /// * `T` - The component struct type (must be BorshDeserialize + Clone + 'static)
    pub fn setup_prologue<T: borsh::BorshDeserialize + Clone + 'static>() {
        Self::set_prologue(Self::prologue_callback::<T>);
    }

    /// Sets up the epilogue callback for a component type.
    ///
    /// The epilogue is called before yielding execution to save the component's
    /// state from the self pointer to storage.
    ///
    /// # Type Parameters
    /// * `T` - The component struct type (must be BorshSerialize + Clone + 'static)
    pub fn setup_epilogue<T: borsh::BorshSerialize + Clone + 'static>() {
        Self::set_epilogue(Self::epilogue_callback::<T>);
    }

    /// Saves the component state via the self pointer.
    ///
    /// Used for the final storage save in async methods after the future completes.
    /// This avoids borrow checker issues when the future still holds a reference.
    ///
    /// # Type Parameters
    /// * `T` - The component struct type (must be BorshSerialize + Clone + 'static)
    ///
    /// # Panics
    ///
    /// Panics if the storage save fails, as this indicates a critical framework error.
    pub fn save_self_via_ptr<T: borsh::BorshSerialize + Clone + 'static>() {
        Self::epilogue_callback::<T>();
    }

    /// Prologue callback function that reloads component state from storage.
    /// Panics on failure as this is a critical framework error.
    fn prologue_callback<T: borsh::BorshDeserialize + Clone + 'static>() {
        let storage_key = string_to_storage_key(GENIE_SELF_STORAGE_KEY);
        let data = match Self::storage_get(&storage_key) {
            Ok(Some(d)) => d,
            Ok(None) => {
                Self::panic_during_initialization("Prologue failed: component state not found")
            }
            Err(e) => {
                let error_msg = format!("Prologue failed to load component state: {e:?}");
                Self::panic_during_initialization(&error_msg)
            }
        };
        let loaded: T = match borsh::from_slice(&data) {
            Ok(v) => v,
            Err(e) => {
                let error_msg = format!("Prologue failed to deserialize component state: {e:?}");
                Self::panic_during_initialization(&error_msg)
            }
        };
        #[expect(unsafe_code)]
        // SAFETY: The self pointer was set by set_self_ptr and is valid for the
        // duration of method execution.
        unsafe {
            let ptr = Self::get_self_ptr::<T>();
            *ptr = loaded;
        }
    }

    /// Epilogue callback function that saves component state to storage.
    /// Panics on failure as this is a critical framework error.
    fn epilogue_callback<T: borsh::BorshSerialize + Clone + 'static>() {
        let storage_key = string_to_storage_key(GENIE_SELF_STORAGE_KEY);
        #[expect(unsafe_code)]
        // SAFETY: The self pointer was set by set_self_ptr and is valid for the
        // duration of method execution.
        let object = unsafe {
            let ptr = Self::get_self_ptr::<T>();
            &*ptr
        };
        let serialized = match borsh::to_vec(object) {
            Ok(s) => s,
            Err(e) => {
                let error_msg = format!("Epilogue failed to serialize component state: {e:?}");
                Self::panic_during_initialization(&error_msg)
            }
        };
        Self::storage_set(&storage_key, &serialized);
    }
}
