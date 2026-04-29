//! Binary to generate OpenRPC specification from the validator RPC proto schema.

use clap::{Parser, ValueEnum};
use serde_json::to_string_pretty;
use std::{
    fs::{File, read_to_string},
    io::Write,
};

#[cfg(feature = "openrpc")]
use gen_rpc_client::openrpc::GenRpcApiProjectMetadata;

#[derive(Debug, Parser, Clone, Copy, ValueEnum)]
enum Action {
    Print,
    Test,
    Record,
}

#[derive(Debug, Parser)]
#[clap(
    name = "Gen OpenRPC generator",
    about = "Generate OpenRPC specification for Gen Validator RPC API"
)]
struct Options {
    #[clap(value_enum, default_value = "Record", ignore_case = true)]
    action: Action,
}

const FILE_PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/spec/openrpc.json");
const VERSION: &str = rpc_types::RPC_PROTOCOL_VERSION;

#[expect(
    clippy::disallowed_methods,
    reason = "Synchronous CLI binary, not running in any async runtime"
)]
#[cfg(feature = "openrpc")]
fn main() {
    let options = Options::parse();

    let open_rpc = GenRpcApiProjectMetadata::generate_openrpc_spec(VERSION);
    let content = to_string_pretty(&open_rpc).expect("failed to serialize OpenRPC spec");

    match options.action {
        Action::Print => {
            println!("{content}");
        }
        Action::Record => {
            let mut f = File::create(FILE_PATH).expect("failed to create spec file");
            writeln!(f, "{content}").expect("failed to write spec file");
        }
        Action::Test => {
            let reference = read_to_string(FILE_PATH).expect("failed to read reference spec file");
            let test_content = format!("{content}\n");
            assert_eq!(
                &reference, &test_content,
                "OpenRPC spec is out of date. Run with 'record' action to update."
            );
        }
    }
}

#[cfg(not(feature = "openrpc"))]
fn main() {
    eprintln!("This binary requires the 'openrpc' feature to be enabled.");
    eprintln!("Run with: cargo run --features openrpc --example generate-json-rpc-spec");
    std::process::exit(1);
}
