#![expect(clippy::allow_attributes, reason = "generated code from tonic-build")]
#![allow(
    clippy::all,
    clippy::clone_on_ref_ptr,
    clippy::pedantic,
    clippy::nursery,
    clippy::shadow_reuse,
    clippy::shadow_same,
    clippy::shadow_unrelated,
    unused_qualifications
)]

tonic::include_proto!("gen.rpc.v1");

pub const FILE_DESCRIPTOR_SET: &[u8] = tonic::include_file_descriptor_set!("gen_rpc_descriptor");
