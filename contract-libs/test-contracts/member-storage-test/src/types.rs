use borsh::{BorshDeserialize, BorshSerialize};

/// Nested struct to test complex type serialization.
/// Uses fixed-size types to minimize allocations.
#[derive(Clone, Copy, Debug, BorshSerialize, BorshDeserialize, PartialEq, Eq, Default)]
pub struct NestedData {
    pub inner_counter: u64,
    pub inner_flags: [bool; 3],
}

/// A lightweight snapshot of member values at a point in time.
/// Uses only primitives to minimize allocations.
#[derive(Clone, Copy, Debug, BorshSerialize, BorshDeserialize, PartialEq, Eq, Default)]
pub struct MemberSnapshot {
    pub text_marker: u32,
    pub counter: u64,
    pub optional_value: Option<u32>,
    pub buffer_len: u8,
    pub nested_data_counter: u64,
    pub checkpoint_id: u8,
}
