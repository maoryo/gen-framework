use gen_rpc_client::types::{ActivationId as RpcActivationId, ActivationInfo};

use crate::activation_info_polling::poll_activation_info_until_terminal_with_config;
use crate::client::Client;
use crate::errors::Result;
use crate::transport::Transport;

/// Typed receipt for a submitted call.
///
/// This receipt owns the [`Client`] so it can perform polling and decoding.
#[derive(Clone)]
pub struct ActivationReceipt<T: Transport> {
    client: Client<T>,
    activation_id: RpcActivationId,
}

impl<T: Transport> core::fmt::Debug for ActivationReceipt<T> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        // We intentionally do not print the `Client` (it may contain transport state like base URLs,
        // headers, etc.) and we don't want to require `T: Debug` just to debug-print
        // a receipt.
        f.debug_struct("ActivationReceipt")
            .field("activation_id", &self.activation_id)
            .finish()
    }
}

impl<T: Transport> ActivationReceipt<T> {
    /// Creates a new receipt.
    pub fn new(client: Client<T>, activation_id: RpcActivationId) -> Self {
        Self {
            client,
            activation_id,
        }
    }

    /// Returns the activation id for this receipt.
    pub fn activation_id(&self) -> &RpcActivationId {
        &self.activation_id
    }

    /// Returns the client owned by this receipt.
    pub fn client(&self) -> &Client<T> {
        &self.client
    }

    /// Waits for the activation to complete and returns its decoded result and activation info.
    ///
    /// This method polls the transport until the activation reaches a terminal status,
    /// then extracts and decodes the result from the activation's events.
    ///
    /// # Errors
    ///
    /// Returns an error if polling times out, the activation fails, or result decoding fails.
    pub async fn wait_for_info(self) -> Result<ActivationInfo> {
        poll_activation_info_until_terminal_with_config(
            self.client.transport(),
            self.activation_id.clone(),
            *self.client.poll_config(),
            self.client.wait_strategy().as_ref(),
        )
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gen_rpc_client::conversions;
    use gen_rpc_client::types::ACTIVATION_TYPE_GVM;
    use gen_rpc_client::types::{BlockIndex, ConsumedGas, EntityId, Event};
    use std::sync::Arc;
    use std::time::Duration;

    use crate::errors::{ActivationPollingError, SdkError};
    use crate::{ActivationInfoPollConfig as PollConfig, MockTransport, NoWaitStrategy};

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

    #[tokio::test]
    async fn wait_for_info_returns_activation_info() {
        let transport = MockTransport::new();

        let client = Client::builder()
            .transport(transport.clone())
            .wait_strategy(Arc::new(NoWaitStrategy))
            .poll_config(PollConfig::new(Duration::from_millis(0), 3))
            .build();

        let id = vm_primitives::ActivationId::new(
            vm_primitives::H256::from_bytes([5; 32]),
            vm_primitives::EntityId::from_bytes([6; 32]),
        );
        let receipt = client.receipt(conversions::activation_id_to_rpc(id));

        transport.push_activation_info_response(Ok(Some(info_with("success", Vec::new()))));
        let got = receipt.wait_for_info().await.expect("wait_for_info");
        assert_eq!(got.status, "success");
    }

    #[tokio::test]
    async fn wait_for_info_times_out() {
        let transport = MockTransport::new();

        let client = Client::builder()
            .transport(transport.clone())
            .wait_strategy(Arc::new(NoWaitStrategy))
            .poll_config(PollConfig::new(Duration::from_millis(0), 2))
            .build();

        let id = vm_primitives::ActivationId::new(
            vm_primitives::H256::from_bytes([7; 32]),
            vm_primitives::EntityId::from_bytes([8; 32]),
        );
        let receipt = client.receipt(conversions::activation_id_to_rpc(id));

        // Exhaust polling attempts without reaching a terminal status.
        transport.push_activation_info_response(Ok(Some(info_with("running", Vec::new()))));
        transport.push_activation_info_response(Ok(Some(info_with("running", Vec::new()))));

        let err = receipt
            .wait_for_info()
            .await
            .expect_err("wait_for_info should time out");
        assert!(matches!(
            err,
            SdkError::ActivationPolling(ActivationPollingError::ActivationNotTerminal { .. })
        ));
    }

    #[tokio::test]
    async fn wait_for_info_polls_until_terminal() {
        let transport = MockTransport::new();

        let client = Client::builder()
            .transport(transport.clone())
            .wait_strategy(Arc::new(NoWaitStrategy))
            .poll_config(PollConfig::new(Duration::from_millis(0), 3))
            .build();

        let id = vm_primitives::ActivationId::new(
            vm_primitives::H256::from_bytes([9; 32]),
            vm_primitives::EntityId::from_bytes([10; 32]),
        );
        let receipt = client.receipt(conversions::activation_id_to_rpc(id));

        transport.push_activation_info_response(Ok(Some(info_with("running", Vec::new()))));
        transport.push_activation_info_response(Ok(Some(info_with("running", Vec::new()))));
        transport.push_activation_info_response(Ok(Some(info_with("success", Vec::new()))));

        let got = receipt.wait_for_info().await.expect("wait_for_info");
        assert_eq!(got.status, "success");
    }
}
