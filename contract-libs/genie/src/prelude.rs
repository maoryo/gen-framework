extern crate alloc;

use crate::GenieError;
use alloc::rc::Rc;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use borsh::{BorshDeserialize, BorshSerialize};
use core::fmt;
use core::marker::PhantomData;
use core::ops::{Deref, DerefMut};
use ecalls::types::{
    CallbackResult, ComponentCall, ExecutionError, SpawnCallbackSpec, SpawnComponentCall, UserEvent,
};
use gen_contract_metadata::abi::GENIE_SELF_STORAGE_KEY;
use gen_errors::gvm_error::{GvmError, GvmErrorDetails, GvmResult};
use gen_types::{
    ComponentOwner, CurrentOperationContext, Permissions, Result, StorageKey, TypedOnErrorCallback,
    TypedOnResultCallback, TypedOnSuccessCallback,
};
use libg::execution_context::ExecutionContext;
use vm_primitives::EntityId;
use vm_primitives::gvm::{DefaultGvmOrigin, GvmComponentId};
use vm_primitives::string_to_storage_key;

pub use ecalls::types::{CallOptions, DelegatedAccessScopeTarget};
/// A guard that holds a value loaded from storage. When the guard is dropped,
/// the value is automatically committed back to storage.
///
/// This provides automatic persistence for mutations, similar to `borrow_mut`
/// in other smart contract languages. Any changes made to the wrapped value
/// through `Deref` or `DerefMut` will be automatically saved when the guard
/// goes out of scope, ensuring data consistency without manual save calls.
///
/// This guard is `!Send` and `!Sync`. It cannot be held across an `.await`
/// point. This helps prevent race conditions by forcing state-mutating
/// operations to complete before any async operation that might yield
/// control.
pub struct StorageGuard<T: Clone + BorshSerialize + 'static> {
    pub(crate) value: T,
    // Using `Rc` inside `PhantomData` makes this struct `!Send` and `!Sync`.
    _marker: PhantomData<Rc<()>>,

    key: Option<StorageKey>,
}

impl<T: Clone + BorshSerialize + 'static> StorageGuard<T> {
    /// Creates a new `StorageGuard` wrapping the provided value.
    ///
    /// # Arguments
    ///
    /// * `value` - The value to be wrapped in the guard
    ///
    /// # Returns
    ///
    /// Returns a new `StorageGuard` instance that will commit changes on drop.
    pub(crate) fn new(value: T, key: Option<StorageKey>) -> Self {
        StorageGuard {
            value,
            _marker: PhantomData,
            key,
        }
    }
}

impl<T: Clone + BorshSerialize + 'static> Deref for StorageGuard<T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        &self.value
    }
}

impl<T: Clone + BorshSerialize + 'static> DerefMut for StorageGuard<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.value
    }
}

impl<T: Clone + BorshSerialize + 'static> Drop for StorageGuard<T> {
    fn drop(&mut self) {
        if let Some(key) = &self.key {
            Storage::save_by_key(key.clone(), self.value.clone()).expect("Failed to save value");
        } else {
            Storage::save(self.value.clone()).expect("Failed to save value");
        }
    }
}

/// Storage operations manager providing convenient methods for persistence operations.
///
/// All storage operations are performed within the current component's storage context
/// and are subject to permission checks and access controls.
pub struct Storage;

impl Storage {
    /// Helper method to load and deserialize an object from storage.
    fn load_from_storage<T: BorshDeserialize + 'static>(key: Option<StorageKey>) -> Result<T> {
        let storage_key = StorageKey::generate_key::<T>(key);
        let serialized_object = ExecutionContext::storage_get(&storage_key)
            .map_err(|e| GenieError::StorageError(alloc::format!("Storage get failed: {e:?}")))?
            .ok_or_else(|| GenieError::StorageError("Storage not found".to_string()))?;
        borsh::from_slice::<T>(&serialized_object).map_err(|e| {
            GenieError::DeserializationError(GvmErrorDetails::new(
                "DeserializationError",
                alloc::format!(
                    "failed to deserialize object from storage using key {storage_key:?} length: {}: {e:?}",
                    serialized_object.len()
                ),
            ))
        })
    }

    /// Helper method to check if an object exists in storage.
    fn check_exists<T: 'static>(key: Option<StorageKey>) -> Result<bool> {
        let storage_key = StorageKey::generate_key::<T>(key);
        ExecutionContext::storage_exists(&storage_key)
            .map_err(|e| GenieError::StorageError(alloc::format!("Storage exists failed: {e:?}")))
    }

    /// Helper method to save an object to storage.
    fn save_to_storage<T: BorshSerialize + 'static>(
        key: Option<StorageKey>,
        object: T,
    ) -> Result<()> {
        let storage_key = StorageKey::generate_key::<T>(key);
        let serialized_object = borsh::to_vec(&object).map_err(|e| {
            GenieError::SerializationError(alloc::format!(
                "failed to serialize object to storage using key {storage_key:?}: {e:?}"
            ))
        })?;
        ExecutionContext::storage_set(&storage_key, serialized_object);
        Ok(())
    }

    /// Helper method to delete an object from storage.
    fn delete_from_storage<T: 'static>(key: Option<StorageKey>) {
        let storage_key = StorageKey::generate_key::<T>(key);
        ExecutionContext::storage_delete(&storage_key);
    }

    /// Saves an object to storage with a specific key.
    ///
    /// # Arguments
    /// * `key` - The key to store the object under (as raw bytes)
    /// * `object` - The object to store
    pub fn save_by_key<T: BorshSerialize + 'static>(
        storage_key: StorageKey,
        object: T,
    ) -> Result<()> {
        Self::save_to_storage(Some(storage_key), object)
    }

    /// Saves the entire component struct to storage using the reserved self key.
    ///
    /// This method is used by generated code to persist the entire component state
    /// in a single storage operation, which is more efficient than saving each field
    /// individually.
    ///
    /// Uses a static storage key (SHA-256 hash of the reserved key string) that is
    /// consistent across all component types. This allows the key to be computed
    /// without type information, enabling use from ExecutionContext helpers.
    ///
    /// # Arguments
    /// * `object` - Reference to the component struct to store
    pub fn save_self<T: BorshSerialize + 'static>(object: &T) -> Result<()> {
        let storage_key = string_to_storage_key(GENIE_SELF_STORAGE_KEY);
        let serialized_object = borsh::to_vec(object).map_err(|e| {
            GenieError::SerializationError(alloc::format!(
                "failed to serialize component state: {e:?}"
            ))
        })?;
        ExecutionContext::storage_set(&storage_key, serialized_object);
        Ok(())
    }

    /// Saves an object to storage using the object's default key (type hash).
    ///
    /// This method stores a single instance per type using the type's hash as the key.
    /// Only one instance of each type can be stored using this method - subsequent
    /// calls will overwrite the previous value. For storing multiple instances of
    /// the same type, use `save_by_key` instead.
    ///
    /// # Arguments
    /// * `object` - The object to store
    pub fn save<T: BorshSerialize + 'static>(object: T) -> Result<()> {
        Self::save_to_storage(None, object)
    }

    /// Deletes an object from storage by its type and default key.
    ///
    /// # Arguments
    /// Deletes by the type's default key (derived from TypeId).
    ///
    /// # Errors
    /// Returns an error if the storage operation fails, the object doesn't exist,
    pub fn delete<T: 'static>() -> Result<()> {
        Self::delete_from_storage::<T>(None);
        Ok(())
    }

    /// Deletes an object from storage by its key.
    ///
    /// # Arguments
    /// * `key` - The key of the object to delete (as raw bytes)
    ///
    /// # Errors
    /// Returns an error if the storage operation fails, the object doesn't exist or deserialization fails.
    pub fn delete_by_key<T: 'static>(key: StorageKey) -> Result<()> {
        Self::delete_from_storage::<T>(Some(key));
        Ok(())
    }

    /// Loads an object from storage using its default key.
    ///
    /// # Errors
    /// Returns an error if the storage operation fails, the object doesn't exist or deserialization fails.
    pub fn load<T: BorshDeserialize + 'static>() -> Result<T> {
        Self::load_from_storage(None)
    }

    /// Loads an object from storage by key.
    ///
    /// # Arguments
    /// * `key` - The key of the object to load (as raw bytes)
    ///
    /// # Errors
    /// Returns an error if the storage operation fails, the key doesn't exist,
    /// deserialization fails, or there are insufficient permissions to read from storage.
    pub fn load_by_key<T: BorshDeserialize + 'static>(key: StorageKey) -> Result<T> {
        Self::load_from_storage(Some(key))
    }

    /// Loads the entire component struct from storage using the reserved self key.
    ///
    /// This method is used by generated code to load the entire component state
    /// in a single storage operation, which is more efficient than loading each field
    /// individually.
    ///
    /// Uses a static storage key (SHA-256 hash of the reserved key string) that is
    /// consistent across all component types. This allows the key to be computed
    /// without type information, enabling use from ExecutionContext helpers.
    ///
    /// # Errors
    /// Returns an error if the storage operation fails, the struct doesn't exist,
    /// or deserialization fails.
    pub fn load_self<T: BorshDeserialize + 'static>() -> Result<T> {
        let storage_key = string_to_storage_key(GENIE_SELF_STORAGE_KEY);
        let data = ExecutionContext::storage_get(&storage_key)
            .map_err(|e| {
                GenieError::StorageError(alloc::format!(
                    "failed to get component state from storage: {e:?}"
                ))
            })?
            .ok_or_else(|| {
                GenieError::StorageError("component state not found in storage".to_string())
            })?;
        borsh::from_slice(&data).map_err(|e| {
            GenieError::DeserializationError(GvmErrorDetails::new(
                "DeserializationError",
                alloc::format!("failed to deserialize component state: {e:?}"),
            ))
        })
    }

    /// Loads an object from storage using zero-copy semantics with reference counting.
    /// This avoids cloning large objects by wrapping them in an `Rc`.
    ///
    /// # Errors
    /// Returns an error if the storage operation fails, the object doesn't exist,
    /// deserialization fails, or there are insufficient permissions to read from storage.
    pub fn load_zero_copy<T: BorshDeserialize + 'static>() -> Result<Rc<T>> {
        Self::load_from_storage(None).map(Rc::new)
    }

    /// Loads an object from storage by key using zero-copy semantics with reference counting.
    ///
    /// # Arguments
    /// * `key` - The key of the object to load (as raw bytes)
    ///
    /// # Errors
    /// Returns an error if the storage operation fails, the key doesn't exist,
    /// deserialization fails, or there are insufficient permissions to read from storage.
    pub fn load_zero_copy_by_key<T: BorshDeserialize + 'static>(key: StorageKey) -> Result<Rc<T>> {
        Self::load_from_storage(Some(key)).map(Rc::new)
    }

    /// Loads an object from storage and wraps it in a guard that auto-commits changes when dropped.
    /// This provides transactional semantics for storage modifications.
    ///
    /// # Errors
    /// Returns an error if the storage operation fails, the object doesn't exist,
    /// deserialization fails, or there are insufficient permissions to read from storage.
    pub fn load_guarded<T: Clone + BorshSerialize + BorshDeserialize + 'static>()
    -> Result<StorageGuard<T>> {
        Self::load_from_storage(None).map(|obj| StorageGuard::new(obj, None))
    }

    /// Loads an object from storage by key and wraps it in a guard that auto-commits changes when dropped.
    ///
    /// # Arguments
    /// * `key` - The key of the object to load (as raw bytes)
    ///
    /// # Errors
    /// Returns an error if the storage operation fails, the key doesn't exist,
    /// deserialization fails, or there are insufficient permissions to read from storage.
    pub fn load_guarded_by_key<T: Clone + BorshSerialize + BorshDeserialize + 'static>(
        key: StorageKey,
    ) -> Result<StorageGuard<T>> {
        Self::load_from_storage(Some(key.clone())).map(|obj| StorageGuard::new(obj, Some(key)))
    }

    /// Checks if an object exists in storage using its default key.
    ///
    /// # Returns
    /// `true` if the object exists in storage, `false` otherwise.
    ///
    /// # Errors
    /// Returns an error if the storage operation fails
    pub fn exists<T: 'static>() -> Result<bool> {
        Self::check_exists::<T>(None)
    }

    /// Checks if an object exists in storage by its key.
    ///
    /// # Arguments
    /// * `key` - The key to check for existence (as raw bytes)
    ///
    /// # Returns
    /// `true` if an object with the given key exists in storage, `false` otherwise.
    ///
    /// # Errors
    /// Returns an error if the storage operation fails
    pub fn exists_by_key<T: 'static>(key: StorageKey) -> Result<bool> {
        Self::check_exists::<T>(Some(key))
    }
}

/// A future representing a component call that can be awaited or spawned.
///
/// This struct encapsulates all the data needed to make a remote component call,
/// allowing it to be either executed immediately via `.await` or queued for
/// asynchronous execution via `.spawn()`.
/// ///
/// # Type Parameters
///
/// * `T` - The expected return type from the component call. Must implement `BorshDeserialize`.
///
/// # Examples
///
/// ```ignore
/// // Await the result
/// let result: Result<String> = future.await?;
///
/// // Fire and forget
/// future.spawn();
/// ```
///
/// # Type Parameters
///
/// * `T` - The return type of the remote function
/// * `Args` - A tuple of the argument types passed to the remote function (used for callback type checking)
pub struct ComponentCallFuture<T, Args = ()> {
    target: GvmComponentId,
    entry_point: String,
    input: Vec<u8>,
    options: CallOptions,
    _phantom: PhantomData<fn(Args) -> T>,
}

impl<T, Args> ComponentCallFuture<T, Args>
where
    T: BorshDeserialize,
{
    /// Creates a new component call future.
    ///
    /// # Arguments
    /// * `target` - The target component to call
    /// * `entry_point` - The entry point function name
    /// * `input` - Serialized input parameters
    pub fn new(target: GvmComponentId, entry_point: impl Into<String>, input: Vec<u8>) -> Self {
        Self {
            target,
            entry_point: entry_point.into(),
            input,
            options: CallOptions::new(),
            _phantom: PhantomData,
        }
    }

    /// Adds structured call options to this component call future.
    pub fn with_options(mut self, options: CallOptions) -> Self {
        self.options = self.options.merge(options);
        self
    }

    /// Awaits this remote call, auto-creating the target entity and retrying once.
    ///
    /// This helper is useful for flows that should transparently recover when the
    /// destination entity does not exist yet.
    ///
    /// # Returns
    ///
    /// Returns the remote call output if either the initial attempt or the retry succeeds.
    ///
    /// # Errors
    ///
    /// Returns the original delivery error when the call fails for any reason
    /// other than `UndefinedEntity(target_entity)`. Returns an error if entity creation
    /// fails or if the retry also fails.
    pub async fn with_entity_auto_creation(self) -> CallbackResult<T> {
        let target = self.target;
        let target_entity_id = *target.component_entity_id();
        let entry_point = self.entry_point;
        let input = self.input;
        let options = self.options;
        let first_attempt = Self {
            target,
            entry_point: entry_point.clone(),
            input: input.clone(),
            options: options.clone(),
            _phantom: PhantomData,
        };

        match first_attempt.await {
            Ok(output) => Ok(output),
            Err(delivery_error) => {
                Component::create_undefined_entity_if_needed(delivery_error, target_entity_id)
                    .await?;
                Self {
                    target,
                    entry_point,
                    input,
                    options,
                    _phantom: PhantomData,
                }
                .await
            }
        }
    }

    /// Spawns this future for asynchronous execution.
    ///
    /// Returns a `SpawnHandle` that can be used to attach callbacks.
    /// If dropped without attaching any callbacks, executes as fire-and-forget.
    ///
    /// # Examples
    ///
    /// ```ignore
    /// // Fire-and-forget
    /// future.spawn();
    ///
    /// // With on_result callback
    /// future.spawn().on_result(client.component.callbacks.my_callback);
    ///
    /// // With separate success/error callbacks
    /// future.spawn()
    ///     .on_error(client.component.callbacks.error_handler)
    ///     .on_success(client.component.callbacks.success_handler);
    /// ```
    pub fn spawn(self) -> SpawnHandle<T, Args> {
        SpawnHandle::new(self.target, self.entry_point, self.input, self.options)
    }
}

impl<T, Args> Future for ComponentCallFuture<T, Args>
where
    T: BorshDeserialize,
{
    type Output = CallbackResult<T>;

    fn poll(
        self: core::pin::Pin<&mut Self>,
        _cx: &mut core::task::Context<'_>,
    ) -> core::task::Poll<Self::Output> {
        let next_step = ecalls::types::NextExecutionStep::AsyncRequest {
            component_call: ComponentCall::new(self.target, &self.entry_point, self.input.clone())
                .with_options(self.options.clone()),
        };

        let result = ExecutionContext::yield_execution(next_step).map_err(|e| {
            let msg = alloc::format!("Ecall failed: {e:?}");
            GvmError::EcallError(GvmErrorDetails::with_code(e as u16, "EcallError", msg))
        })?;

        // Return GvmError directly - caller must use .into() or .map_err() to convert to GenieError
        let bytes = result?;

        let deserialized = borsh::from_slice(&bytes).map_err(|e| {
            GvmError::DeserializationError(GvmErrorDetails::new(
                "DeserializationError",
                alloc::format!("{e:?}"),
            ))
        });

        core::task::Poll::Ready(deserialized)
    }
}

/// Internal base holding common spawn data.
struct SpawnData {
    target: GvmComponentId,
    entry_point: String,
    input: Vec<u8>,
    options: CallOptions,
}

struct SpawnBase<T, Args> {
    target: Option<GvmComponentId>,
    entry_point: Option<String>,
    input: Option<Vec<u8>>,
    options: CallOptions,
    _phantom: PhantomData<fn(Args) -> T>,
}

impl<T, Args> SpawnBase<T, Args> {
    fn new(
        target: GvmComponentId,
        entry_point: String,
        input: Vec<u8>,
        options: CallOptions,
    ) -> Self {
        Self {
            target: Some(target),
            entry_point: Some(entry_point),
            input: Some(input),
            options,
            _phantom: PhantomData,
        }
    }

    fn empty() -> Self {
        Self {
            target: None,
            entry_point: None,
            input: None,
            options: CallOptions::new(),
            _phantom: PhantomData,
        }
    }

    fn take(&mut self) -> Option<SpawnData> {
        match (
            self.target.take(),
            self.entry_point.take(),
            self.input.take(),
        ) {
            (Some(t), Some(e), Some(i)) => Some(SpawnData {
                target: t,
                entry_point: e,
                input: i,
                options: core::mem::take(&mut self.options),
            }),
            _ => None,
        }
    }

    fn spawn_with(&mut self, spec: SpawnCallbackSpec) {
        if let Some(spawn_data) = self.take() {
            Async::spawn(
                spawn_data.target,
                spawn_data.entry_point,
                spawn_data.input,
                spec,
                spawn_data.options,
            );
        }
    }
}

/// A handle to a spawned component call that enables fluent callback configuration.
///
/// Created by calling `spawn()` on a `ComponentCallFuture`. Provides methods to
/// attach callbacks that execute when the spawned call completes.
///
/// If dropped without calling any callback method, executes as fire-and-forget.
///
/// # Type-State Pattern
///
/// This type uses the type-state pattern to enforce valid callback configurations:
/// - `on_result` is mutually exclusive with `on_success`/`on_error`
/// - `on_success` and `on_error` can be combined in any order
/// - Each callback method can only be called once
///
/// # Type Parameters
///
/// * `T` - The return type of the spawned function
/// * `Args` - A tuple of the argument types passed to the spawned function.
///   Callbacks must have matching argument types after their first parameter.
pub struct SpawnHandle<T, Args = ()>(SpawnBase<T, Args>);

impl<T, Args> SpawnHandle<T, Args> {
    fn new(
        target: GvmComponentId,
        entry_point: String,
        input: Vec<u8>,
        options: CallOptions,
    ) -> Self {
        Self(SpawnBase::new(target, entry_point, input, options))
    }

    /// Attaches a single callback that receives the raw result (success or error).
    ///
    /// The callback will be invoked with `CallbackResult<T>` where T matches the return type
    /// of the spawned function. The compiler will enforce that the callback signature
    /// matches both the return type AND the argument types.
    ///
    /// This is mutually exclusive with `on_success` and `on_error`.
    pub fn on_result(mut self, callback: TypedOnResultCallback<T, Args>) {
        self.0
            .spawn_with(SpawnCallbackSpec::Simple(callback.entry_point.0.into()));
    }

    /// Attaches an error callback and returns a handle to attach a success callback.
    ///
    /// The error callback will be invoked with `GvmError` if the spawned call fails.
    /// The compiler will enforce that the callback's argument types match.
    pub fn on_error(
        mut self,
        callback: TypedOnErrorCallback<Args>,
    ) -> SpawnHandleWithError<T, Args> {
        let Some(spawn_data) = self.0.take() else {
            debug_assert!(
                false,
                "SpawnHandle already consumed - this is a library bug"
            );
            return SpawnHandleWithError {
                base: SpawnBase::empty(),
                error_callback: callback.entry_point.0.into(),
            };
        };
        SpawnHandleWithError {
            base: SpawnBase::new(
                spawn_data.target,
                spawn_data.entry_point,
                spawn_data.input,
                spawn_data.options,
            ),
            error_callback: callback.entry_point.0.into(),
        }
    }

    /// Attaches a success callback and returns a handle to attach an error callback.
    ///
    /// The success callback will be invoked with the deserialized result value of type T
    /// if the spawned call succeeds. The compiler will enforce that the callback signature
    /// matches both the return type AND the argument types.
    pub fn on_success(
        mut self,
        callback: TypedOnSuccessCallback<T, Args>,
    ) -> SpawnHandleWithSuccess<T, Args> {
        let Some(spawn_data) = self.0.take() else {
            debug_assert!(
                false,
                "SpawnHandle already consumed - this is a library bug"
            );
            return SpawnHandleWithSuccess {
                base: SpawnBase::empty(),
                success_callback: callback.entry_point.0.into(),
            };
        };
        SpawnHandleWithSuccess {
            base: SpawnBase::new(
                spawn_data.target,
                spawn_data.entry_point,
                spawn_data.input,
                spawn_data.options,
            ),
            success_callback: callback.entry_point.0.into(),
        }
    }
}

impl<T, Args> Drop for SpawnHandle<T, Args> {
    fn drop(&mut self) {
        // If a callback method (on_result/on_success/on_error) was called, take() already
        // consumed the data and spawn_with becomes a no-op. Otherwise, spawn fire-and-forget.
        self.0.spawn_with(SpawnCallbackSpec::None);
    }
}

/// A spawn handle with an error callback already attached.
///
/// Can only attach a success callback via `on_success()`.
/// If dropped without attaching a success callback, executes with error callback only.
pub struct SpawnHandleWithError<T, Args = ()> {
    base: SpawnBase<T, Args>,
    error_callback: String,
}

impl<T, Args> SpawnHandleWithError<T, Args> {
    /// Attaches a success callback, completing the callback configuration.
    pub fn on_success(mut self, callback: TypedOnSuccessCallback<T, Args>) {
        self.base.spawn_with(SpawnCallbackSpec::ResultBased {
            success: Some(callback.entry_point.0.into()),
            error: Some(core::mem::take(&mut self.error_callback)),
        });
    }
}

impl<T, Args> Drop for SpawnHandleWithError<T, Args> {
    fn drop(&mut self) {
        self.base.spawn_with(SpawnCallbackSpec::ResultBased {
            success: None,
            error: Some(core::mem::take(&mut self.error_callback)),
        });
    }
}

/// A spawn handle with a success callback already attached.
///
/// Can only attach an error callback via `on_error()`.
/// If dropped without attaching an error callback, executes with success callback only.
pub struct SpawnHandleWithSuccess<T, Args = ()> {
    base: SpawnBase<T, Args>,
    success_callback: String,
}

impl<T, Args> SpawnHandleWithSuccess<T, Args> {
    /// Attaches an error callback, completing the callback configuration.
    pub fn on_error(mut self, callback: TypedOnErrorCallback<Args>) {
        self.base.spawn_with(SpawnCallbackSpec::ResultBased {
            success: Some(core::mem::take(&mut self.success_callback)),
            error: Some(callback.entry_point.0.into()),
        });
    }
}

impl<T, Args> Drop for SpawnHandleWithSuccess<T, Args> {
    fn drop(&mut self) {
        self.base.spawn_with(SpawnCallbackSpec::ResultBased {
            success: Some(core::mem::take(&mut self.success_callback)),
            error: None,
        });
    }
}

/// Async operations manager providing convenient methods for asynchronous operations.
pub struct Async;

impl Async {
    /// Spawns an asynchronous component call to be executed by the runtime.
    ///
    /// # Arguments
    /// * `target` - The target component to call
    /// * `entry_point` - The entry point function name
    /// * `input` - Serialized input parameters
    /// * `callback` - Callback specification to execute when the call completes
    /// * `options` - Structured call options including delegated-access metadata
    fn spawn(
        target: GvmComponentId,
        entry_point: impl Into<String>,
        input: Vec<u8>,
        callback: SpawnCallbackSpec,
        options: CallOptions,
    ) {
        let entry_point_str = entry_point.into();
        let spawn_call = SpawnComponentCall {
            component_call: ComponentCall::new(target, &entry_point_str, input)
                .with_options(options),
            callback,
        };

        ExecutionContext::queue_spawn_component_call(spawn_call);
    }
}

/// Component operations struct providing convenient methods for component related operations.
pub struct Component;

impl Component {
    /// Returns the current operation context.
    ///
    /// The context contains:
    /// - `from`: Who initiated this call (a `CallerIdentity` - either a component or external signer)
    /// - `to`: The component currently executing (a `GvmComponentId`)
    ///
    /// # Important
    ///
    /// In a call chain like `Signer → A → B → C`, when running in component C:
    /// - `from` is component B (the immediate caller), **not** the original signer
    /// - `to` is component C (the current component)
    ///
    /// # Example
    ///
    /// ```ignore
    /// let ctx = Component::current_operation_context();
    ///
    /// // Who called us (component or external signer)
    /// let caller: CallerIdentity = ctx.from;
    ///
    /// // The current component (where this code is running)
    /// let current_component: GvmComponentId = ctx.to;
    ///
    /// // Get the root component of the current contract
    /// let root_id = ctx.to.root_component_id();
    /// ```
    pub fn current_operation_context() -> CurrentOperationContext {
        let execution_metadata = ExecutionContext::const_execution_metadata();
        let from = execution_metadata.origin;
        let to = execution_metadata.gvm_component_info;
        CurrentOperationContext::new(from, to, Permissions::All)
    }

    /// Checks if a component belongs to the same entity as the current component.
    ///
    /// # Arguments
    /// * `component_id` - The component ID to check
    ///
    /// # Returns
    /// `true` if the component belongs to the same entity, `false` otherwise.
    pub fn is_same_entity(component_id: &GvmComponentId) -> bool {
        let caller = Component::current_operation_context();
        caller.to.component_entity_id() == component_id.component_entity_id()
    }

    /// Checks if a component belongs to the same system as the current component.
    ///
    /// # Arguments
    /// * `component_id` - The component ID to check
    ///
    /// # Returns
    /// `Ok(())` if the component belongs to the same contract, `error` otherwise.
    ///
    /// Errors:
    /// - Contract id mismatch
    pub fn ensure_same_contract(component_id: &GvmComponentId) -> Result<()> {
        let caller = Component::current_operation_context();
        crate::ensure!(
            caller.to.header().contract() == component_id.header().contract(),
            GenieError::SystemMismatch {
                caller: *caller.to.header().contract(),
                callee: *component_id.header().contract(),
            }
        );
        Ok(())
    }

    /// Gets the owner of the current component, if one exists.
    ///
    /// The owner is the `ComponentOwner` that owns/controls
    /// this component. This can be either:
    /// - `ComponentOwner::Signer(signer)` - owned by an external wallet/user
    /// - `ComponentOwner::Component(component_id)` - owned by another component
    /// - `ComponentOwner::Canonical` - canonically owned by the entity-matching signer
    ///
    /// # Returns
    /// `Some(ComponentOwner)` of the owning entity, or `None` if the component
    /// has no owner.
    pub fn get_owner() -> Option<ComponentOwner> {
        ExecutionContext::const_execution_metadata().owner.clone()
    }

    /// Returns the undefined entity ID carried by a GVM delivery error, if present.
    ///
    /// # Arguments
    ///
    /// * `error` - The delivery error to inspect
    ///
    /// # Returns
    ///
    /// Returns `Some(EntityId)` when `error` is `ExecutionError::UndefinedEntity`,
    /// otherwise returns `None`.
    pub fn undefined_entity_id(error: &GvmError) -> Option<EntityId> {
        match error.try_as::<ExecutionError>() {
            Some(ExecutionError::UndefinedEntity(entity_id)) => Some(entity_id),
            _ => None,
        }
    }

    /// Creates the expected entity when a delivery error is `UndefinedEntity`.
    ///
    /// # Arguments
    ///
    /// * `error` - The delivery error to inspect and potentially recover from
    /// * `entity_id` - The entity that should be created when `error` refers to it
    ///
    /// # Returns
    ///
    /// Returns `Ok(())` when `error` is `UndefinedEntity(entity_id)` and entity creation
    /// succeeds.
    ///
    /// # Errors
    ///
    /// Returns the original `error` unchanged when it is not
    /// `UndefinedEntity(entity_id)`. Returns an entity-creation error when the
    /// entity should be created but creation fails.
    pub async fn create_undefined_entity_if_needed(
        error: GvmError,
        entity_id: EntityId,
    ) -> GvmResult<()> {
        match Self::undefined_entity_id(&error) {
            Some(undefined_entity_id) if undefined_entity_id == entity_id => {
                Self::create_entity_with_id(entity_id)
                    .await
                    .map_err(GvmError::from)?;
                Ok(())
            }
            _ => Err(error),
        }
    }

    /// Creates a new empty entity on the blockchain.
    ///
    /// The entity is created without any components installed. Components can be
    /// installed separately by calling the appropriate install methods on the
    /// returned EntityId.
    ///
    /// # Arguments
    /// * `owner` - The owner of the newly created entity. Use:
    ///   - `GvmOrigin::Component(component_id)` for component-owned entities
    ///   - `GvmOrigin::Signer(signer)` for user/wallet-owned entities
    ///
    /// # Returns
    /// The `EntityId` of the newly created entity.
    ///
    /// # Errors
    /// Returns an error if entity creation fails, if there are insufficient
    /// resources, or if the caller lacks permission to create entities.
    pub async fn create_new_entity(owner: DefaultGvmOrigin) -> Result<EntityId> {
        let me = Component::current_operation_context().to;
        let my_entity = *me.component_entity_id();

        // Build GvmComponentId for the Account (component index 0) of our entity
        let account_id = GvmComponentId::account_for(my_entity);

        let input = borsh::to_vec(&owner).map_err(|e| {
            GenieError::SerializationError(alloc::format!("Failed to serialize owner: {e:?}"))
        })?;

        let future: ComponentCallFuture<EntityId> =
            ComponentCallFuture::new(account_id, ecalls::types::ACCOUNT_CREATE_ENTITY_FUNC, input);

        // Convert GvmError to GenieError using From impl
        future.await.map_err(Into::into)
    }

    /// Creates a new entity at a specific entity ID.
    ///
    /// The created entity's account is canonically owned by that entity's signer.
    ///
    /// # Arguments
    ///
    /// * `entity_id` - The entity ID to create
    ///
    /// # Returns
    ///
    /// The entity ID of the newly created entity.
    ///
    /// # Errors
    /// Returns an error if entity creation fails or if the caller lacks permission.
    pub async fn create_entity_with_id(entity_id: EntityId) -> Result<EntityId> {
        let me = Component::current_operation_context().to;
        let my_entity = *me.component_entity_id();

        let account_id = GvmComponentId::account_for(my_entity);

        let input = borsh::to_vec(&entity_id).map_err(|e| {
            GenieError::SerializationError(alloc::format!("Failed to serialize entity_id: {e:?}"))
        })?;

        let future: ComponentCallFuture<EntityId> = ComponentCallFuture::new(
            account_id,
            ecalls::types::ACCOUNT_CREATE_ENTITY_WITH_ID_FUNC,
            input,
        );

        future.await.map_err(Into::into)
    }

    /// Sets a default route for component routing.
    ///
    /// This creates a mapping from `(route_to.contract, current_component_index)` to `route_to`,
    /// where `current_component_index` is derived from `*me.header().index()` for the caller.
    /// When a caller targets its own component index with a mismatched contract, this route
    /// will be used to resolve the actual component to call.
    ///
    /// The route always targets the current component. Both that component and `route_to`
    /// must be within the same entity.
    ///
    /// # Arguments
    ///
    /// * `route_to` - The component to route calls to. Must be in the same entity as the caller.
    ///   The contract is extracted from this component's header.
    ///
    /// # Returns
    ///
    /// `Ok(())` on success.
    ///
    /// # Errors
    ///
    /// * Returns `InvalidInput` if `route_to` is from a different entity than the caller.
    /// * Returns an error if the storage operation fails or if the caller lacks
    ///   permission to set routes on the current component.
    ///
    /// # Access Control
    ///
    /// This function can only be called by a component that has Owner or Private
    /// permission on itself. The targeted component index is always the caller's
    /// own `*me.header().index()`.
    pub async fn set_default_route(route_to: GvmComponentId) -> Result<()> {
        let me = Component::current_operation_context().to;
        let my_entity = *me.component_entity_id();

        let route_to_entity = *route_to.component_entity_id();
        if route_to_entity != my_entity {
            return Err(GenieError::InvalidInput(alloc::format!(
                "route_to must be in the same entity as the caller: caller entity={my_entity:?}, route_to entity={route_to_entity:?}"
            )));
        }

        let gvm_contract = *route_to.header().contract();
        let targeted = *me.header().index();
        let resolved_index = *route_to.header().index();

        let account_id = GvmComponentId::account_for(my_entity);

        let input = borsh::to_vec(&(gvm_contract, targeted, resolved_index)).map_err(|e| {
            GenieError::SerializationError(alloc::format!(
                "Failed to serialize set_default_route params: {e:?}"
            ))
        })?;

        let future: ComponentCallFuture<()> = ComponentCallFuture::new(
            account_id,
            ecalls::types::ACCOUNT_SET_DEFAULT_ROUTE_FUNC,
            input,
        );

        future.await.map_err(Into::into)
    }

    /// Gets the default route for the given contract on the current component.
    ///
    /// # Arguments
    ///
    /// * `gvm_contract` - The contract to look up for the caller's current component index
    /// # Returns
    ///
    /// * `Ok(Some(GvmComponentIndex))` if a route exists for `(*me.header().index(), gvm_contract)`
    /// * `Ok(None)` if no route is defined
    ///
    /// # Errors
    ///
    /// Returns an error if the storage operation fails.
    pub async fn get_default_route(
        gvm_contract: crate::GvmContract,
    ) -> Result<Option<ecalls::types::GvmComponentIndex>> {
        let me = Component::current_operation_context().to;
        let my_entity = *me.component_entity_id();

        let targeted = *me.header().index();

        let account_id = GvmComponentId::account_for(my_entity);

        let input = borsh::to_vec(&(gvm_contract, targeted)).map_err(|e| {
            GenieError::SerializationError(alloc::format!(
                "Failed to serialize get_default_route params: {e:?}"
            ))
        })?;

        let future: ComponentCallFuture<Option<ecalls::types::GvmComponentIndex>> =
            ComponentCallFuture::new(
                account_id,
                ecalls::types::ACCOUNT_GET_DEFAULT_ROUTE_FUNC,
                input,
            );

        future.await.map_err(Into::into)
    }

    /// Removes the default route for the given contract on the current component.
    ///
    /// After removal, requests with a mismatched contract will fail instead of
    /// being routed to a proxy component.
    ///
    /// # Arguments
    ///
    /// * `gvm_contract` - The contract whose route should be removed for the caller's
    ///   current component index
    /// # Returns
    ///
    /// `Ok(())` on success.
    ///
    /// # Errors
    ///
    /// Returns an error if the storage operation fails or if the caller lacks
    /// permission to remove routes on the current component.
    ///
    /// # Access Control
    ///
    /// This function can only be called on the caller's own component index,
    /// derived from `*me.header().index()`.
    pub async fn remove_default_route(gvm_contract: crate::GvmContract) -> Result<()> {
        let me = Component::current_operation_context().to;
        let my_entity = *me.component_entity_id();

        let targeted = *me.header().index();

        let account_id = GvmComponentId::account_for(my_entity);

        let input = borsh::to_vec(&(gvm_contract, targeted)).map_err(|e| {
            GenieError::SerializationError(alloc::format!(
                "Failed to serialize remove_default_route params: {e:?}"
            ))
        })?;

        let future: ComponentCallFuture<()> = ComponentCallFuture::new(
            account_id,
            ecalls::types::ACCOUNT_REMOVE_DEFAULT_ROUTE_FUNC,
            input,
        );

        future.await.map_err(Into::into)
    }

    /// Changes the owner of a component to a new component.
    ///
    /// # Arguments
    /// * `component_id` - The component whose ownership to change
    /// * `new_owner` - The component that will become the new owner
    ///
    /// # Errors
    /// Returns an error if the ownership change fails, if there are insufficient
    /// permissions, or if the new owner is invalid.
    pub fn change_owner(_component_id: GvmComponentId, _new_owner: GvmComponentId) -> Result<()> {
        todo!("change_owner not implemented")
    }

    /// Deletes a component from the system.
    ///
    /// # Arguments
    /// * `component_id` - The component to delete
    ///
    /// # Errors
    /// Returns an error if the deletion fails, if the component doesn't exist,
    /// or if there are insufficient permissions to delete the component.
    pub fn delete_component(_component_id: GvmComponentId) -> Result<()> {
        todo!("delete_component not implemented")
    }
}

/// Trait for typed events that can be emitted with structured data.
///
/// This trait is automatically implemented by the `#[event_type]` attribute macro.
/// It provides the event name used for ABI matching and deserialization.
pub trait EventTypeName: BorshSerialize {
    /// Returns the static event type name used for ABI matching.
    fn event_type_name() -> &'static str;

    /// Emits this event instance (trait method).
    ///
    /// Prefer using the inherent `event.emit()` method generated by `#[event_type]`.
    ///
    /// # Panics
    ///
    /// Panics if Borsh serialization fails (should not happen with valid types).
    fn emit(&self)
    where
        Self: Sized,
    {
        Event::emit(self);
    }
}

/// Event operations manager providing convenient methods for event related operations.
///
/// This is a namespace struct for static event emission methods.
/// It cannot be instantiated directly.
pub struct Event {
    /// Private field to prevent instantiation
    _private: (),
}

impl Event {
    /// Emits a typed event with structured data.
    ///
    /// The event name is derived from the type's `#[event_type]` attribute,
    /// and the data is Borsh-serialized for deserialization by RPC clients.
    ///
    /// **Prefer using the inherent `event.emit()` method instead of this function.**
    /// The inherent method is more idiomatic and doesn't require any imports.
    ///
    /// # Arguments
    ///
    /// * `event` - The event struct to emit, must implement `EventTypeName` (via `#[event_type]`)
    ///
    /// # Panics
    ///
    /// Panics if Borsh serialization fails (should not happen with valid types).
    ///
    /// # Example
    ///
    /// ```ignore
    /// #[event_type]
    /// pub struct TokenTransferred {
    ///     pub from: Address,
    ///     pub to: Address,
    ///     pub amount: u64,
    /// }
    ///
    /// // Preferred: inherent method (no import needed)
    /// TokenTransferred { from, to, amount }.emit();
    ///
    /// // Also valid: static function
    /// Event::emit(&TokenTransferred { from, to, amount });
    /// ```
    pub fn emit<T: EventTypeName>(event: &T) {
        let data = borsh::to_vec(event).expect("Event serialization should not fail");
        let event_name = T::event_type_name();
        let user_event = UserEvent::new(event_name.to_string(), data);
        ExecutionContext::emit_event(user_event);
    }
}

/// Event operations manager providing convenient methods for event related operations.
pub struct Debug;

impl Debug {
    /// Logs a debug message.
    ///
    /// # Arguments
    /// * `message` - The message to log for debugging, must implement `core::fmt::Display`
    pub fn log<T: fmt::Display>(message: T) {
        let message_str = message.to_string();
        ExecutionContext::debug_message(&message_str);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ecalls::types::SameEntityComponentCall;
    use vm_primitives::VmComponentIndex;
    use vm_primitives::gvm::{
        ComponentTypeIndex, ContractVersion, GvmComponentCodeId, GvmComponentHeader,
        GvmComponentIndex, GvmContract, GvmPushIndex,
    };
    use vm_primitives::{
        AbacAttribute, AbacAttributes, GrantScope, UserDelegatedAccessModifier,
        UserDelegatedAccessModifierContainer, UserOperationMetadata,
    };

    struct ScopeWrapper(GvmComponentId);

    impl DelegatedAccessScopeTarget for ScopeWrapper {
        fn delegated_access_scope_target(&self) -> GvmComponentId {
            self.0
        }
    }

    fn make_entity_id(byte: u8) -> EntityId {
        let mut bytes = [0u8; 32];
        bytes[0] = byte;
        EntityId::from_bytes(bytes)
    }

    fn make_component_id(entity_byte: u8, index: u32) -> GvmComponentId {
        let entity_id = make_entity_id(entity_byte);
        let root = GvmContract::new(entity_id, GvmComponentIndex::default());
        let code_id =
            GvmComponentCodeId::new(entity_id, GvmPushIndex::new(0), ComponentTypeIndex::new(0));

        GvmComponentId::new(
            entity_id,
            GvmComponentHeader::builder()
                .version(ContractVersion::LATEST)
                .index(GvmComponentIndex::specified(VmComponentIndex::new(index)))
                .contract(root)
                .component_code_id(code_id)
                .build(),
        )
    }

    #[test]
    fn call_options_builds_delegated_owner_access_metadata() {
        let target = make_component_id(1, 1);
        let scope = make_component_id(2, 2);

        let options =
            CallOptions::new().with_delegated_owner(DefaultGvmOrigin::Component(target), scope);

        let grant = options
            .metadata()
            .and_then(|metadata| metadata.delegated_access())
            .and_then(|delegated_access| delegated_access.iter().next())
            .expect("delegated access grant");

        assert_eq!(grant.grantee(), &DefaultGvmOrigin::Component(target));
        assert_eq!(grant.grant_scope(), &GrantScope::Specific(scope));
        assert_eq!(
            grant.granted_attributes(),
            AbacAttributes::from_single(AbacAttribute::Owner)
        );
    }

    #[test]
    fn call_options_merges_multiple_delegated_access_entries() {
        let target = make_component_id(1, 1);
        let scope_a = make_component_id(2, 2);
        let scope_b = make_component_id(3, 3);

        let options = CallOptions::new()
            .with_delegated_owner(DefaultGvmOrigin::Component(target), scope_a)
            .with_delegated_owner(DefaultGvmOrigin::Component(target), scope_b);

        assert_eq!(
            options
                .metadata()
                .and_then(|metadata| metadata.delegated_access())
                .map(|delegated_access| delegated_access.len()),
            Some(2)
        );
    }

    #[test]
    fn component_call_future_with_options_merges_router_seeded_metadata() {
        let target = make_component_id(1, 1);
        let scope_a = make_component_id(2, 2);
        let scope_b = make_component_id(3, 3);
        let extra_metadata = UserOperationMetadata::default().with_delegated_access(
            UserDelegatedAccessModifierContainer::from_single(UserDelegatedAccessModifier::new(
                DefaultGvmOrigin::Component(target),
                GrantScope::Specific(scope_b),
                AbacAttributes::from_single(AbacAttribute::Owner),
            )),
        );

        let future = ComponentCallFuture::<(), ()>::new(target, "entry", Vec::new())
            .with_options(
                CallOptions::new()
                    .with_delegated_owner(DefaultGvmOrigin::Component(target), scope_a),
            )
            .with_options(extra_metadata.into());

        assert_eq!(
            future
                .options
                .metadata()
                .and_then(|metadata| metadata.delegated_access())
                .map(|delegated_access| delegated_access.len()),
            Some(2)
        );
    }

    #[test]
    fn delegated_access_scope_target_supports_custom_wrapper_types() {
        let target = make_component_id(1, 1);
        let scope = ScopeWrapper(make_component_id(2, 2));

        let options =
            CallOptions::new().with_delegated_owner(DefaultGvmOrigin::Component(target), scope);

        let grant = options
            .metadata()
            .and_then(|metadata| metadata.delegated_access())
            .and_then(|delegated_access| delegated_access.iter().next())
            .expect("delegated access grant");

        assert_eq!(
            grant.grant_scope(),
            &GrantScope::Specific(make_component_id(2, 2))
        );
    }

    #[test]
    fn same_entity_component_call_with_options_merges_metadata() {
        let target = make_component_id(1, 1);
        let scope_a = make_component_id(2, 2);
        let scope_b = make_component_id(3, 3);
        let component_header = *target.header();

        let component_call = SameEntityComponentCall::new(component_header, "entry", Vec::new())
            .with_options(
                UserOperationMetadata::default()
                    .with_delegated_access(UserDelegatedAccessModifierContainer::from_single(
                        UserDelegatedAccessModifier::new(
                            DefaultGvmOrigin::Component(target),
                            GrantScope::Specific(scope_a),
                            AbacAttributes::from_single(AbacAttribute::Owner),
                        ),
                    ))
                    .into(),
            );

        let options =
            CallOptions::new().with_delegated_owner(DefaultGvmOrigin::Component(target), scope_b);
        let configured_call = component_call.with_options(options);

        assert_eq!(
            configured_call
                .metadata
                .as_ref()
                .and_then(|metadata| metadata.delegated_access())
                .map(|delegated_access| delegated_access.len()),
            Some(2)
        );
    }
}
