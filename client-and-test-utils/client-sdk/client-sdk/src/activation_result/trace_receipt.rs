use core::marker::PhantomData;
use std::fmt::Debug;

use borsh::BorshDeserialize;
use gen_rpc_client::types::ActivationInfo;

use crate::ActivationReceipt;
use crate::RpcActivationId;
use crate::activation_result::find_activation_result_event;
use crate::collect_activation_tree_ok_bytes::collect_all_activations;
use crate::errors::{Result as SdkResult, SdkError, TracePollingError};
use crate::transport::Transport;

use super::TraceOutcome;
use super::decode_activation_result;

/// Typed receipt for a submitted call.
/// Traces the activation and its continuations until a terminal result is reached.
///
/// This receipt owns the [`ActivationReceipt`] so it can perform polling and decoding.
#[derive(Clone)]
pub struct TraceReceipt<T: Transport, R: BorshDeserialize> {
    activation_receipt: ActivationReceipt<T>,
    _phantom: PhantomData<fn() -> R>,
}

// See ActivationReceipt for why we don't derive Debug.
impl<T: Transport, R: BorshDeserialize> Debug for TraceReceipt<T, R> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TraceReceipt")
            .field("activation_receipt", &self.activation_receipt)
            .finish()
    }
}

impl<T: Transport, R: BorshDeserialize> TraceReceipt<T, R> {
    /// Creates a new typed receipt.
    pub fn new(activation_receipt: ActivationReceipt<T>) -> Self {
        Self {
            activation_receipt,
            _phantom: PhantomData,
        }
    }

    /// Returns the activation receipt for this receipt.
    pub fn activation_receipt(&self) -> &ActivationReceipt<T> {
        &self.activation_receipt
    }

    /// Returns the activation id for this receipt.
    pub fn activation_id(&self) -> &RpcActivationId {
        self.activation_receipt.activation_id()
    }

    /// Waits for the activation to complete and returns its decoded result and full trace.
    ///
    /// This method polls the transport until the activation reaches a terminal status,
    /// then follows continuations (if any) to collect all activations in the trace.
    /// The full trace (all activations in BFS order) is returned, allowing access to
    /// events emitted at any point in the call tree.
    ///
    /// The SDK currently expects the trace to yield **exactly one** terminal activation-result
    /// event for the original call. This matches “await-style” continuations that rejoin the
    /// original execution flow.
    ///
    /// If the called code uses `spawn` (fan-out into multiple independent terminal activations),
    /// the trace can yield multiple terminal activation-result events and the SDK currently
    /// cannot disambiguate which one is “the” original call result.
    ///
    /// If zero results are found it returns `TracePollingError::NoRootActivationResult`. If
    /// multiple terminal results are found it returns `TracePollingError::TooManyActivationResults`.
    ///
    /// # Errors
    ///
    /// Returns an error if polling times out, the activation fails, or result decoding fails.
    pub async fn wait_for_outcome(self) -> SdkResult<TraceOutcome<R>> {
        let TraceReceipt {
            activation_receipt,
            _phantom: _,
        } = self;

        // Collect ALL activations in the trace
        let all_activations = collect_all_activations(activation_receipt).await?;

        // Find terminal activations with result events for decoding
        let terminals: Vec<&ActivationInfo> = all_activations
            .iter()
            .filter(|a| {
                a.continuations.is_empty() && find_activation_result_event(&a.events).is_some()
            })
            .collect();

        // Expect exactly one terminal activation with a result event
        let terminal = match terminals.as_slice() {
            [one] => *one,
            [] => {
                return Err(SdkError::TracePolling(
                    TracePollingError::NoRootActivationResult,
                ));
            }
            _ => {
                return Err(SdkError::TracePolling(
                    TracePollingError::TooManyActivationResults {
                        expected: 1,
                        activations: all_activations,
                    },
                ));
            }
        };

        let result = decode_activation_result(terminal).map_err(SdkError::from)?;

        // Get the last activation for guaranteed access (avoids runtime assertions in TraceOutcome)
        // This is safe because all_activations contains at least the terminal activation
        let last = match all_activations.last() {
            Some(last) => last.clone(),
            None => {
                // Cannot happen: we verified terminals is non-empty, which implies all_activations is non-empty
                return Err(SdkError::TracePolling(
                    TracePollingError::NoRootActivationResult,
                ));
            }
        };

        Ok(TraceOutcome::new(result, all_activations, last))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gen_rpc_client::conversions as rpc_conversions;
    use gen_rpc_client::types::ACTIVATION_TYPE_GVM;
    use gen_rpc_client::types::{BlockIndex, ConsumedGas, EntityId, Event};
    use std::sync::Arc;
    use std::time::Duration;
    use vm_primitives::H256;

    use crate::test_utils::activation_result_event_ok_bytes;
    use crate::{ActivationInfoPollConfig as PollConfig, Client, MockTransport, NoWaitStrategy};

    fn info_with(status: &str, events: Vec<Event>) -> ActivationInfo {
        ActivationInfo {
            from: EntityId("0x".to_string()),
            to: EntityId("0x".to_string()),
            gas_payer: EntityId("0x".to_string()),
            gas_used: ConsumedGas::default(),
            parent_activation: None,
            continuations: Vec::new(),
            start_block: BlockIndex::from(0u64),
            end_block: BlockIndex::from(0u64),
            status: status.to_string(),
            activation: serde_json::json!({}),
            activation_type: ACTIVATION_TYPE_GVM.to_string(),
            events,
        }
    }

    fn info_with_continuations(
        status: &str,
        continuations: Vec<RpcActivationId>,
        events: Vec<Event>,
    ) -> ActivationInfo {
        ActivationInfo {
            from: EntityId("0x".to_string()),
            to: EntityId("0x".to_string()),
            gas_payer: EntityId("0x".to_string()),
            gas_used: ConsumedGas::default(),
            parent_activation: None,
            continuations,
            start_block: BlockIndex::from(0u64),
            end_block: BlockIndex::from(0u64),
            status: status.to_string(),
            activation: serde_json::json!({}),
            activation_type: ACTIVATION_TYPE_GVM.to_string(),
            events,
        }
    }

    #[tokio::test]
    async fn wait_for_outcome_uses_client_poll_config() {
        let transport = MockTransport::new();

        // Client default: 1 attempt, which will fail if the activation doesn't become terminal
        // within one fetch.
        let client = Client::builder()
            .transport(transport.clone())
            .wait_strategy(Arc::new(NoWaitStrategy))
            .poll_config(PollConfig::new(Duration::from_millis(0), 1))
            .build();

        let id = vm_primitives::ActivationId::new(
            H256::from_bytes([1; 32]),
            vm_primitives::EntityId::from_bytes([2; 32]),
        );
        let receipt = client.trace_receipt::<u32>(rpc_conversions::activation_id_to_rpc(id));

        // Call 1: status is non-terminal -> with max_attempts=1 this times out.
        transport.push_activation_info_response(Ok(Some(info_with("running", Vec::new()))));
        let err = receipt
            .clone()
            .wait_for_outcome()
            .await
            .expect_err("wait_for_outcome should time out");
        assert!(matches!(err, SdkError::ActivationPolling(_)));

        // Call 2: with max_attempts=2, it observes a terminal status and decodes successfully.
        let client_2 = Client::builder()
            .transport(transport.clone())
            .wait_strategy(Arc::new(NoWaitStrategy))
            .poll_config(PollConfig::new(Duration::from_millis(0), 2))
            .build();
        let receipt_2 = client_2.trace_receipt::<u32>(rpc_conversions::activation_id_to_rpc(id));

        transport.push_activation_info_response(Ok(Some(info_with("running", Vec::new()))));
        let ok_bytes = borsh::to_vec(&7u32).expect("borsh ok bytes");
        let event = activation_result_event_ok_bytes(ok_bytes);
        transport.push_activation_info_response(Ok(Some(info_with("success", vec![event]))));

        let got = receipt_2
            .wait_for_outcome()
            .await
            .expect("wait_for_outcome")
            .into_result();
        assert_eq!(got, 7);
    }

    #[tokio::test]
    async fn wait_for_outcome_returns_decoded_value() {
        let transport = MockTransport::new();

        let client = Client::builder()
            .transport(transport.clone())
            .wait_strategy(Arc::new(NoWaitStrategy))
            .poll_config(PollConfig::new(Duration::from_millis(0), 3))
            .build();

        let id = vm_primitives::ActivationId::new(
            H256::from_bytes([3; 32]),
            vm_primitives::EntityId::from_bytes([4; 32]),
        );
        let receipt = client.trace_receipt::<u32>(rpc_conversions::activation_id_to_rpc(id));

        let ok_bytes = borsh::to_vec(&7u32).expect("borsh ok bytes");
        let event = activation_result_event_ok_bytes(ok_bytes);
        transport.push_activation_info_response(Ok(Some(info_with("success", vec![event]))));

        let got = receipt
            .wait_for_outcome()
            .await
            .expect("wait_for_outcome")
            .into_result();
        assert_eq!(got, 7);
    }

    #[tokio::test]
    async fn wait_for_outcome_returns_last_activation_info() {
        let transport = MockTransport::new();

        let client = Client::builder()
            .transport(transport.clone())
            .wait_strategy(Arc::new(NoWaitStrategy))
            .poll_config(PollConfig::new(Duration::from_millis(0), 3))
            .build();

        let id = vm_primitives::ActivationId::new(
            H256::from_bytes([5; 32]),
            vm_primitives::EntityId::from_bytes([6; 32]),
        );
        let receipt = client.trace_receipt::<u32>(rpc_conversions::activation_id_to_rpc(id));

        let ok_bytes = borsh::to_vec(&1u32).expect("borsh ok bytes");
        let event = activation_result_event_ok_bytes(ok_bytes);
        transport.push_activation_info_response(Ok(Some(info_with("success", vec![event]))));
        let got = receipt
            .wait_for_outcome()
            .await
            .expect("wait_for_outcome")
            .into_last_info();
        assert_eq!(got.status, "success");
    }

    #[tokio::test]
    async fn wait_for_outcome_returns_full_trace() {
        let transport = MockTransport::new();

        let client = Client::builder()
            .transport(transport.clone())
            .wait_strategy(Arc::new(NoWaitStrategy))
            .poll_config(PollConfig::new(Duration::from_millis(0), 3))
            .build();

        let id = vm_primitives::ActivationId::new(
            H256::from_bytes([7; 32]),
            vm_primitives::EntityId::from_bytes([8; 32]),
        );
        let receipt = client.trace_receipt::<u32>(rpc_conversions::activation_id_to_rpc(id));

        // Root has a continuation, continuation has the result
        transport.push_activation_info_response(Ok(Some(info_with_continuations(
            "success",
            vec![RpcActivationId("child".to_string())],
            Vec::new(), // root has no result event
        ))));
        let ok_bytes = borsh::to_vec(&42u32).expect("borsh ok bytes");
        let event = activation_result_event_ok_bytes(ok_bytes);
        transport.push_activation_info_response(Ok(Some(info_with("success", vec![event]))));

        let outcome = receipt.wait_for_outcome().await.expect("wait_for_outcome");

        // Should have both activations in the trace
        assert_eq!(outcome.trace().len(), 2, "trace should have root and child");

        // Result should be decoded from the terminal activation
        assert_eq!(*outcome.result(), 42);

        // last_info should be the terminal activation
        assert_eq!(outcome.last_info().status, "success");
    }

    #[tokio::test]
    async fn wait_for_outcome_errors_when_no_result_event_found() {
        let transport = MockTransport::new();
        let client = Client::builder()
            .transport(transport.clone())
            .wait_strategy(Arc::new(NoWaitStrategy))
            .poll_config(PollConfig::new(Duration::from_millis(0), 1))
            .build();
        let receipt = client.trace_receipt::<u32>(RpcActivationId("root".to_string()));

        // Terminal activation info exists, but there's no activation-result event anywhere.
        transport.push_activation_info_response(Ok(Some(info_with("success", Vec::new()))));

        let err = receipt.wait_for_outcome().await.expect_err("should error");
        assert!(matches!(
            err,
            SdkError::TracePolling(TracePollingError::NoRootActivationResult)
        ));
    }

    #[tokio::test]
    async fn wait_for_outcome_errors_when_multiple_result_events_found() {
        let transport = MockTransport::new();
        let client = Client::builder()
            .transport(transport.clone())
            .wait_strategy(Arc::new(NoWaitStrategy))
            .poll_config(PollConfig::new(Duration::from_millis(0), 1))
            .build();
        let receipt = client.trace_receipt::<u32>(RpcActivationId("root".to_string()));

        // Root is terminal and has two continuations.
        transport.push_activation_info_response(Ok(Some(info_with_continuations(
            "success",
            vec![
                RpcActivationId("a".to_string()),
                RpcActivationId("b".to_string()),
            ],
            Vec::new(),
        ))));

        // Both leaves are terminal and both contain activation-result events.
        transport.push_activation_info_response(Ok(Some(info_with(
            "success",
            vec![activation_result_event_ok_bytes(
                borsh::to_vec(&1u32).expect("borsh ok"),
            )],
        ))));
        transport.push_activation_info_response(Ok(Some(info_with(
            "success",
            vec![activation_result_event_ok_bytes(
                borsh::to_vec(&2u32).expect("borsh ok"),
            )],
        ))));

        let err = receipt.wait_for_outcome().await.expect_err("should error");
        assert!(matches!(
            err,
            SdkError::TracePolling(TracePollingError::TooManyActivationResults { expected: 1, .. })
        ));
    }
}
