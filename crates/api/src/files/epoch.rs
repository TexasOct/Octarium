//! Lossless epochs inside tagged, durable file-operation records. New writes
//! use decimal strings; legacy JSON integers remain readable when lossless.
//! Serde's tagged-content buffer does not support a derived `u128` field.
use std::fmt;

use serde::{Deserializer, Serializer, de};

pub(super) fn serialize<S: Serializer>(value: &u128, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&value.to_string())
}

pub(super) fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u128, D::Error> {
    struct Epoch;
    impl de::Visitor<'_> for Epoch {
        type Value = u128;

        fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            formatter.write_str("a decimal epoch string or a lossless legacy integer")
        }

        fn visit_str<E: de::Error>(self, value: &str) -> Result<u128, E> {
            if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
                return Err(E::custom("invalid decimal file operation epoch"));
            }
            value.parse().map_err(E::custom)
        }

        fn visit_u64<E: de::Error>(self, value: u64) -> Result<u128, E> {
            Ok(u128::from(value))
        }

        fn visit_u128<E: de::Error>(self, value: u128) -> Result<u128, E> {
            Ok(value)
        }
    }
    deserializer.deserialize_any(Epoch)
}
