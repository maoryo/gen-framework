use gen_rpc_client::types::{ActivationId, ActivationInfo};
use std::collections::{HashSet, VecDeque};

use crate::activation_result::{
    TraceOutcome, extract_activation_ok_bytes, find_activation_result_event,
};
use crate::errors::{Result, SdkError, TracePollingError};

/// Fully collected activation tree for a single root activation.
///
/// The tree contains the root activation and all continuations discovered by
/// breadth-first traversal.
#[derive(Debug, Clone)]
pub struct ActivationTree {
    activations: Vec<ActivationInfo>,
}

impl ActivationTree {
    /// Creates a new activation tree from the collected activations.
    pub fn new(activations: Vec<ActivationInfo>) -> Self {
        Self { activations }
    }

    /// Returns all activations in breadth-first traversal order.
    pub fn activations(&self) -> &[ActivationInfo] {
        &self.activations
    }

    /// Consumes the tree and returns the collected activations.
    pub fn into_activations(self) -> Vec<ActivationInfo> {
        self.activations
    }

    /// Returns the root activation, if present.
    pub fn root(&self) -> Option<&ActivationInfo> {
        self.activations.first()
    }

    /// Returns the activation that should be treated as the terminal result source.
    ///
    /// If the root activation already contains an activation-result event, it is
    /// used. Otherwise, we first prefer a unique terminal leaf with an activation-result
    /// event that resolves back onto the root target entity. If that is still ambiguous,
    /// the tree must contain exactly one terminal leaf with an activation-result event.
    pub fn terminal_result_source(&self) -> Result<&ActivationInfo> {
        let root = self.root().ok_or(SdkError::TracePolling(
            TracePollingError::NoRootActivationResult,
        ))?;

        if find_activation_result_event(&root.events).is_some() {
            return Ok(root);
        }

        let terminals: Vec<&ActivationInfo> = self
            .activations
            .iter()
            .filter(|activation| {
                activation.continuations.is_empty()
                    && find_activation_result_event(&activation.events).is_some()
            })
            .collect();

        let root_target_terminals: Vec<&ActivationInfo> = terminals
            .iter()
            .copied()
            .filter(|activation| activation.to == root.to)
            .collect();

        match root_target_terminals.as_slice() {
            [one] => return Ok(*one),
            [] => {}
            _ => {
                return Err(SdkError::TracePolling(
                    TracePollingError::TooManyActivationResults {
                        expected: 1,
                        activations: self.activations.clone(),
                    },
                ));
            }
        }

        match terminals.as_slice() {
            [one] => Ok(*one),
            [] => Err(SdkError::TracePolling(
                TracePollingError::NoRootActivationResult,
            )),
            _ => Err(SdkError::TracePolling(
                TracePollingError::TooManyActivationResults {
                    expected: 1,
                    activations: self.activations.clone(),
                },
            )),
        }
    }

    /// Converts this tree into a decoded trace outcome when the tree has a
    /// single unambiguous terminal result source.
    pub fn into_trace_outcome(self) -> Result<TraceOutcome> {
        let terminal = self.terminal_result_source()?.clone();
        let result_bytes = extract_activation_ok_bytes(&terminal).map_err(SdkError::from)?;
        Ok(TraceOutcome::new(result_bytes, self.activations, terminal))
    }
}

/// Collects the full activation tree using an async activation fetcher.
pub async fn collect_activation_tree<F, Fut>(
    root_activation_id: ActivationId,
    mut fetch_activation: F,
) -> Result<ActivationTree>
where
    F: FnMut(ActivationId) -> Fut,
    Fut: Future<Output = Result<ActivationInfo>>,
{
    let mut pending = VecDeque::from([root_activation_id]);
    let mut visited = HashSet::new();
    let mut all_activations = Vec::new();

    while let Some(current) = pending.pop_front() {
        if !visited.insert(current) {
            return Err(SdkError::TracePolling(
                TracePollingError::ActivationCycleDetected {
                    activation_id: current.to_string(),
                },
            ));
        }

        let info = fetch_activation(current).await?;
        for continuation in &info.continuations {
            pending.push_back(*continuation);
        }
        all_activations.push(info);
    }

    Ok(ActivationTree::new(all_activations))
}

/// Collects the full activation tree using a synchronous activation fetcher.
pub fn collect_activation_tree_sync<F>(
    root_activation_id: ActivationId,
    mut fetch_activation: F,
) -> Result<ActivationTree>
where
    F: FnMut(ActivationId) -> Result<ActivationInfo>,
{
    let mut pending = VecDeque::from([root_activation_id]);
    let mut visited = HashSet::new();
    let mut all_activations = Vec::new();

    while let Some(current) = pending.pop_front() {
        if !visited.insert(current) {
            return Err(SdkError::TracePolling(
                TracePollingError::ActivationCycleDetected {
                    activation_id: current.to_string(),
                },
            ));
        }

        let info = fetch_activation(current)?;
        for continuation in &info.continuations {
            pending.push_back(*continuation);
        }
        all_activations.push(info);
    }

    Ok(ActivationTree::new(all_activations))
}
