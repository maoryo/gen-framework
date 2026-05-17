use gen_contract_metadata::abi::abi_v1::{AbiContract, AbiEncoding};
use serde_json::Value as JsonValue;

use crate::Codec;
use crate::codecs::borsh::decode::{
    decode_args_with_config, decode_event_with_config, decode_result_with_config,
};
use crate::codecs::borsh::encode::encode_args_with_config;
use crate::config::{DecodeConfig, EncodeConfig};
use crate::error::Result;
use crate::value::DynamicValue;

/// Borsh implementation of the dynamic codec interface.
#[derive(Debug, Default, Clone, Copy)]
pub struct BorshCodec;

impl Codec for BorshCodec {
    fn encoding(&self) -> AbiEncoding {
        AbiEncoding::Borsh
    }

    fn encode_args(
        &self,
        abi: &AbiContract,
        method_name: &str,
        args: &[JsonValue],
        config: &EncodeConfig,
    ) -> Result<Vec<u8>> {
        encode_args_with_config(abi, method_name, args, config)
    }

    fn decode_args(
        &self,
        abi: &AbiContract,
        method_name: &str,
        bytes: &[u8],
        config: &DecodeConfig,
    ) -> Result<DynamicValue> {
        decode_args_with_config(abi, method_name, bytes, config)
    }

    fn decode_result(
        &self,
        abi: &AbiContract,
        method_name: &str,
        bytes: &[u8],
        config: &DecodeConfig,
    ) -> Result<DynamicValue> {
        decode_result_with_config(abi, method_name, bytes, config)
    }

    fn decode_event(
        &self,
        abi: &AbiContract,
        event_name: &str,
        bytes: &[u8],
        config: &DecodeConfig,
    ) -> Result<DynamicValue> {
        decode_event_with_config(abi, event_name, bytes, config)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::make_status_abi;
    use crate::value::EnumFields;
    use serde_json::json;

    #[test]
    fn codec_reports_encoding() {
        let codec = BorshCodec;
        assert_eq!(codec.encoding(), AbiEncoding::Borsh);
    }

    #[test]
    fn codec_encode_and_decode_round_trip() {
        let abi = make_status_abi();
        let codec = BorshCodec;
        let bytes = codec
            .encode_args(
                &abi,
                "set_status",
                &[json!({"WithData": [123]})],
                &EncodeConfig::new(),
            )
            .expect("encode");
        let decoded = codec
            .decode_result(&abi, "get_status", &bytes, &DecodeConfig::default())
            .expect("decode");
        assert!(matches!(
            decoded,
            DynamicValue::Enum {
                variant,
                variant_index,
                fields: EnumFields::Tuple(values),
                ..
            } if variant == "WithData" && variant_index == 2 && values == vec![DynamicValue::U64(123)]
        ));
    }
}
