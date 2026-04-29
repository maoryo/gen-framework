use bon::bon;
use vm_primitives::gvm::GvmComponentId;
use vm_primitives::{ComponentCall, EntityId, UserOperationMetadata};

/// A prepared read-only call.
#[derive(Clone, Debug)]
pub struct ViewPayload {
    component_call: ComponentCall,
    sender_entity_id: EntityId,
}

#[bon]
impl ViewPayload {
    /// Builds a `ViewPayload` field-by-field.
    #[builder(
        builder_type(vis = "pub"),
        start_fn(name = builder, vis = "pub"),
        finish_fn = build
    )]
    fn new(
        component_id: GvmComponentId,
        #[builder(into)] function: String,
        args_bytes: Vec<u8>,
        sender_entity_id: EntityId,
        metadata: Option<UserOperationMetadata>,
    ) -> Self {
        let mut component_call = ComponentCall::new(component_id, &function, args_bytes);
        if let Some(meta) = metadata {
            component_call = component_call.with_options(meta.into());
        }
        Self {
            component_call,
            sender_entity_id,
        }
    }

    /// Creates a `ViewPayload` from a pre-built `ComponentCall`.
    pub fn from_component_call(component_call: ComponentCall, sender_entity_id: EntityId) -> Self {
        Self {
            component_call,
            sender_entity_id,
        }
    }

    pub fn with_metadata(mut self, metadata: UserOperationMetadata) -> Self {
        self.component_call = self.component_call.with_options(metadata.into());
        self
    }

    pub fn component_call(&self) -> &ComponentCall {
        &self.component_call
    }

    pub fn component(&self) -> &GvmComponentId {
        &self.component_call.target
    }

    pub fn func(&self) -> &str {
        &self.component_call.call_data.entry_point
    }

    pub fn args_bytes(&self) -> &[u8] {
        self.component_call.call_data.input.as_ref()
    }

    pub fn sender_entity_id(&self) -> EntityId {
        self.sender_entity_id
    }

    pub fn metadata(&self) -> Option<&UserOperationMetadata> {
        self.component_call.metadata.as_ref()
    }
}
