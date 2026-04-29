//! RPC block index type.

use crate::u64_string::U64String;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Block index serialized as a decimal string.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Default,
    Serialize,
    Deserialize,
    JsonSchema,
)]
#[serde(transparent)]
pub struct BlockIndex(U64String);

impl BlockIndex {
    pub fn value(&self) -> u64 {
        self.0.value()
    }
}

impl From<u64> for BlockIndex {
    fn from(value: u64) -> Self {
        Self(U64String::from(value))
    }
}

impl From<BlockIndex> for u64 {
    fn from(value: BlockIndex) -> Self {
        value.value()
    }
}
