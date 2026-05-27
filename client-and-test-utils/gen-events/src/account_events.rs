//! GVM account-builtin events.
//!
//! Emitted by `execution/gvm/gvm-engine/src/builtins/account.rs` during
//! account operations (push / deploy / install / create-entity). They are
//! wrapped as [`crate::events::UserEvent`]s with `event_type =
//! EventType::Gvm` and `event_name` derived from the variant (prefixed
//! with `"Account"` via `strum`).
//!
//! Lives in `gen-events` rather than `gvm-engine` so off-line consumers
//! (the indexer, REST APIs, audit tools) can decode the payloads without
//! depending on the runtime crate.

use borsh::{BorshDeserialize, BorshSerialize};
use strum::AsRefStr;
use vm_primitives::EntityId;
use vm_primitives::gvm::{
    ComponentOwner, ComponentTypeIndex, ContractVersion, GvmComponentCodeId, GvmComponentIndex,
    GvmContract, UserEvent,
};

/// Maximum byte length for `PushedArtifact.name`. Names longer than this
/// are truncated at a UTF-8 safe boundary and `name_truncated` is set to
/// `true`. Bounded so a malicious / accidental long name can't blow up
/// `AccountEvent::Push` past the per-event size cap.
pub const MAX_ARTIFACT_NAME_BYTES: usize = 256;

/// Identity of a single pushed artifact, emitted as part of
/// [`AccountEvent::Push`].
#[derive(Debug, Clone, BorshSerialize, BorshDeserialize, PartialEq, Eq)]
pub struct PushedArtifact {
    code_id: GvmComponentCodeId,
    name: String,
    name_truncated: bool,
    digest: [u8; 32],
}

// Locks `PushedArtifact.digest` to exactly `[u8; 32]`. Narrower digests
// admit feasible (~2^64) birthday collisions on the consensus-relevant
// code-cache key; see SEC-112. This guard also keeps the wire format in
// sync with the indexer's `code_digest_t BYTEA CHECK length=32` domain.
const _: fn(&PushedArtifact) -> &[u8; 32] = |a| &a.digest;

impl PushedArtifact {
    /// Constructs a new `PushedArtifact`, truncating `name` at a UTF-8
    /// safe boundary if it exceeds [`MAX_ARTIFACT_NAME_BYTES`].
    pub fn new(code_id: GvmComponentCodeId, mut name: String, digest: [u8; 32]) -> Self {
        let name_truncated = name.len() > MAX_ARTIFACT_NAME_BYTES;
        if name_truncated {
            let boundary = name.floor_char_boundary(MAX_ARTIFACT_NAME_BYTES);
            name.truncate(boundary);
        }
        Self {
            code_id,
            name,
            name_truncated,
            digest,
        }
    }

    pub fn code_id(&self) -> GvmComponentCodeId {
        self.code_id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn name_truncated(&self) -> bool {
        self.name_truncated
    }

    pub fn digest(&self) -> [u8; 32] {
        self.digest
    }
}

/// User events emitted by GVM account operations.
///
/// Each variant carries the **assigned** identifiers — the chain's account
/// handler computes things like `push_index` / `new_component_index` /
/// `code_id` at execution time and publishes them here, so consumers don't
/// have to mirror chain-internal counter logic.
#[derive(Debug, Clone, AsRefStr, BorshSerialize, BorshDeserialize, PartialEq, Eq)]
#[strum(prefix = "Account")]
pub enum AccountEvent {
    /// Emitted when code artifacts are pushed to the GSS. Carries
    /// per-artifact identity (code_id, name, digest); the full ABI bytes
    /// are NOT in the event (size-risk) — consumers extract ABI from
    /// the activation's raw `Vec<RiscvCodeArtifact>` input.
    Push { artifacts: Vec<PushedArtifact> },
    /// Emitted when deploy checks if code exists.
    DeployCheckExists {
        /// The root code ID being checked.
        root_code_id: GvmComponentCodeId,
    },
    /// Emitted when deploy initialises a new component.
    DeployInit {
        /// The root code ID being deployed.
        root_code_id: GvmComponentCodeId,
        /// The new component index that was assigned to the deploy.
        new_component_index: GvmComponentIndex,
    },
    /// Emitted when install starts validation.
    InstallInitValidating,
    /// Emitted after install validation completes.
    InstallPostValidate {
        /// The new component index being installed.
        new_component_index: GvmComponentIndex,
        /// The code ID being installed.
        code_id: GvmComponentCodeId,
    },
    /// Emitted when a component is successfully installed (deploy or
    /// standalone install). The full row data the indexer needs is in
    /// the payload: consumers route to `contracts` if
    /// `component_type_index == ComponentTypeIndex::ROOT` (deploy of
    /// the root component), otherwise to `installed_components`.
    InstallSuccess {
        new_component_index: GvmComponentIndex,
        code_id: GvmComponentCodeId,
        contract: GvmContract,
        component_type_index: ComponentTypeIndex,
        version: ContractVersion,
    },
    /// Emitted when an auto-install request is appended to a running queue.
    RunningAutoInstallationQueue,
    /// Emitted when a new entity is being created.
    CreateEntity {
        /// The ID of the new entity.
        new_entity_id: EntityId,
        /// The normalised stored owner of the new entity.
        owner: ComponentOwner,
    },
}

impl AccountEvent {
    /// Serialises the event payload to bytes (the body of the matching
    /// `UserEvent`).
    pub fn to_data(&self) -> Vec<u8> {
        borsh::to_vec(self).unwrap_or_default()
    }
}

impl From<AccountEvent> for UserEvent {
    fn from(event: AccountEvent) -> Self {
        UserEvent::new(event.as_ref().to_string(), event.to_data())
    }
}
