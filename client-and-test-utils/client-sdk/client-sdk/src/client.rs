//! High-level client that owns polling configuration and wait strategy.

use std::sync::Arc;

use bon::bon;
use borsh::BorshDeserialize;
use gen_rpc_client::types::ActivationId as RpcActivationId;

use crate::FromContract;
use crate::activation_info_polling::ActivationInfoPollConfig;
use crate::activation_result::{ActivationReceipt, TraceReceipt};
use crate::contract::Contract;
use crate::transport::Transport;
use crate::wait_strategy::WaitStrategy;
use vm_primitives::gvm::GvmComponentId;

use crate::wait_strategy::TokioSleepStrategy;

/// High-level client for interacting with Gen contracts.
///
/// `Client` owns the underlying transport, polling configuration and wait strategy.
/// It is cheap to clone and can be stored inside receipts.
#[derive(Clone)]
pub struct Client<T: Transport> {
    transport: T,
    wait_strategy: Arc<dyn WaitStrategy>,
    poll_config: ActivationInfoPollConfig,
}

#[bon]
impl<T: Transport> Client<T> {
    /// Create a new client.
    ///
    /// `wait_strategy` defaults to a Tokio-based sleeper.
    #[builder]
    pub fn new(
        transport: T,
        #[builder(default = Arc::new(TokioSleepStrategy))] wait_strategy: Arc<dyn WaitStrategy>,
        #[builder(default = ActivationInfoPollConfig::default())]
        poll_config: ActivationInfoPollConfig,
    ) -> Self {
        Self {
            transport,
            wait_strategy,
            poll_config,
        }
    }
}

impl<T: Transport> Client<T> {
    pub fn transport(&self) -> &T {
        &self.transport
    }

    pub fn poll_config(&self) -> &ActivationInfoPollConfig {
        &self.poll_config
    }

    pub fn wait_strategy(&self) -> &Arc<dyn WaitStrategy> {
        &self.wait_strategy
    }

    pub fn at<C: FromContract<T>>(&self, component_id: GvmComponentId) -> C {
        let contract = Contract::new(component_id, self.clone());
        C::from_contract(contract)
    }

    pub fn receipt(&self, activation_id: RpcActivationId) -> ActivationReceipt<T> {
        ActivationReceipt::new(self.clone(), activation_id)
    }

    pub fn trace_receipt<R: BorshDeserialize>(
        &self,
        activation_id: RpcActivationId,
    ) -> TraceReceipt<T, R> {
        TraceReceipt::new(self.receipt(activation_id))
    }
}
