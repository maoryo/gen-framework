//! Test fixtures with nested error/event modules for alias import resolution.

use borsh::{BorshDeserialize, BorshSerialize};

#[derive(Clone, Debug, BorshSerialize, BorshDeserialize)]
pub enum HolderError {
    Denied,
    Overflow { amount: u64 },
}

#[derive(Clone, Debug, BorshSerialize, BorshDeserialize)]
pub struct TransferCompletedEvent {
    pub amount: u64,
}

pub mod errors {
    pub mod holder {
        pub use super::super::HolderError;
    }
}

pub mod events {
    pub mod holder {
        pub use super::super::TransferCompletedEvent;
    }
}
