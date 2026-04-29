fn main() -> Result<(), Box<dyn std::error::Error>> {
    let proto_dir = "./proto";
    let protovalidate_proto = "./proto/buf/validate/validate.proto";
    let types_proto = "./proto/types.proto";
    let gen_rpc_proto = "./proto/gen_rpc.proto";
    let internal_gen_rpc_proto = "./proto/internal_gen_rpc.proto";
    let out_dir = std::path::PathBuf::from(std::env::var("OUT_DIR")?);
    let include_paths = build_include_paths(proto_dir);

    tonic_build::configure()
        .build_client(true)
        .build_server(true)
        .file_descriptor_set_path(out_dir.join("gen_rpc_descriptor.bin"))
        .compile_protos(
            &[types_proto, gen_rpc_proto, internal_gen_rpc_proto],
            &include_paths,
        )?;

    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={protovalidate_proto}");
    println!("cargo:rerun-if-changed={types_proto}");
    println!("cargo:rerun-if-changed={gen_rpc_proto}");
    println!("cargo:rerun-if-changed={internal_gen_rpc_proto}");

    Ok(())
}

fn build_include_paths(proto_dir: &str) -> Vec<String> {
    let mut include_paths = vec![proto_dir.to_owned()];

    if let Ok(protoc_include) = std::env::var("PROTOC_INCLUDE") {
        include_paths.push(protoc_include);
    }

    for include_root in [
        "/usr/include",
        "/usr/local/include",
        "/opt/homebrew/include",
        "/opt/local/include",
    ] {
        let google_protobuf_path = std::path::Path::new(include_root).join("google/protobuf");
        if google_protobuf_path.exists() && !include_paths.iter().any(|path| path == include_root) {
            include_paths.push(include_root.to_owned());
        }
    }

    include_paths
}
