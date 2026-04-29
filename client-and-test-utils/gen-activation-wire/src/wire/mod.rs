use borsh::{BorshDeserialize, BorshSerialize};
use ecalls::types::ComponentCall;
use vm_primitives::{VmId, gvm::GvmComponentHeader};

mod external;
mod read_only;

pub use external::{GenWireExternalOperation, GvmExternal, GvmWireExternalOperation};
pub use read_only::{GenWireReadOnlyOperation, GvmWireReadOnlyOperation};

/// Shared opaque operation used when callers want canonical payload framing
/// without exposing VM-specific wire structs in the framing layer.
#[derive(Clone, Debug, PartialEq, Eq, Hash, BorshSerialize, BorshDeserialize)]
pub struct SerializedOperation {
    /// VM that owns the opaque operation bytes.
    vm_id: VmId,
    /// Borsh bytes for one VM-specific operation.
    operation_bytes: Vec<u8>,
}

impl SerializedOperation {
    /// Creates a shared opaque operation.
    pub fn new(vm_id: VmId, operation_bytes: Vec<u8>) -> Self {
        Self {
            vm_id,
            operation_bytes,
        }
    }

    /// Returns the VM that owns the opaque operation bytes.
    pub const fn vm_id(&self) -> VmId {
        self.vm_id
    }

    /// Returns the opaque VM-specific operation bytes.
    pub fn operation_bytes(&self) -> &[u8] {
        &self.operation_bytes
    }
}

fn component_call_to_header_and_payload(
    component_call: ComponentCall,
) -> (GvmComponentHeader, GvmExternal) {
    let target = component_call.target;
    let payload = match component_call.metadata {
        Some(metadata) => GvmExternal::new(component_call.call_data).with_metadata(metadata),
        None => GvmExternal::new(component_call.call_data),
    };
    (*target.header(), payload)
}
