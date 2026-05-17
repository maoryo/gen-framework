//! Integration tests for dynamic-codecs.
//!
//! These tests use ABI JSON strings to simulate how the CLI would interact with the library.
//! Unlike unit tests that use the builder API, these tests parse JSON ABIs to exercise
//! the full path from JSON → ABI → encode/decode.

use borsh::{BorshDeserialize, BorshSerialize};
use dynamic_codecs::{DynamicValue, EnumFields, args_from_object, decode_result, encode_args};
use gen_contract_metadata::abi::abi_v1::AbiContract;
use serde_json::{Value, json};

// =============================================================================
// Test ABIs as JSON - simulates reading from contract metadata
// =============================================================================

const COUNTER_ABI: &str = r#"{
    "contract_name": "counter",
    "encoding": "Borsh",
    "module_name": "default",
    "component_type_index": 0,
    "contract_version": "1.0.0",
    "methods": [
        {
            "name": "set",
            "access_modifier": "public",
            "params": [{"name": "value", "type": {"primitive": "u64"}}],
            "returns": [],
            "is_async": false
        },
        {
            "name": "get",
            "access_modifier": "view",
            "params": [],
            "returns": [{"name": "value", "type": {"primitive": "u64"}}],
            "is_async": false
        }
    ],
    "types": []
}"#;

const PLAYER_ABI: &str = r#"{
    "contract_name": "game",
    "encoding": "Borsh",
    "module_name": "default",
    "component_type_index": 0,
    "contract_version": "1.0.0",
    "methods": [
        {
            "name": "set_player",
            "access_modifier": "public",
            "params": [{"name": "player", "type": {"named": "Player"}}],
            "returns": [],
            "is_async": false
        },
        {
            "name": "get_player",
            "access_modifier": "view",
            "params": [],
            "returns": [{"name": "player", "type": {"named": "Player"}}],
            "is_async": false
        },
        {
            "name": "get_players",
            "access_modifier": "view",
            "params": [],
            "returns": [{"name": "players", "type": {"vector": {"named": "Player"}}}],
            "is_async": false
        }
    ],
    "types": [
        {
            "name": "Player",
            "docs": [],
            "def": {
                "struct": {
                    "fields": [
                        {"name": "name", "type": {"primitive": "string"}, "docs": []},
                        {"name": "score", "type": {"primitive": "u64"}, "docs": []}
                    ]
                }
            }
        }
    ]
}"#;

const STATUS_ABI: &str = r#"{
    "contract_name": "status",
    "encoding": "Borsh",
    "module_name": "default",
    "component_type_index": 0,
    "contract_version": "1.0.0",
    "methods": [
        {
            "name": "set_status",
            "access_modifier": "public",
            "params": [{"name": "status", "type": {"named": "Status"}}],
            "returns": [],
            "is_async": false
        },
        {
            "name": "get_status",
            "access_modifier": "view",
            "params": [],
            "returns": [{"name": "status", "type": {"named": "Status"}}],
            "is_async": false
        }
    ],
    "types": [
        {
            "name": "Status",
            "docs": [],
            "def": {
                "enum": {
                    "variants": [
                        {"name": "Active", "fields": null, "docs": []},
                        {"name": "Inactive", "fields": null, "docs": []},
                        {"name": "WithData", "fields": {"tuple": [{"primitive": "u64"}]}, "docs": []}
                    ]
                }
            }
        }
    ]
}"#;

const COMPLEX_ABI: &str = r#"{
    "contract_name": "complex",
    "encoding": "Borsh",
    "module_name": "default",
    "component_type_index": 0,
    "contract_version": "1.0.0",
    "methods": [
        {
            "name": "process",
            "access_modifier": "public",
            "params": [
                {"name": "items", "type": {"vector": {"primitive": "u32"}}},
                {"name": "maybe", "type": {"option": {"primitive": "string"}}},
                {"name": "bytes", "type": {"array": {"inner": {"primitive": "u8"}, "length": 4}}}
            ],
            "returns": [],
            "is_async": false
        },
        {
            "name": "get_nested",
            "access_modifier": "view",
            "params": [],
            "returns": [{"name": "data", "type": {"option": {"vector": {"named": "Player"}}}}],
            "is_async": false
        }
    ],
    "types": [
        {
            "name": "Player",
            "docs": [],
            "def": {
                "struct": {
                    "fields": [
                        {"name": "name", "type": {"primitive": "string"}, "docs": []},
                        {"name": "score", "type": {"primitive": "u64"}, "docs": []}
                    ]
                }
            }
        }
    ]
}"#;

// =============================================================================
// Reference Types - For comparison with Borsh
// =============================================================================

#[derive(Debug, Clone, PartialEq, BorshSerialize, BorshDeserialize)]
struct Player {
    name: String,
    score: u64,
}

#[derive(Debug, Clone, PartialEq, BorshSerialize, BorshDeserialize)]
enum Status {
    Active,
    Inactive,
    WithData(u64),
}

// =============================================================================
// Basic Encoding/Decoding Tests
// =============================================================================

#[test]
fn encode_and_decode_primitive() {
    let abi: AbiContract = serde_json::from_str(COUNTER_ABI).expect("parse ABI");

    // Encode
    let encoded = encode_args(&abi, "set", &[json!(42u64)]).expect("encode");
    let expected = borsh::to_vec(&42u64).expect("borsh encode");
    assert_eq!(encoded, expected, "encoding should match borsh::to_vec");

    // Decode
    let bytes = borsh::to_vec(&123u64).expect("borsh encode");
    let result = decode_result(&abi, "get", &bytes).expect("decode");
    assert_eq!(result, DynamicValue::U64(123));

    // Verify JSON conversion
    assert_eq!(result.to_json(), json!("123"));
}

#[test]
fn encode_and_decode_struct() {
    let abi: AbiContract = serde_json::from_str(PLAYER_ABI).expect("parse ABI");

    // Create expected bytes using reference type
    let player = Player {
        name: "Alice".to_string(),
        score: 100,
    };
    let expected_bytes = borsh::to_vec(&player).expect("borsh encode");

    // Encode using dynamic-codecs (Borsh codec)
    let encoded = encode_args(
        &abi,
        "set_player",
        &[json!({"name": "Alice", "score": "100"})],
    )
    .expect("encode");

    assert_eq!(
        encoded, expected_bytes,
        "dynamic encoding should match static borsh encoding"
    );

    // Decode using dynamic-codecs (Borsh codec)
    let decoded = decode_result(&abi, "get_player", &expected_bytes).expect("decode");

    // Verify structure
    match &decoded {
        DynamicValue::Struct { fields, .. } => {
            assert_eq!(fields.len(), 2);
            assert_eq!(
                fields[0],
                (
                    "name".to_string(),
                    DynamicValue::String("Alice".to_string())
                )
            );
            assert_eq!(fields[1], ("score".to_string(), DynamicValue::U64(100)));
        }
        _ => panic!("expected Struct, got {decoded:?}"),
    }

    // Verify JSON round-trip
    let json = decoded.to_json();
    assert_eq!(json["name"], "Alice");
    assert_eq!(json["score"], "100");
}

#[test]
fn encode_and_decode_enum() {
    let abi: AbiContract = serde_json::from_str(STATUS_ABI).expect("parse ABI");

    // Test unit variant
    {
        let expected_bytes = borsh::to_vec(&Status::Active).expect("borsh encode");
        let encoded = encode_args(&abi, "set_status", &[json!("Active")]).expect("encode");
        assert_eq!(encoded, expected_bytes);

        let decoded = decode_result(&abi, "get_status", &encoded).expect("decode");
        match &decoded {
            DynamicValue::Enum {
                variant,
                variant_index,
                fields,
                ..
            } => {
                assert_eq!(variant, "Active");
                assert_eq!(*variant_index, 0);
                assert_eq!(*fields, EnumFields::Unit);
            }
            _ => panic!("expected Enum"),
        }
        assert_eq!(decoded.to_json(), json!("Active"));
    }

    // Test tuple variant
    {
        let expected_bytes = borsh::to_vec(&Status::WithData(999)).expect("borsh encode");
        let encoded =
            encode_args(&abi, "set_status", &[json!({"WithData": ["999"]})]).expect("encode");
        assert_eq!(encoded, expected_bytes);

        let decoded = decode_result(&abi, "get_status", &encoded).expect("decode");
        match &decoded {
            DynamicValue::Enum {
                variant,
                variant_index,
                fields,
                ..
            } => {
                assert_eq!(variant, "WithData");
                assert_eq!(*variant_index, 2);
                assert_eq!(*fields, EnumFields::Tuple(vec![DynamicValue::U64(999)]));
            }
            _ => panic!("expected Enum"),
        }
        assert_eq!(decoded.to_json(), json!({"WithData": ["999"]}));
    }
}

// =============================================================================
// Complex Type Tests
// =============================================================================

#[test]
fn encode_multiple_params() {
    let abi: AbiContract = serde_json::from_str(COMPLEX_ABI).expect("parse ABI");

    // Test encoding multiple parameters of different types
    let encoded = encode_args(
        &abi,
        "process",
        &[
            json!([1, 2, 3, 4, 5]),          // Vec<u32>
            json!("hello"),                  // Option<String> as Some
            json!([0xDE, 0xAD, 0xBE, 0xEF]), // [u8; 4]
        ],
    )
    .expect("encode");

    // Verify by manually constructing expected bytes
    let mut expected = Vec::new();
    // Vec<u32>: length + elements
    expected.extend_from_slice(&5u32.to_le_bytes());
    for i in 1u32..=5 {
        expected.extend_from_slice(&i.to_le_bytes());
    }
    // Option<String>: Some tag + string
    expected.push(1u8);
    expected.extend_from_slice(&5u32.to_le_bytes()); // "hello" length
    expected.extend_from_slice(b"hello");
    // [u8; 4]: no length prefix
    expected.extend_from_slice(&[0xDE, 0xAD, 0xBE, 0xEF]);

    assert_eq!(encoded, expected);
}

#[test]
fn decode_nested_option_vector() {
    let abi: AbiContract = serde_json::from_str(COMPLEX_ABI).expect("parse ABI");

    // Create Some([Player, Player])
    let players = vec![
        Player {
            name: "Bob".to_string(),
            score: 50,
        },
        Player {
            name: "Carol".to_string(),
            score: 75,
        },
    ];
    let data: Option<Vec<Player>> = Some(players);
    let bytes = borsh::to_vec(&data).expect("borsh encode");

    let decoded = decode_result(&abi, "get_nested", &bytes).expect("decode");

    // Verify structure
    match &decoded {
        DynamicValue::Option(Some(inner)) => match inner.as_ref() {
            DynamicValue::Vector(elements) => {
                assert_eq!(elements.len(), 2);
                // Check first player
                match &elements[0] {
                    DynamicValue::Struct { fields, .. } => {
                        assert_eq!(
                            fields[0],
                            ("name".to_string(), DynamicValue::String("Bob".to_string()))
                        );
                        assert_eq!(fields[1], ("score".to_string(), DynamicValue::U64(50)));
                    }
                    _ => panic!("expected Struct"),
                }
            }
            _ => panic!("expected Vector"),
        },
        _ => panic!("expected Option(Some)"),
    }

    // Verify JSON output
    let json = decoded.to_json();
    assert!(json.is_array());
    assert_eq!(json[0]["name"], "Bob");
    assert_eq!(json[1]["name"], "Carol");
}

#[test]
fn decode_none_option() {
    let abi: AbiContract = serde_json::from_str(COMPLEX_ABI).expect("parse ABI");

    let data: Option<Vec<Player>> = None;
    let bytes = borsh::to_vec(&data).expect("borsh encode");

    let decoded = decode_result(&abi, "get_nested", &bytes).expect("decode");

    assert_eq!(decoded, DynamicValue::Option(None));
    assert_eq!(decoded.to_json(), Value::Null);
}

#[test]
fn decode_vector_of_structs() {
    let abi: AbiContract = serde_json::from_str(PLAYER_ABI).expect("parse ABI");

    let players = vec![
        Player {
            name: "A".to_string(),
            score: 1,
        },
        Player {
            name: "B".to_string(),
            score: 2,
        },
        Player {
            name: "C".to_string(),
            score: 3,
        },
    ];
    let bytes = borsh::to_vec(&players).expect("borsh encode");

    let decoded = decode_result(&abi, "get_players", &bytes).expect("decode");

    match decoded {
        DynamicValue::Vector(elements) => {
            assert_eq!(elements.len(), 3);
            for (i, elem) in elements.iter().enumerate() {
                let expected_name = ((b'A' as usize).saturating_add(i) as u8) as char;
                let expected_score = (i as u64).saturating_add(1);
                let json = elem.to_json();
                assert_eq!(json["name"], expected_name.to_string());
                assert_eq!(json["score"], expected_score.to_string());
            }
        }
        _ => panic!("expected Vector"),
    }
}

// =============================================================================
// Round-Trip Tests
// =============================================================================

#[test]
fn roundtrip_struct() {
    let abi: AbiContract = serde_json::from_str(PLAYER_ABI).expect("parse ABI");

    let input = json!({"name": "TestUser", "score": "12345"});
    let encoded = encode_args(&abi, "set_player", std::slice::from_ref(&input)).expect("encode");
    let decoded = decode_result(&abi, "get_player", &encoded).expect("decode");

    assert_eq!(decoded.to_json(), input);
}

#[test]
fn roundtrip_enum_all_variants() {
    let abi: AbiContract = serde_json::from_str(STATUS_ABI).expect("parse ABI");

    // Unit variants
    for variant in &["Active", "Inactive"] {
        let input = json!(variant);
        let encoded =
            encode_args(&abi, "set_status", std::slice::from_ref(&input)).expect("encode");
        let decoded = decode_result(&abi, "get_status", &encoded).expect("decode");
        assert_eq!(decoded.to_json(), input, "failed for variant {variant}");
    }

    // Tuple variant
    let input = json!({"WithData": ["42"]});
    let encoded = encode_args(&abi, "set_status", std::slice::from_ref(&input)).expect("encode");
    let decoded = decode_result(&abi, "get_status", &encoded).expect("decode");
    assert_eq!(decoded.to_json(), input);
}

// =============================================================================
// Error Case Tests
// =============================================================================

#[test]
fn error_method_not_found() {
    let abi: AbiContract = serde_json::from_str(COUNTER_ABI).expect("parse ABI");

    let result = encode_args(&abi, "nonexistent", &[]);
    assert!(result.is_err());
    let err = result.unwrap_err().to_string();
    assert!(
        err.contains("not found"),
        "error should mention 'not found': {err}"
    );
}

#[test]
fn error_argument_count_mismatch() {
    let abi: AbiContract = serde_json::from_str(COUNTER_ABI).expect("parse ABI");

    // Too few arguments
    let result_few_args = encode_args(&abi, "set", &[]);
    assert!(result_few_args.is_err());
    let err = result_few_args.unwrap_err().to_string();
    assert!(
        err.contains("expects") && err.contains("arguments"),
        "error should mention argument mismatch: {err}"
    );

    // Too many arguments
    let result_many_args = encode_args(&abi, "set", &[json!(1), json!(2)]);
    assert!(result_many_args.is_err());
}

#[test]
fn error_type_mismatch() {
    let abi: AbiContract = serde_json::from_str(COUNTER_ABI).expect("parse ABI");

    // String where u64 expected
    let result = encode_args(&abi, "set", &[json!("not a number")]);
    assert!(result.is_err());
    let err = result.unwrap_err().to_string();
    assert!(
        err.contains("mismatch") || err.contains("cannot parse"),
        "error should indicate type issue: {err}"
    );
}

#[test]
fn error_invalid_enum_variant() {
    let abi: AbiContract = serde_json::from_str(STATUS_ABI).expect("parse ABI");

    let result = encode_args(&abi, "set_status", &[json!("InvalidVariant")]);
    assert!(result.is_err());
    let err = result.unwrap_err().to_string();
    assert!(
        err.contains("Invalid enum variant"),
        "error should mention invalid variant: {err}"
    );
}

#[test]
fn error_array_length_mismatch() {
    let abi: AbiContract = serde_json::from_str(COMPLEX_ABI).expect("parse ABI");

    // Wrong array length (need 4, providing 2)
    let result = encode_args(
        &abi,
        "process",
        &[
            json!([1, 2, 3]), // Vec
            json!(null),      // Option
            json!([1, 2]),    // Array - wrong length!
        ],
    );
    assert!(result.is_err());
    let err = result.unwrap_err().to_string();
    assert!(
        err.contains("length"),
        "error should mention length mismatch: {err}"
    );
}

#[test]
fn error_unexpected_end_of_input() {
    let abi: AbiContract = serde_json::from_str(COUNTER_ABI).expect("parse ABI");

    // Truncated data (u64 needs 8 bytes, providing 4)
    let truncated = borsh::to_vec(&42u32).expect("borsh encode");
    let result = decode_result(&abi, "get", &truncated);
    assert!(result.is_err());
    let err = result.unwrap_err().to_string();
    assert!(
        err.contains("end of input") || err.contains("Unexpected length"),
        "error should indicate truncation: {err}"
    );
}

// =============================================================================
// Edge Cases
// =============================================================================

#[test]
fn encode_empty_string() {
    let abi_json = r#"{
        "contract_name": "test",
        "encoding": "Borsh",
        "module_name": "default",
        "component_type_index": 0,
        "contract_version": "1.0.0",
        "methods": [{
            "name": "set_name",
            "access_modifier": "public",
            "params": [{"name": "name", "type": {"primitive": "string"}}],
            "returns": [],
            "is_async": false
        }],
        "types": []
    }"#;
    let abi: AbiContract = serde_json::from_str(abi_json).expect("parse ABI");

    let encoded = encode_args(&abi, "set_name", &[json!("")]).expect("encode");
    let expected = borsh::to_vec(&String::new()).expect("borsh encode");
    assert_eq!(encoded, expected);
}

#[test]
fn encode_empty_vector() {
    let abi: AbiContract = serde_json::from_str(COMPLEX_ABI).expect("parse ABI");

    let encoded = encode_args(
        &abi,
        "process",
        &[
            json!([]),           // Empty Vec<u32>
            json!(null),         // None
            json!([0, 0, 0, 0]), // Array
        ],
    )
    .expect("encode");

    // Empty vector: just length 0
    let mut expected = Vec::new();
    expected.extend_from_slice(&0u32.to_le_bytes()); // empty vector length
    expected.push(0u8); // None tag
    expected.extend_from_slice(&[0, 0, 0, 0]); // array

    assert_eq!(encoded, expected);
}

#[test]
fn encode_unicode_string() {
    let abi_json = r#"{
        "contract_name": "test",
        "encoding": "Borsh",
        "module_name": "default",
        "component_type_index": 0,
        "contract_version": "1.0.0",
        "methods": [{
            "name": "set_name",
            "access_modifier": "public",
            "params": [{"name": "name", "type": {"primitive": "string"}}],
            "returns": [],
            "is_async": false
        }],
        "types": []
    }"#;
    let abi: AbiContract = serde_json::from_str(abi_json).expect("parse ABI");

    let unicode_string = "こんにちは世界 🌍 Γειά σου κόσμε";
    let encoded = encode_args(&abi, "set_name", &[json!(unicode_string)]).expect("encode");
    let expected = borsh::to_vec(&unicode_string.to_string()).expect("borsh encode");
    assert_eq!(encoded, expected);
}

#[test]
fn encode_large_numbers_as_strings() {
    // u128 values that exceed JSON number precision must be passed as strings
    let abi_json = r#"{
        "contract_name": "test",
        "encoding": "Borsh",
        "module_name": "default",
        "component_type_index": 0,
        "contract_version": "1.0.0",
        "methods": [{
            "name": "set_amount",
            "access_modifier": "public",
            "params": [{"name": "amount", "type": {"primitive": "u128"}}],
            "returns": [],
            "is_async": false
        }],
        "types": []
    }"#;
    let abi: AbiContract = serde_json::from_str(abi_json).expect("parse ABI");

    let large_value = u128::MAX;
    let encoded =
        encode_args(&abi, "set_amount", &[json!(large_value.to_string())]).expect("encode");
    let expected = borsh::to_vec(&large_value).expect("borsh encode");
    assert_eq!(encoded, expected);
}

// =============================================================================
// Additional Test Scenarios
// =============================================================================

/// Test enum with named variant (struct-style fields)
#[test]
fn encode_and_decode_named_enum_variant() {
    #[derive(Debug, Clone, PartialEq, BorshSerialize, BorshDeserialize)]
    enum Event {
        Transfer {
            from: String,
            to: String,
            amount: u64,
        },
    }

    let abi_json = r#"{
        "contract_name": "events",
        "encoding": "Borsh",
        "module_name": "default",
        "component_type_index": 0,
        "contract_version": "1.0.0",
        "methods": [
            {
                "name": "set_event",
                "access_modifier": "public",
                "params": [{"name": "event", "type": {"named": "Event"}}],
                "returns": [],
                "is_async": false
            },
            {
                "name": "get_event",
                "access_modifier": "view",
                "params": [],
                "returns": [{"name": "event", "type": {"named": "Event"}}],
                "is_async": false
            }
        ],
        "types": [
            {
                "name": "Event",
                "docs": [],
                "def": {
                    "enum": {
                        "variants": [
                            {
                                "name": "Transfer",
                                "fields": {
                                    "named": [
                                        {"name": "from", "type": {"primitive": "string"}, "docs": []},
                                        {"name": "to", "type": {"primitive": "string"}, "docs": []},
                                        {"name": "amount", "type": {"primitive": "u64"}, "docs": []}
                                    ]
                                },
                                "docs": []
                            }
                        ]
                    }
                }
            }
        ]
    }"#;
    let abi: AbiContract = serde_json::from_str(abi_json).expect("parse ABI");

    // Test encoding
    let input = json!({"Transfer": {"from": "alice", "to": "bob", "amount": "100"}});
    let encoded = encode_args(&abi, "set_event", std::slice::from_ref(&input)).expect("encode");

    // Compare with borsh encoding
    let event = Event::Transfer {
        from: "alice".to_string(),
        to: "bob".to_string(),
        amount: 100,
    };
    let expected = borsh::to_vec(&event).expect("borsh encode");
    assert_eq!(encoded, expected);

    // Test decoding
    let decoded = decode_result(&abi, "get_event", &encoded).expect("decode");
    assert_eq!(decoded.to_json(), input);
}

/// Test method with multiple return values
#[test]
fn decode_multiple_return_values() {
    let abi_json = r#"{
        "contract_name": "multi",
        "encoding": "Borsh",
        "module_name": "default",
        "component_type_index": 0,
        "contract_version": "1.0.0",
        "methods": [
            {
                "name": "get_pair",
                "access_modifier": "view",
                "params": [],
                "returns": [
                    {"name": "count", "type": {"primitive": "u64"}},
                    {"name": "name", "type": {"primitive": "string"}}
                ],
                "is_async": false
            }
        ],
        "types": []
    }"#;
    let abi: AbiContract = serde_json::from_str(abi_json).expect("parse ABI");

    // Manually construct the encoded bytes: u64 followed by String
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&42u64.to_le_bytes());
    bytes.extend_from_slice(&5u32.to_le_bytes()); // string length
    bytes.extend_from_slice(b"hello");

    let decoded = decode_result(&abi, "get_pair", &bytes).expect("decode");

    // Multiple returns come back as a Tuple
    match decoded {
        DynamicValue::Tuple(values) => {
            assert_eq!(values.len(), 2);
            assert_eq!(values[0], DynamicValue::U64(42));
            assert_eq!(values[1], DynamicValue::String("hello".to_string()));
        }
        _ => panic!("expected Tuple for multiple returns"),
    }
}

/// Test deeply nested types: Option<Vec<Option<Item>>>
#[test]
fn encode_and_decode_deeply_nested_types() {
    let abi_json = r#"{
        "contract_name": "nested",
        "encoding": "Borsh",
        "module_name": "default",
        "component_type_index": 0,
        "contract_version": "1.0.0",
        "methods": [
            {
                "name": "set_data",
                "access_modifier": "public",
                "params": [{"name": "data", "type": {"option": {"vector": {"option": {"named": "Item"}}}}}],
                "returns": [],
                "is_async": false
            },
            {
                "name": "get_data",
                "access_modifier": "view",
                "params": [],
                "returns": [{"name": "data", "type": {"option": {"vector": {"option": {"named": "Item"}}}}}],
                "is_async": false
            }
        ],
        "types": [
            {
                "name": "Item",
                "docs": [],
                "def": {
                    "struct": {
                        "fields": [
                            {"name": "id", "type": {"primitive": "u32"}, "docs": []}
                        ]
                    }
                }
            }
        ]
    }"#;
    let abi: AbiContract = serde_json::from_str(abi_json).expect("parse ABI");

    // Test Some([Some(Item), None, Some(Item)])
    // For Option, non-null JSON = Some, null JSON = None
    // So input is: [{"id": 1}, null, {"id": 3}] for Some(Vec<Option<Item>>)
    let input = json!([{"id": 1}, null, {"id": 3}]);
    let encoded = encode_args(&abi, "set_data", std::slice::from_ref(&input)).expect("encode");

    // Decode and verify round-trip
    let decoded = decode_result(&abi, "get_data", &encoded).expect("decode");
    let output = decoded.to_json();

    // Option(Some) unwraps to the inner value in JSON
    assert!(output.is_array());
    let arr = output.as_array().unwrap();
    assert_eq!(arr.len(), 3);
    assert_eq!(arr[0], json!({"id": 1}));
    assert!(arr[1].is_null());
    assert_eq!(arr[2], json!({"id": 3}));
}

/// Test empty struct
#[test]
fn encode_and_decode_empty_struct() {
    #[derive(Debug, Clone, PartialEq, BorshSerialize, BorshDeserialize)]
    struct Empty {}

    let abi_json = r#"{
        "contract_name": "empty",
        "encoding": "Borsh",
        "module_name": "default",
        "component_type_index": 0,
        "contract_version": "1.0.0",
        "methods": [
            {
                "name": "set_empty",
                "access_modifier": "public",
                "params": [{"name": "value", "type": {"named": "Empty"}}],
                "returns": [],
                "is_async": false
            },
            {
                "name": "get_empty",
                "access_modifier": "view",
                "params": [],
                "returns": [{"name": "value", "type": {"named": "Empty"}}],
                "is_async": false
            }
        ],
        "types": [
            {
                "name": "Empty",
                "docs": [],
                "def": {
                    "struct": {
                        "fields": []
                    }
                }
            }
        ]
    }"#;
    let abi: AbiContract = serde_json::from_str(abi_json).expect("parse ABI");

    // Empty struct encodes to empty bytes
    let encoded = encode_args(&abi, "set_empty", &[json!({})]).expect("encode");
    let expected = borsh::to_vec(&Empty {}).expect("borsh encode");
    assert_eq!(encoded, expected);
    assert!(encoded.is_empty());

    // Decode empty struct
    let decoded = decode_result(&abi, "get_empty", &encoded).expect("decode");
    assert_eq!(decoded.to_json(), json!({}));
}

/// Test single-variant enum
#[test]
fn encode_and_decode_single_variant_enum() {
    #[derive(Debug, Clone, PartialEq, BorshSerialize, BorshDeserialize)]
    enum Single {
        Only,
    }

    let abi_json = r#"{
        "contract_name": "single",
        "encoding": "Borsh",
        "module_name": "default",
        "component_type_index": 0,
        "contract_version": "1.0.0",
        "methods": [
            {
                "name": "set_single",
                "access_modifier": "public",
                "params": [{"name": "value", "type": {"named": "Single"}}],
                "returns": [],
                "is_async": false
            },
            {
                "name": "get_single",
                "access_modifier": "view",
                "params": [],
                "returns": [{"name": "value", "type": {"named": "Single"}}],
                "is_async": false
            }
        ],
        "types": [
            {
                "name": "Single",
                "docs": [],
                "def": {
                    "enum": {
                        "variants": [
                            {"name": "Only", "fields": null, "docs": []}
                        ]
                    }
                }
            }
        ]
    }"#;
    let abi: AbiContract = serde_json::from_str(abi_json).expect("parse ABI");

    // Encode
    let encoded = encode_args(&abi, "set_single", &[json!("Only")]).expect("encode");
    let expected = borsh::to_vec(&Single::Only).expect("borsh encode");
    assert_eq!(encoded, expected);

    // Decode
    let decoded = decode_result(&abi, "get_single", &encoded).expect("decode");
    assert_eq!(decoded.to_json(), json!("Only"));
}

// =============================================================================
// Nested Named Types Tests
// =============================================================================

#[test]
fn encode_decode_nested_named_types() {
    // Test that struct fields can reference other named types
    const NESTED_ABI: &str = r#"{
        "contract_name": "nested",
        "encoding": "Borsh",
        "module_name": "default",
        "component_type_index": 0,
        "contract_version": "1.0.0",
        "methods": [
            {
                "name": "set_container",
                "access_modifier": "public",
                "params": [{"name": "container", "type": {"named": "Container"}}],
                "returns": [],
                "is_async": false
            },
            {
                "name": "get_container",
                "access_modifier": "view",
                "params": [],
                "returns": [{"name": "container", "type": {"named": "Container"}}],
                "is_async": false
            }
        ],
        "types": [
            {
                "name": "Item",
                "docs": [],
                "def": {
                    "struct": {
                        "fields": [
                            {"name": "id", "type": {"primitive": "u64"}, "docs": []},
                            {"name": "name", "type": {"primitive": "string"}, "docs": []}
                        ]
                    }
                }
            },
            {
                "name": "Container",
                "docs": [],
                "def": {
                    "struct": {
                        "fields": [
                            {"name": "items", "type": {"vector": {"named": "Item"}}, "docs": []},
                            {"name": "owner", "type": {"named": "Item"}, "docs": []}
                        ]
                    }
                }
            }
        ]
    }"#;

    let abi: AbiContract = serde_json::from_str(NESTED_ABI).expect("parse ABI");

    // Encode a container with nested named types
    let input = json!({
        "items": [
            {"id": "1", "name": "item1"},
            {"id": "2", "name": "item2"}
        ],
        "owner": {"id": "0", "name": "owner"}
    });

    let encoded = encode_args(&abi, "set_container", std::slice::from_ref(&input)).expect("encode");

    // Decode and verify round-trip
    let decoded = decode_result(&abi, "get_container", &encoded).expect("decode");
    let output = decoded.to_json();

    assert_eq!(input, output);
}

#[test]
fn encode_decode_container_type_definition_with_named_types() {
    // Test that type definitions that ARE container types (Vector/Array/Tuple/Option)
    // containing Named/Imported types can be decoded/parsed.
    // This tests decode_definition() which is called when decoding a ResolvedType::Definition
    // that points to a type definition with a container type (not a struct/enum).
    const CONTAINER_TYPE_ABI: &str = r#"{
        "contract_name": "container_types",
        "encoding": "Borsh",
        "module_name": "default",
        "component_type_index": 0,
        "contract_version": "1.0.0",
        "methods": [
            {
                "name": "set_item_list",
                "access_modifier": "public",
                "params": [{"name": "items", "type": {"named": "ItemList"}}],
                "returns": [],
                "is_async": false
            },
            {
                "name": "get_item_list",
                "access_modifier": "view",
                "params": [],
                "returns": [{"name": "items", "type": {"named": "ItemList"}}],
                "is_async": false
            },
            {
                "name": "set_maybe_item",
                "access_modifier": "public",
                "params": [{"name": "item", "type": {"named": "MaybeItem"}}],
                "returns": [],
                "is_async": false
            },
            {
                "name": "get_maybe_item",
                "access_modifier": "view",
                "params": [],
                "returns": [{"name": "item", "type": {"named": "MaybeItem"}}],
                "is_async": false
            }
        ],
        "types": [
            {
                "name": "Item",
                "docs": [],
                "def": {
                    "struct": {
                        "fields": [
                            {"name": "id", "type": {"primitive": "u64"}, "docs": []},
                            {"name": "name", "type": {"primitive": "string"}, "docs": []}
                        ]
                    }
                }
            },
            {
                "name": "ItemList",
                "docs": [],
                "def": {"vector": {"named": "Item"}}
            },
            {
                "name": "MaybeItem",
                "docs": [],
                "def": {"option": {"named": "Item"}}
            }
        ]
    }"#;

    let abi: AbiContract = serde_json::from_str(CONTAINER_TYPE_ABI).expect("parse ABI");

    // Test Vector<Named> type definition - when method returns Named("ItemList"),
    // it resolves to ResolvedType::Definition which calls decode_definition() with Vector(Named("Item"))
    // Note: We need ItemList as a separate type definition (not inline) to test the bug path where
    // decode_definition() receives a container type containing Named types. If we used
    // {"vector": {"named": "Item"}} directly in the method signature, it would resolve to
    // ResolvedType::Vector and bypass decode_definition() entirely.
    let item_list_input = json!([
        {"id": "1", "name": "item1"},
        {"id": "2", "name": "item2"}
    ]);
    let encoded_list = encode_args(
        &abi,
        "set_item_list",
        std::slice::from_ref(&item_list_input),
    )
    .expect("encode");
    let decoded_list = decode_result(&abi, "get_item_list", &encoded_list).expect("decode");
    let output_list = decoded_list.to_json();
    assert_eq!(item_list_input, output_list);

    // Test Option<Named> type definition
    let maybe_item_input = json!({"id": "42", "name": "maybe_item"});
    let encoded_maybe = encode_args(
        &abi,
        "set_maybe_item",
        std::slice::from_ref(&maybe_item_input),
    )
    .expect("encode");
    let decoded_maybe = decode_result(&abi, "get_maybe_item", &encoded_maybe).expect("decode");
    let output_maybe = decoded_maybe.to_json();
    assert_eq!(maybe_item_input, output_maybe);

    // Test Option<Named> with None
    let none_input = json!(null);
    let encoded_none =
        encode_args(&abi, "set_maybe_item", std::slice::from_ref(&none_input)).expect("encode");
    let decoded_none = decode_result(&abi, "get_maybe_item", &encoded_none).expect("decode");
    let output_none = decoded_none.to_json();
    assert_eq!(none_input, output_none);
}

// =============================================================================
// Fungible Token Deploy Test
// =============================================================================

#[test]
fn encode_fungible_token_deploy_args() {
    // Minimal ABI for fungible token deploy method with required types
    const FUNGIBLE_TOKEN_ABI: &str = r#"{
      "contract_name": "fungible_token",
      "encoding": "Borsh",
      "module_name": "root",
      "component_type_index": 0,
      "contract_version": "1.0",
      "methods": [
        {
          "name": "deploy",
          "access_modifier": "runtime_only",
          "params": [
            {"name": "name", "type": {"primitive": "string"}},
            {"name": "symbol", "type": {"primitive": "string"}},
            {"name": "decimals", "type": {"named": "Decimals"}},
            {"name": "uris", "type": {"named": "Uris"}},
            {"name": "max_supply", "type": {"option": {"named": "AmountInSubunits"}}},
            {"name": "issuer", "type": {"option": {"named": "GvmComponentId"}}}
          ],
          "returns": [],
          "is_async": true
        }
      ],
      "types": [
        {
          "name": "Decimals",
          "docs": ["Number of decimal places for the token."],
          "def": {"tuple": [{"primitive": "u8"}]}
        },
        {
          "name": "AmountInSubunits",
          "docs": [],
          "def": {
            "imported": {
              "path": "genie::AmountInSubunits",
              "layout": {"tuple": [{"primitive": "u128"}]}
            }
          }
        },
        {
          "name": "Uris",
          "docs": ["Optional URI links associated with a token."],
          "def": {
            "struct": {
              "fields": [
                {"name": "icon_uri", "type": {"option": {"primitive": "string"}}, "docs": ["URI to the token's icon/logo image"]},
                {"name": "website_uri", "type": {"option": {"primitive": "string"}}, "docs": ["URI to the token's website"]}
              ]
            }
          }
        },
        {
          "name": "GvmComponentId",
          "docs": [],
          "def": {
            "imported": {
              "path": "genie::GvmComponentId",
              "layout": {
                "struct": {
                  "fields": [
                    {"name": "component_entity_id", "type": {"tuple": [{"tuple": [{"tuple": [{"array": {"inner": {"primitive": "u8"}, "length": 32}}]}]}]}, "docs": []},
                    {"name": "header", "type": {"struct": {"fields": [
                      {"name": "version", "type": {"enum": {"variants": [{"name": "Latest", "docs": []}, {"name": "Specific", "fields": {"tuple": [{"primitive": "u32"}]}, "docs": []}]}}, "docs": []},
                      {"name": "index", "type": {"enum": {"variants": [{"name": "Unspecified", "docs": []}, {"name": "Specified", "fields": {"tuple": [{"tuple": [{"primitive": "u32"}]}]}, "docs": []}]}}, "docs": []},
                      {"name": "contract", "type": {"struct": {"fields": [
                        {"name": "deployer", "type": {"tuple": [{"tuple": [{"tuple": [{"array": {"inner": {"primitive": "u8"}, "length": 32}}]}]}]}, "docs": []},
                        {"name": "index", "type": {"enum": {"variants": [{"name": "Unspecified", "docs": []}, {"name": "Specified", "fields": {"tuple": [{"tuple": [{"primitive": "u32"}]}]}, "docs": []}]}}, "docs": []}
                      ]}}, "docs": []},
                      {"name": "component_code_id", "type": {"struct": {"fields": [
                        {"name": "contract_code_id", "type": {"struct": {"fields": [
                          {"name": "pusher_entity", "type": {"tuple": [{"tuple": [{"tuple": [{"array": {"inner": {"primitive": "u8"}, "length": 32}}]}]}]}, "docs": []},
                          {"name": "push_index", "type": {"tuple": [{"primitive": "u32"}]}, "docs": []}
                        ]}}, "docs": []},
                        {"name": "component_type_index", "type": {"tuple": [{"primitive": "u32"}]}, "docs": []}
                      ]}}, "docs": []}
                    ]}}, "docs": []}
                  ]
                }
              }
            }
          }
        }
      ]
    }"#;

    let abi: AbiContract =
        serde_json::from_str(FUNGIBLE_TOKEN_ABI).expect("parse fungible token ABI");

    // Test encoding deploy method arguments
    // The deploy method signature is:
    // deploy(name: string, symbol: string, decimals: Decimals, uris: Uris, max_supply: Option<AmountInSubunits>, issuer: Option<GvmComponentId>)
    //
    // Arguments are provided as a JSON object with named parameters, then converted to an ordered array
    let deploy_args_obj = json!({
        "name": "Gen Token",
        "symbol": "GEN",
        "decimals": [9], // newtype serializes as array
        "uris": {"icon_uri": "https://gen.com/icon.png", "website_uri": "https://gen.com"},
        "max_supply": ["1000000000000000000"], // Option<AmountInSubunits>, where AmountInSubunits is a tuple (u128), so it's an array with one element
        "issuer": null
    });

    // Convert object to ordered array and encode in one step
    // This test verifies that complex nested types (named types, imported types, Option, tuples)
    // can be encoded successfully. The encoding success is verified by the expect() call.
    // Note: We cannot decode arguments (only results), and deploy has no return value,
    // so we cannot perform a round-trip verification here.
    let deploy_args = args_from_object(
        &abi,
        "deploy",
        deploy_args_obj
            .as_object()
            .expect("deploy_args_obj should be an object"),
    )
    .expect("convert deploy args object to ordered array");

    let encoded =
        encode_args(&abi, "deploy", &deploy_args).expect("encode fungible token deploy args");

    // Verify encoding succeeded (non-empty bytes)
    assert!(
        !encoded.is_empty(),
        "encoded deploy args should not be empty"
    );
}
