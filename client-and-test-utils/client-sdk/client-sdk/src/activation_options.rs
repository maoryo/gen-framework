use gen_rpc_wire::default_external_activation_valid_until_block;
use vm_primitives::BlockIndex;
use vm_primitives::external_activation::ActivationTag;

/// Per-submission options for an activation.
///
/// Fields that may legitimately vary between activations submitted through
/// the same `GenClient`. Supplied by the caller at the point of submission
/// rather than being baked into client-wide configuration.
///
/// Unset fields resolve to:
/// - `valid_until_block`: `default_external_activation_valid_until_block()`
///   (the centralized safe horizon, currently `1_000_000 - 1` blocks ahead).
/// - `tag`: `ActivationTag::ZERO`.
#[derive(Clone, Copy, Debug, Default, bon::Builder)]
pub struct ActivationOptions {
    valid_until_block: Option<BlockIndex>,
    tag: Option<ActivationTag>,
}

impl ActivationOptions {
    /// Resolves the `valid_until_block`, falling back to the default horizon.
    pub fn valid_until_block_or_default(&self) -> BlockIndex {
        self.valid_until_block
            .unwrap_or_else(default_external_activation_valid_until_block)
    }

    /// Resolves the `tag`, falling back to `ActivationTag::ZERO`.
    pub fn tag_or_default(&self) -> ActivationTag {
        self.tag.unwrap_or(ActivationTag::ZERO)
    }
}
