use client_sdk_macros::generate_component_client;

#[generate_component_client("../fixtures/counter.abi.json")]
mod counter {
    fn existing() {}
}

fn main() {}
