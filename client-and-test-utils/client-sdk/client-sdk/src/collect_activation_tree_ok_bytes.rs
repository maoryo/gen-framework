use std::collections::{HashSet, VecDeque};

use gen_rpc_client::types::ActivationInfo;

use crate::ActivationReceipt;
use crate::errors::{Result, SdkError, TracePollingError};
use crate::transport::Transport;

/// Collects all activations in the trace, preserving BFS traversal order.
///
/// The activation tree is a directed acyclic graph of activations that are
/// created when a contract calls another contract.
///
/// This function collects ALL `ActivationInfo` nodes in the tree, not just
/// terminal leaves. The order is breadth-first starting from the root.
///
/// # Arguments
///
/// * `receipt` - The receipt of the root activation.
///
/// # Returns
///
/// Returns a vector of all `ActivationInfo` items in the trace, in BFS order.
/// The first element is the root activation, followed by its children, etc.
///
/// # Errors
///
/// Returns an error if polling activation infos fails or if a cycle is detected.
pub(super) async fn collect_all_activations<T: Transport>(
    receipt: ActivationReceipt<T>,
) -> Result<Vec<ActivationInfo>> {
    let client = receipt.client().clone();
    let mut pending = VecDeque::from([receipt.activation_id().clone()]);
    let mut visited = HashSet::new();
    let mut all_activations = Vec::new();

    while let Some(current) = pending.pop_front() {
        if !visited.insert(current.clone()) {
            return Err(SdkError::TracePolling(
                TracePollingError::ActivationCycleDetected {
                    activation_id: current.0,
                },
            ));
        }

        let info = client.receipt(current).wait_for_info().await?;

        // Collect ALL activations
        all_activations.push(info.clone());

        // Continue traversing to children
        for continuation in &info.continuations {
            pending.push_back(continuation.clone());
        }
    }

    Ok(all_activations)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gen_rpc_client::types::ACTIVATION_TYPE_GVM;
    use gen_rpc_client::types::{ConsumedGas, EntityId, Event};
    use std::sync::Arc;
    use std::time::Duration;

    use crate::ActivationInfoPollConfig as PollConfig;
    use crate::test_utils::activation_result_event_ok_bytes;
    use crate::{
        Client, MockTransport, NoWaitStrategy, activation_result::extract_activation_ok_bytes,
    };
    use gen_rpc_client::types::BlockIndex;

    fn activation_info(continuations: Vec<String>, events: Vec<Event>) -> ActivationInfo {
        ActivationInfo {
            from: EntityId("0x".to_string()),
            to: EntityId("0x".to_string()),
            gas_payer: EntityId("0x".to_string()),
            gas_used: ConsumedGas::default(),
            parent_activation: None,
            continuations: continuations
                .into_iter()
                .map(crate::RpcActivationId)
                .collect(),
            start_block: BlockIndex::from(0u64),
            end_block: BlockIndex::from(0u64),
            status: "success".to_string(),
            activation: serde_json::json!({}),
            activation_type: ACTIVATION_TYPE_GVM.to_string(),
            events,
        }
    }

    #[tokio::test]
    async fn collect_all_activations_returns_all_nodes() {
        let transport = MockTransport::new();
        let client = Client::builder()
            .transport(transport.clone())
            .wait_strategy(Arc::new(NoWaitStrategy))
            .poll_config(PollConfig::new(Duration::from_millis(0), 1))
            .build();
        let receipt = client.receipt(crate::RpcActivationId("root".to_string()));

        // Tree: root -> a, b; a -> c
        // Expected BFS order: root, a, b, c
        transport.push_activation_info_response(Ok(Some(activation_info(
            vec!["a".to_string(), "b".to_string()],
            vec![activation_result_event_ok_bytes(vec![1])],
        ))));
        transport.push_activation_info_response(Ok(Some(activation_info(
            vec!["c".to_string()],
            vec![activation_result_event_ok_bytes(vec![2])],
        ))));
        transport.push_activation_info_response(Ok(Some(activation_info(
            Vec::new(),
            vec![activation_result_event_ok_bytes(vec![3])],
        ))));
        transport.push_activation_info_response(Ok(Some(activation_info(
            Vec::new(),
            vec![activation_result_event_ok_bytes(vec![4])],
        ))));

        let got = collect_all_activations(receipt)
            .await
            .expect("collect all should succeed");

        // Should have all 4 activations (root, a, b, c)
        assert_eq!(got.len(), 4, "Should collect all 4 activations");

        // Verify BFS order by checking the result bytes
        let bytes: Vec<Vec<u8>> = got
            .iter()
            .filter_map(|info| extract_activation_ok_bytes(info).ok())
            .collect();
        // All nodes have result events, so we should get [1, 2, 3, 4] in BFS order
        assert_eq!(bytes, vec![vec![1], vec![2], vec![3], vec![4]]);
    }

    #[tokio::test]
    async fn collect_all_activations_detects_cycle() {
        let transport = MockTransport::new();
        let client = Client::builder()
            .transport(transport.clone())
            .wait_strategy(Arc::new(NoWaitStrategy))
            .poll_config(PollConfig::new(Duration::from_millis(0), 1))
            .build();
        let receipt = client.receipt(crate::RpcActivationId("root".to_string()));

        // root -> a -> root (cycle)
        transport.push_activation_info_response(Ok(Some(activation_info(
            vec!["a".to_string()],
            Vec::new(),
        ))));
        transport.push_activation_info_response(Ok(Some(activation_info(
            vec!["root".to_string()],
            Vec::new(),
        ))));

        let err = collect_all_activations(receipt)
            .await
            .expect_err("should fail on cycle");
        assert!(matches!(
            err,
            SdkError::TracePolling(TracePollingError::ActivationCycleDetected { .. })
        ));
    }
}
