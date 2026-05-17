use vm_primitives::BlockIndex;
use vm_primitives::external_activation::ActivationTag;

/// Per-submission options for an activation.
///
/// Fields that may legitimately vary between activations submitted through
/// the same `GenClient`. Supplied by the caller at the point of submission
/// rather than being baked into client-wide configuration.
///
/// Unset fields resolve to:
/// - `valid_until_block`: when `GenClient` builds or submits the activation, it
///   derives it from the current finalized block plus a short buffer.
/// - `tag`: `ActivationTag::ZERO`.
#[derive(Clone, Copy, Debug, Default, bon::Builder)]
pub struct ActivationOptions {
    valid_until_block: Option<BlockIndex>,
    tag: Option<ActivationTag>,
}

impl ActivationOptions {
    /// Returns the caller-provided `valid_until_block`, if any.
    pub fn valid_until_block(&self) -> Option<BlockIndex> {
        self.valid_until_block
    }

    /// Resolves the `tag`, falling back to `ActivationTag::ZERO`.
    pub fn tag_or_default(&self) -> ActivationTag {
        self.tag.unwrap_or(ActivationTag::ZERO)
    }
}
