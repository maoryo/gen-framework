use bon::Builder;
use vm_primitives::gvm::GvmComponentId;
use vm_primitives::{EntityId, UserOperationMetadata};

/// A prepared state-changing call, not yet signed or sent.
///
/// Callers encode arguments themselves (via `dynamic_codecs::encode_args`,
/// `encode_args_from_object`, or direct Borsh) and pass the raw bytes.
/// All fields are specifiable before submission.
#[derive(Clone, Debug, Builder)]
pub struct ActivationPayload {
    component_id: GvmComponentId,
    func: String,
    args_bytes: Vec<u8>,
    signer_entity_id: EntityId,
    metadata: Option<UserOperationMetadata>,
}

impl ActivationPayload {
    pub fn component_id(&self) -> &GvmComponentId {
        &self.component_id
    }

    pub fn func(&self) -> &str {
        &self.func
    }

    pub fn args_bytes(&self) -> &[u8] {
        &self.args_bytes
    }

    pub fn signer_entity_id(&self) -> EntityId {
        self.signer_entity_id
    }

    pub fn metadata(&self) -> Option<&UserOperationMetadata> {
        self.metadata.as_ref()
    }
}

/// A prepared read-only call.
///
/// Callers encode arguments themselves and pass the raw bytes.
/// All fields are readable before execution.
#[derive(Clone, Debug, Builder)]
pub struct ViewPayload {
    component_id: GvmComponentId,
    func: String,
    args_bytes: Vec<u8>,
    sender_entity_id: EntityId,
}

impl ViewPayload {
    pub fn component_id(&self) -> &GvmComponentId {
        &self.component_id
    }

    pub fn func(&self) -> &str {
        &self.func
    }

    pub fn args_bytes(&self) -> &[u8] {
        &self.args_bytes
    }

    pub fn sender_entity_id(&self) -> EntityId {
        self.sender_entity_id
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FUNC_GET_BALANCE: &str = "get_balance";
    const FUNC_MINT: &str = "mint";

    fn test_entity_id(seed: u8) -> EntityId {
        EntityId::from_bytes([seed; 32])
    }

    #[test]
    fn payload_fields_are_readable() {
        let component_id = crate::test_utils::test_component_id();
        let signer = test_entity_id(5);
        let args = vec![1, 2, 3];

        let tx = ActivationPayload::builder()
            .component_id(component_id)
            .func(FUNC_MINT.to_owned())
            .args_bytes(args.clone())
            .signer_entity_id(signer)
            .build();

        assert_eq!(tx.component_id(), &component_id);
        assert_eq!(tx.func(), FUNC_MINT);
        assert_eq!(tx.args_bytes(), &[1, 2, 3]);
        assert_eq!(tx.signer_entity_id(), signer);
        assert!(tx.metadata().is_none());

        let view = ViewPayload::builder()
            .component_id(component_id)
            .func(FUNC_GET_BALANCE.to_owned())
            .args_bytes(args)
            .sender_entity_id(signer)
            .build();

        assert_eq!(view.component_id(), &component_id);
        assert_eq!(view.func(), FUNC_GET_BALANCE);
        assert_eq!(view.args_bytes(), &[1, 2, 3]);
        assert_eq!(view.sender_entity_id(), signer);
    }
}
