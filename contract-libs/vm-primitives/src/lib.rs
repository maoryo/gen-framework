#![cfg_attr(not(feature = "std"), no_std)]

//! Shared primitives for Gen's VM. See the crate README for details and contribution guidelines.

extern crate alloc;

use borsh::{BorshDeserialize, BorshSerialize};

mod abac;
mod activation_id;
pub mod address;
mod amount;
mod block_index;
mod borsh_bytes;
mod borsh_collections;
mod call;
mod component;
mod delegated_access;
mod entity_id;
mod entity_nonce;
mod errors;
pub mod external_activation;
mod gas;
mod hash_types;
mod operation_index;
pub mod operation_metadata;
mod shard_id;
mod signer;
mod storage;
mod transaction_id;
#[cfg(feature = "std")]
mod u128_string;
mod u256;
mod u32_le;
#[cfg(feature = "std")]
mod u64_string;
mod unique_execution_id;
mod vm_id;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, BorshSerialize, BorshDeserialize)]
#[doc(hidden)]
pub struct NoGranter;

/// A user-facing delegated access modifier without the granter field.
///
/// Contracts use this type to specify delegated access grants. The kernel
/// will set the granter field based on the activation origin, preventing
/// contracts from impersonating other granters.
///
/// This type is converted to `DelegatedAccessModifier` by the kernel when
/// processing spawn calls or other outgoing operations.
pub type UserDelegatedAccessModifier = DelegatedAccessModifier<NoGranter>;

/// Container for user-facing delegated access modifiers.
///
/// This is the user-facing equivalent of `DelegatedAccessModifierContainer`.
/// Contracts use this to specify delegated access grants, and the kernel
/// converts it to the full container by adding granters.
pub type UserDelegatedAccessModifierContainer = DelegatedAccessModifierContainer<NoGranter>;

/// User-facing operation metadata without granters.
///
/// Contracts use this type to specify metadata for outgoing calls. The kernel
/// converts it to `OperationMetadata` by setting the granter based on the
/// activation origin, preventing impersonation.
pub type UserOperationMetadata = OperationMetadata<NoGranter>;

pub use activation_id::{
    ACTIVATION_ID_BYTES_LENGTH, ACTIVATION_ID_ENTITY_ID_STARTS_BYTES_INDEX, ActivationId,
    ActivationIdParseError,
};
pub use address::{Bech32AddressError, decode_bech32m, encode_bech32m};
pub use amount::Amount;
pub use block_index::{BlockIndex, BlockIndexOverflow, INVALID_BLOCK_INDEX};
pub use borsh_bytes::{BorshBytes, BorshBytesWireError};
pub use call::{
    CallOptions, ComponentCall, DelegatedAccessScopeTarget, FunctionCall, SameEntityComponentCall,
};
pub use component::{
    COMPONENT_ID_BYTES_LEN, ComponentId, ComponentIdBytesError, ComponentIdParseError,
    ComponentIndexOverflow, EMPTY_COMPONENT_INDEX, ENTITY_ROOT_COMPONENT_ID, EmptyComponentIndex,
    EntityComponentId, InvalidEmptyComponentIndex, VmComponentIndex,
};
pub use entity_id::EntityId;
pub use entity_nonce::{EntityNonce, EntityNonceOverflow};
pub use gas::GasAmount;
pub mod gvm;
pub use abac::{AbacAttribute, AbacAttributes, CustomAttributeId};
pub use delegated_access::{DelegatedAccessModifier, DelegatedAccessModifierContainer, GrantScope};
pub use errors::{
    EntityIdParseError, H160ParseError, H256ParseError, IncrementError, ParseError, U256ParseError,
};
pub use hash_types::{H160, H256};
pub use operation_index::OperationIndexInExecution;
pub use operation_metadata::{
    InvalidMetadataError, OperationMetadata, OperationMetadataFullOptionExt,
};
pub use shard_id::{EncodedOptionShardId, ShardCountError, ShardId, ShardIdError};
pub use signer::{EddsaPublicKey, EddsaSignature, EntityIdSigner, Signer};
pub use storage::{StorageKeyType, string_to_storage_key};
pub use transaction_id::TransactionId;
pub use u32_le::U32Le;
#[cfg(feature = "std")]
pub use u64_string::U64String;
#[cfg(feature = "std")]
pub use u128_string::U128String;
pub use u256::U256;
pub use unique_execution_id::UniqueExecutionId;
pub use vm_id::{VmId, VmIdConversionError};

/// Re-export IndexMap and IndexSet as the primary hash collections.
///
/// These are the recommended collections for smart contracts:
/// - O(1) lookup and insert
/// - O(n) deterministic serialization (in insertion order)
/// - O(n) remove with `shift_remove` (use `swap_remove` for O(1) if order change is acceptable)
pub use borsh_collections::{IndexMap, IndexSet};

/// Re-export HashMap and HashSet for cases requiring O(1) remove.
///
/// These wrap hashbrown collections with deterministic Borsh serialization:
/// - O(1) lookup, insert, and remove
/// - O(n log n) serialization (sorted by key/value for determinism)
///
/// Use IndexMap/IndexSet when possible; use these when O(1) remove is critical.
pub use borsh_collections::{HashMap, HashSet};
