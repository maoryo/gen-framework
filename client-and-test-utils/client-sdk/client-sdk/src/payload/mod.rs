mod activation;
mod deploy;
mod dynamic;
mod from_component_id;
mod install;
mod push;
mod typed_activation;
mod typed_view;
mod view;

pub use activation::ActivationPayload;
pub use deploy::DeployPayload;
pub use dynamic::{
    build_activation_payload, build_view_payload, encode_args,
    push_payload_from_manifest_with_reader,
};
pub use from_component_id::FromComponentId;
pub use install::InstallPayload;
pub use push::PushPayload;
pub use typed_activation::TypedActivationPayload;
pub use typed_view::TypedViewPayload;
pub use view::ViewPayload;

#[cfg(test)]
mod tests;
