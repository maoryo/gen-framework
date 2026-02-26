//! Test fixtures with nested inline modules for crate import resolution tests.

pub mod types {
    pub mod root {
        #[derive(Clone, Debug, borsh::BorshSerialize, borsh::BorshDeserialize)]
        pub struct Metadata {
            pub root_value: u64,
        }
    }

    pub mod holder {
        #[derive(Clone, Debug, borsh::BorshSerialize, borsh::BorshDeserialize)]
        pub struct Metadata {
            pub holder_value: u64,
        }
    }
}
