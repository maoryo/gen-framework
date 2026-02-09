//! Serde implementations for fixed-length hex-encoded types (no_std compatible).
//!
//! This module provides the `impl_hex_serde!` macro for types that serialize
//! as `0x`-prefixed hex strings. Uses `alloc` for string formatting so it
//! works in `no_std` environments.

#[macro_export]
macro_rules! impl_hex_serde {
    ($name:ident, $bytes_len:expr, infallible) => {
        impl ::serde::Serialize for $name {
            fn serialize<S>(&self, serializer: S) -> ::core::result::Result<S::Ok, S::Error>
            where
                S: ::serde::Serializer,
            {
                let bytes = self.to_serialized_bytes();
                let hex_string = ::alloc::format!("0x{}", ::hex::encode(bytes));
                serializer.serialize_str(&hex_string)
            }
        }

        impl<'de> ::serde::Deserialize<'de> for $name {
            fn deserialize<D>(deserializer: D) -> ::core::result::Result<Self, D::Error>
            where
                D: ::serde::Deserializer<'de>,
            {
                let s =
                    <::alloc::string::String as ::serde::Deserialize>::deserialize(deserializer)?;
                let s = s.strip_prefix("0x").unwrap_or(&s);
                let bytes = ::hex::decode(s).map_err(::serde::de::Error::custom)?;
                if bytes.len() != $bytes_len {
                    return ::core::result::Result::Err(::serde::de::Error::custom(
                        ::alloc::format!(
                            "{} must be {} bytes, got {}",
                            ::core::stringify!($name),
                            $bytes_len,
                            bytes.len()
                        ),
                    ));
                }
                let bytes: [u8; $bytes_len] = bytes
                    .try_into()
                    .map_err(|_| ::serde::de::Error::custom("invalid byte length"))?;
                ::core::result::Result::Ok(Self::from_serialized_bytes(&bytes))
            }
        }
    };

    ($name:ident, $bytes_len:expr, fallible) => {
        impl ::serde::Serialize for $name {
            fn serialize<S>(&self, serializer: S) -> ::core::result::Result<S::Ok, S::Error>
            where
                S: ::serde::Serializer,
            {
                let bytes = self.to_serialized_bytes();
                let hex_string = ::alloc::format!("0x{}", ::hex::encode(bytes));
                serializer.serialize_str(&hex_string)
            }
        }

        impl<'de> ::serde::Deserialize<'de> for $name {
            fn deserialize<D>(deserializer: D) -> ::core::result::Result<Self, D::Error>
            where
                D: ::serde::Deserializer<'de>,
            {
                let s =
                    <::alloc::string::String as ::serde::Deserialize>::deserialize(deserializer)?;
                let s = s.strip_prefix("0x").unwrap_or(&s);
                let bytes = ::hex::decode(s).map_err(::serde::de::Error::custom)?;
                if bytes.len() != $bytes_len {
                    return ::core::result::Result::Err(::serde::de::Error::custom(
                        ::alloc::format!(
                            "{} must be {} bytes, got {}",
                            ::core::stringify!($name),
                            $bytes_len,
                            bytes.len()
                        ),
                    ));
                }
                let bytes: [u8; $bytes_len] = bytes
                    .try_into()
                    .map_err(|_| ::serde::de::Error::custom("invalid byte length"))?;
                Self::try_from_serialized_bytes(&bytes).map_err(::serde::de::Error::custom)
            }
        }
    };
}
