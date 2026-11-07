//! JSON maps whose keys are integer indexes.

use std::{collections::BTreeMap, fmt::Display, str::FromStr};

use serde::{Deserialize, Deserializer, Serialize, Serializer, ser::SerializeMap};

pub(crate) fn serialize<K, V, S>(value: &BTreeMap<K, V>, serializer: S) -> Result<S::Ok, S::Error>
where
    K: Serialize,
    V: Serialize,
    S: Serializer,
{
    let mut map = serializer.serialize_map(Some(value.len()))?;
    for (key, item) in value {
        map.serialize_entry(key, item)?;
    }
    map.end()
}

pub(crate) fn deserialize<'de, K, V, D>(deserializer: D) -> Result<BTreeMap<K, V>, D::Error>
where
    K: Ord + FromStr,
    K::Err: Display,
    V: Deserialize<'de>,
    D: Deserializer<'de>,
{
    BTreeMap::<String, V>::deserialize(deserializer)?
        .into_iter()
        .map(|(key, item)| {
            key.parse()
                .map(|key| (key, item))
                .map_err(serde::de::Error::custom)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integer_keys_survive_json_object_encoding() {
        #[derive(Deserialize, Serialize)]
        struct Holder {
            #[serde(with = "super")]
            blocks: BTreeMap<usize, String>,
        }

        let value = Holder {
            blocks: BTreeMap::from([(0, "zero".into()), (12, "twelve".into())]),
        };
        let json = serde_json::to_string(&value).unwrap();
        assert_eq!(json, r#"{"blocks":{"0":"zero","12":"twelve"}}"#);
        let decoded: Holder = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded.blocks, value.blocks);
    }
}
