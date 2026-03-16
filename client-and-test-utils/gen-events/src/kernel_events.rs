//! Kernel event types for GVM execution results.
//!
//! These types are emitted during contract execution and carried in
//! `EventType::GvmKernel` events.

use bon::Builder;
use borsh::{BorshDeserialize, BorshSerialize};
use ecalls::types::{ComponentCallResult, NextExecutionStepDiscriminant};
use gen_errors::gvm_error::{GvmError, GvmErrorDetails};
use serde::{Deserialize, Serialize};
use strum_macros::{AsRefStr, EnumDiscriminants};
use vm_primitives::GasAmount;
use vm_primitives::UniqueExecutionId;
use vm_primitives::gvm::{
    DefaultGvmOrigin, GvmComponentId, GvmComponentIndex, TRUNCATED_DATA, VmBytes,
};

/// Creates a truncated version of a `GvmError` for when the event exceeds size limits.
///
/// Preserves the error variant and key fields (code, name) while replacing potentially
/// large data (msg, serialized_data) with truncation markers.
fn truncate_gvm_error(err: &GvmError) -> GvmError {
    let truncated_msg = String::from_utf8_lossy(TRUNCATED_DATA).to_string();
    let truncated_details = GvmErrorDetails {
        code: err.details().code,
        name: err.details().name.clone(),
        msg: truncated_msg,
        serialized_data: None,
    };
    match err {
        GvmError::KernelError(_) => GvmError::KernelError(truncated_details),
        GvmError::ExecutionError(_) => GvmError::ExecutionError(truncated_details),
        GvmError::EcallError(_) => GvmError::EcallError(truncated_details),
        GvmError::DeserializationError(_) => GvmError::DeserializationError(truncated_details),
        GvmError::OutOfGas(_) => GvmError::OutOfGas(truncated_details),
    }
}

/// Data for [`KernelEvent::AsyncEntrypointCallResult`] and [`KernelEvent::SyncEntrypointCallResult`].
#[derive(Debug, BorshSerialize, BorshDeserialize, PartialEq, Eq, Clone, Serialize, Deserialize)]
pub struct EntrypointCallResultData {
    execution_id: UniqueExecutionId,
    call_result: ComponentCallResult,
}

impl EntrypointCallResultData {
    /// Creates a new `EntrypointCallResultData`.
    pub fn new(execution_id: UniqueExecutionId, call_result: ComponentCallResult) -> Self {
        Self {
            execution_id,
            call_result,
        }
    }

    /// Returns the execution ID.
    pub fn execution_id(&self) -> UniqueExecutionId {
        self.execution_id
    }

    /// Returns a reference to the call result.
    pub fn call_result(&self) -> &ComponentCallResult {
        &self.call_result
    }

    /// Consumes self and returns the execution ID and call result.
    pub fn into_parts(self) -> (UniqueExecutionId, ComponentCallResult) {
        (self.execution_id, self.call_result)
    }

    /// Returns a truncated version of this data for when the event exceeds size limits.
    ///
    /// The call_result payload is replaced with a truncation marker while preserving the
    /// Ok/Err variant to maintain success/failure semantics.
    ///
    /// Consumes self to avoid unnecessary allocations.
    pub fn truncated(self) -> Self {
        let call_result = match self.call_result {
            ComponentCallResult::Ok(_) => {
                ComponentCallResult::Ok(VmBytes::from_static(TRUNCATED_DATA))
            }
            ComponentCallResult::Err(err) => ComponentCallResult::Err(truncate_gvm_error(&err)),
        };
        Self {
            execution_id: self.execution_id,
            call_result,
        }
    }
}

/// Data for [`KernelEvent::AsyncEntrypointCall`] and [`KernelEvent::SyncEntrypointCall`].
#[derive(
    Debug, BorshSerialize, BorshDeserialize, PartialEq, Eq, Clone, Builder, Serialize, Deserialize,
)]
pub struct EntrypointCallData {
    execution_id: UniqueExecutionId,
    entrypoint_name: String,
    callee: GvmComponentId,
    arguments: VmBytes,
    caller: DefaultGvmOrigin,
}

impl EntrypointCallData {
    /// Returns the execution ID.
    pub fn execution_id(&self) -> UniqueExecutionId {
        self.execution_id
    }

    /// Returns the entrypoint name.
    pub fn entrypoint_name(&self) -> &str {
        &self.entrypoint_name
    }

    /// Returns the callee component ID.
    pub fn callee(&self) -> GvmComponentId {
        self.callee
    }

    /// Returns the caller origin.
    pub fn caller(&self) -> DefaultGvmOrigin {
        self.caller
    }

    /// Returns the arguments.
    pub fn arguments(&self) -> &[u8] {
        self.arguments.as_ref()
    }

    /// Returns a truncated version of this data for when the event exceeds size limits.
    ///
    /// The arguments are replaced with a truncation marker.
    pub fn truncated(self) -> Self {
        Self {
            execution_id: self.execution_id,
            entrypoint_name: self.entrypoint_name,
            callee: self.callee,
            arguments: VmBytes::from_static(TRUNCATED_DATA),
            caller: self.caller,
        }
    }
}

/// Data for [`KernelEvent::CallRouted`].
#[derive(
    Debug, BorshSerialize, BorshDeserialize, PartialEq, Eq, Clone, Builder, Serialize, Deserialize,
)]
pub struct CallRoutedData {
    execution_id: UniqueExecutionId,
    endpoint_name: String,
    original_callee: GvmComponentId,
    routed_to_component_index: GvmComponentIndex,
}

impl CallRoutedData {
    /// Returns the execution ID.
    pub fn execution_id(&self) -> &UniqueExecutionId {
        &self.execution_id
    }

    /// Returns the endpoint name.
    pub fn endpoint_name(&self) -> &str {
        &self.endpoint_name
    }

    /// Returns the original callee component ID.
    pub fn original_callee(&self) -> &GvmComponentId {
        &self.original_callee
    }

    /// Returns the component index the call was routed to.
    pub fn routed_to_component_index(&self) -> &GvmComponentIndex {
        &self.routed_to_component_index
    }

    /// Returns a truncated version of this data for when the event exceeds size limits.
    ///
    /// CallRoutedData has only small fixed-size fields, so truncation returns self unchanged.
    pub fn truncated(self) -> Self {
        self
    }
}

/// Data for [`KernelEvent::ExecutionYield`].
#[derive(Debug, BorshSerialize, BorshDeserialize, PartialEq, Eq, Clone, Serialize, Deserialize)]
pub struct ExecutionYieldData {
    pub execution_id: UniqueExecutionId,
    pub gas_used: GasAmount,
    pub next_step: NextExecutionStepDiscriminant,
}

impl ExecutionYieldData {
    /// Returns a truncated version of this data for when the event exceeds size limits.
    ///
    /// Note: ExecutionYieldData contains only fixed-size fields and is unlikely to exceed limits.
    /// Consumes self and returns unchanged since there's nothing to truncate.
    pub fn truncated(self) -> Self {
        self
    }
}

/// Kernel event variants for GVM execution results.
///
/// Each variant produces `EventType::GvmKernel` and its name is the variant name.
///
/// Explicit discriminants ensure forward compatibility - new variants can be added
/// without breaking existing serialized data.
///
/// The `EnumDiscriminants` derive creates [`KernelEventKind`], a simple enum without
/// data that can be used for matching event names without constructing full events.
#[derive(
    Debug,
    BorshSerialize,
    BorshDeserialize,
    PartialEq,
    Eq,
    Clone,
    AsRefStr,
    EnumDiscriminants,
    Serialize,
    Deserialize,
)]
#[strum_discriminants(name(KernelEventKind))]
#[strum_discriminants(derive(AsRefStr))]
#[strum_discriminants(vis(pub))]
#[repr(u8)]
#[borsh(use_discriminant = true)]
#[non_exhaustive]
pub enum KernelEvent {
    /// Kernel event containing a result from an async entrypoint call.
    AsyncEntrypointCallResult(Box<EntrypointCallResultData>) = 0,
    /// Kernel event containing a result from a sync entrypoint call.
    SyncEntrypointCallResult(Box<EntrypointCallResultData>) = 1,
    /// Emitted when an async entrypoint is invoked (after access checks pass).
    AsyncEntrypointCall(Box<EntrypointCallData>) = 2,
    /// Emitted when a call is redirected via default route.
    CallRouted(Box<CallRoutedData>) = 3,
    /// Emitted on each execution yield with gas consumed.
    ExecutionYield(Box<ExecutionYieldData>) = 4,
    /// Emitted when a sync entrypoint is invoked (after access checks pass).
    SyncEntrypointCall(Box<EntrypointCallData>) = 5,
}

impl KernelEvent {
    /// Returns the event name for this kernel event (the variant name).
    pub fn event_name(&self) -> &str {
        self.as_ref()
    }

    /// Creates an `AsyncEntrypointCallResult` kernel event.
    pub fn async_entrypoint_call_result(
        execution_id: UniqueExecutionId,
        call_result: ComponentCallResult,
    ) -> Self {
        Self::AsyncEntrypointCallResult(Box::new(EntrypointCallResultData::new(
            execution_id,
            call_result,
        )))
    }

    /// Creates a `SyncEntrypointCallResult` kernel event.
    pub fn sync_entrypoint_call_result(
        execution_id: UniqueExecutionId,
        call_result: ComponentCallResult,
    ) -> Self {
        Self::SyncEntrypointCallResult(Box::new(EntrypointCallResultData::new(
            execution_id,
            call_result,
        )))
    }

    /// Creates an `ExecutionYield` kernel event.
    pub fn execution_yield(
        execution_id: UniqueExecutionId,
        gas_used: GasAmount,
        next_step: NextExecutionStepDiscriminant,
    ) -> Self {
        Self::ExecutionYield(Box::new(ExecutionYieldData {
            execution_id,
            gas_used,
            next_step,
        }))
    }

    /// Returns a truncated version of this event for when it exceeds size limits.
    ///
    /// Each variant delegates to its inner data's truncate method.
    /// Consumes self to avoid unnecessary allocations.
    pub fn truncated(self) -> Self {
        match self {
            Self::AsyncEntrypointCallResult(data) => {
                Self::AsyncEntrypointCallResult(Box::new((*data).truncated()))
            }
            Self::SyncEntrypointCallResult(data) => {
                Self::SyncEntrypointCallResult(Box::new((*data).truncated()))
            }
            Self::AsyncEntrypointCall(data) => {
                Self::AsyncEntrypointCall(Box::new((*data).truncated()))
            }
            Self::SyncEntrypointCall(data) => {
                Self::SyncEntrypointCall(Box::new((*data).truncated()))
            }
            Self::CallRouted(data) => Self::CallRouted(Box::new((*data).truncated())),
            Self::ExecutionYield(data) => Self::ExecutionYield(Box::new((*data).truncated())),
        }
    }

    /// Returns the execution ID from any kernel event variant.
    pub fn execution_id(&self) -> UniqueExecutionId {
        match self {
            Self::AsyncEntrypointCallResult(data) | Self::SyncEntrypointCallResult(data) => {
                data.execution_id()
            }
            Self::AsyncEntrypointCall(data) | Self::SyncEntrypointCall(data) => data.execution_id(),
            Self::CallRouted(data) => *data.execution_id(),
            Self::ExecutionYield(data) => data.execution_id,
        }
    }

    /// Returns a reference to the `GvmComponentId` if the variant carries one.
    ///
    /// Only entrypoint call and call-routed variants contain a callee/original-callee
    /// component ID. Result and yield variants return `None`.
    pub fn gvm_component_id(&self) -> Option<&GvmComponentId> {
        match self {
            Self::AsyncEntrypointCall(data) | Self::SyncEntrypointCall(data) => Some(&data.callee),
            Self::CallRouted(data) => Some(&data.original_callee),
            Self::AsyncEntrypointCallResult(_)
            | Self::SyncEntrypointCallResult(_)
            | Self::ExecutionYield(_) => None,
        }
    }

    /// Returns `true` if this is an `ExecutionYield` with `Finish` as the next step,
    /// indicating the execution is complete and no further events will reference this
    /// execution ID.
    pub fn is_execution_finished(&self) -> bool {
        matches!(
            self,
            Self::ExecutionYield(data) if data.next_step == NextExecutionStepDiscriminant::Finish
        )
    }

    /// Returns a detailed display string for this event, suitable for logging.
    ///
    /// For entrypoint calls and `CallRouted`, includes the entrypoint name.
    /// For other variants, returns just the event name.
    pub fn display_detail(&self) -> String {
        match self {
            Self::AsyncEntrypointCall(data) => {
                format!("AsyncEntrypointCall(entrypoint={})", data.entrypoint_name())
            }
            Self::SyncEntrypointCall(data) => {
                format!("SyncEntrypointCall(entrypoint={})", data.entrypoint_name())
            }
            Self::CallRouted(data) => {
                format!("CallRouted(endpoint={})", data.endpoint_name())
            }
            _ => self.event_name().to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{from_str, to_string};
    use vm_primitives::{EntityId, H256, VmComponentIndex};

    fn test_execution_id() -> UniqueExecutionId {
        UniqueExecutionId::from(H256::from_bytes([1u8; 32]))
    }

    fn test_gvm_component_id() -> GvmComponentId {
        GvmComponentId::account_for(EntityId::from_u64(42))
    }

    fn make_async_entrypoint_call(
        exec_id: UniqueExecutionId,
        callee: GvmComponentId,
    ) -> KernelEvent {
        KernelEvent::AsyncEntrypointCall(Box::new(
            EntrypointCallData::builder()
                .execution_id(exec_id)
                .entrypoint_name("test_entry".to_owned())
                .callee(callee)
                .arguments(VmBytes::default())
                .caller(DefaultGvmOrigin::from(EntityId::from_u64(1)))
                .build(),
        ))
    }

    fn make_sync_entrypoint_call(
        exec_id: UniqueExecutionId,
        callee: GvmComponentId,
    ) -> KernelEvent {
        KernelEvent::SyncEntrypointCall(Box::new(
            EntrypointCallData::builder()
                .execution_id(exec_id)
                .entrypoint_name("sync_entry".to_owned())
                .callee(callee)
                .arguments(VmBytes::default())
                .caller(DefaultGvmOrigin::from(EntityId::from_u64(1)))
                .build(),
        ))
    }

    fn make_call_routed(exec_id: UniqueExecutionId, callee: GvmComponentId) -> KernelEvent {
        KernelEvent::CallRouted(Box::new(
            CallRoutedData::builder()
                .execution_id(exec_id)
                .endpoint_name("route_endpoint".to_owned())
                .original_callee(callee)
                .routed_to_component_index(GvmComponentIndex::specified(VmComponentIndex::new(1)))
                .build(),
        ))
    }

    #[test]
    fn kernel_event_json_roundtrip() {
        let execution_id = test_execution_id();
        let gas_used = GasAmount::new(1000);
        let next_step = NextExecutionStepDiscriminant::Finish;
        let event = KernelEvent::execution_yield(execution_id, gas_used, next_step);

        let json = to_string(&event).expect("serialize to JSON");
        let restored: KernelEvent = from_str(&json).expect("deserialize from JSON");
        assert_eq!(event, restored);
    }

    #[test]
    fn execution_id_returns_correct_id_for_all_variants() {
        let exec_id = test_execution_id();
        let component = test_gvm_component_id();

        let async_call = make_async_entrypoint_call(exec_id, component);
        assert_eq!(async_call.execution_id(), exec_id);

        let sync_call = make_sync_entrypoint_call(exec_id, component);
        assert_eq!(sync_call.execution_id(), exec_id);

        let routed = make_call_routed(exec_id, component);
        assert_eq!(routed.execution_id(), exec_id);

        let async_result = KernelEvent::async_entrypoint_call_result(
            exec_id,
            ComponentCallResult::Ok(vec![1, 2, 3].into()),
        );
        assert_eq!(async_result.execution_id(), exec_id);

        let sync_result = KernelEvent::sync_entrypoint_call_result(
            exec_id,
            ComponentCallResult::Ok(vec![4, 5, 6].into()),
        );
        assert_eq!(sync_result.execution_id(), exec_id);

        let yield_event = KernelEvent::execution_yield(
            exec_id,
            GasAmount::new(500),
            NextExecutionStepDiscriminant::Finish,
        );
        assert_eq!(yield_event.execution_id(), exec_id);
    }

    #[test]
    fn gvm_component_id_returns_some_for_call_variants() {
        let exec_id = test_execution_id();
        let component = test_gvm_component_id();

        let async_call = make_async_entrypoint_call(exec_id, component);
        assert_eq!(async_call.gvm_component_id(), Some(&component));

        let sync_call = make_sync_entrypoint_call(exec_id, component);
        assert_eq!(sync_call.gvm_component_id(), Some(&component));

        let routed = make_call_routed(exec_id, component);
        assert_eq!(routed.gvm_component_id(), Some(&component));
    }

    #[test]
    fn gvm_component_id_returns_none_for_result_and_yield_variants() {
        let exec_id = test_execution_id();

        let async_result = KernelEvent::async_entrypoint_call_result(
            exec_id,
            ComponentCallResult::Ok(vec![].into()),
        );
        assert!(async_result.gvm_component_id().is_none());

        let sync_result = KernelEvent::sync_entrypoint_call_result(
            exec_id,
            ComponentCallResult::Ok(vec![].into()),
        );
        assert!(sync_result.gvm_component_id().is_none());

        let yield_event = KernelEvent::execution_yield(
            exec_id,
            GasAmount::new(100),
            NextExecutionStepDiscriminant::Finish,
        );
        assert!(yield_event.gvm_component_id().is_none());
    }

    #[test]
    fn is_execution_finished_true_on_finish() {
        let exec_id = test_execution_id();
        let yield_finish = KernelEvent::execution_yield(
            exec_id,
            GasAmount::new(100),
            NextExecutionStepDiscriminant::Finish,
        );
        assert!(yield_finish.is_execution_finished());
    }

    #[test]
    fn is_execution_finished_false_for_non_finish_variants() {
        let exec_id = test_execution_id();
        let component = test_gvm_component_id();

        let yield_not_finish = KernelEvent::execution_yield(
            exec_id,
            GasAmount::new(100),
            NextExecutionStepDiscriminant::AsyncRequest,
        );
        assert!(!yield_not_finish.is_execution_finished());

        let async_call = make_async_entrypoint_call(exec_id, component);
        assert!(!async_call.is_execution_finished());

        let result = KernelEvent::async_entrypoint_call_result(
            exec_id,
            ComponentCallResult::Ok(vec![].into()),
        );
        assert!(!result.is_execution_finished());
    }
}
