use borsh::BorshSerialize;
use vm_primitives::EntityId;
use vm_primitives::gvm::{GvmAccount, GvmComponentId};

use super::{ActivationPayload, PushPayload, ViewPayload};
use crate::errors::{Result, SdkError};
use crate::push::{PushResult, code_artifacts_from_manifest_with_reader};

pub async fn push_payload_from_manifest_with_reader<ReadFile, ReadFut>(
    manifest_path: impl AsRef<::std::path::Path>,
    entity_id: EntityId,
    read_file: ReadFile,
) -> PushResult<PushPayload>
where
    ReadFile: Fn(::std::path::PathBuf) -> ReadFut,
    ReadFut: Future<Output = std::io::Result<Vec<u8>>>,
{
    let code_artifacts = code_artifacts_from_manifest_with_reader(manifest_path, read_file).await?;
    PushPayload::from_code_artifacts(entity_id, code_artifacts)
}

pub fn build_activation_payload(
    component: GvmComponentId,
    function: &str,
    args_bytes: Vec<u8>,
) -> Result<ActivationPayload> {
    Ok(ActivationPayload::builder()
        .component_id(component)
        .function(function)
        .args_bytes(args_bytes)
        .build())
}

pub fn build_view_payload(
    component: GvmComponentId,
    function: &str,
    args_bytes: Vec<u8>,
    sender_account: GvmAccount,
) -> Result<ViewPayload> {
    Ok(ViewPayload::builder()
        .component_id(component)
        .function(function)
        .args_bytes(args_bytes)
        .sender_account(sender_account)
        .build())
}

pub fn encode_args<T: BorshSerialize>(args: &T) -> Result<Vec<u8>> {
    borsh::to_vec(args).map_err(|err| SdkError::Encode(err.to_string()))
}
