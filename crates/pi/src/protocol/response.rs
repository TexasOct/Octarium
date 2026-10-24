use serde::Deserialize;
use serde_json::Value;

use super::{codec, rpc::RpcResponse};

/// Pi response fields before application adaptation. Unknown fields remain in
/// the original value supplied to `into_response`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct RpcResponseWire {
    #[serde(rename = "type")]
    kind: ResponseType,
    #[serde(default, deserialize_with = "codec::optional_string")]
    pub id: Option<String>,
    #[serde(default, deserialize_with = "codec::optional_string")]
    pub command: Option<String>,
    #[serde(default, deserialize_with = "codec::bool_false")]
    pub success: bool,
    #[serde(default, deserialize_with = "codec::present_value")]
    pub data: Option<Value>,
    #[serde(default, deserialize_with = "codec::string_or_json")]
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
enum ResponseType {
    #[serde(rename = "response")]
    Response,
}

impl RpcResponseWire {
    pub fn into_response(self, raw: Value) -> RpcResponse {
        RpcResponse {
            id: self.id,
            command: self.command,
            success: self.success,
            data: self.data,
            error: self.error,
            raw,
        }
    }
}

/// Tolerant semantic projection of clear_queue data; raw responses stay unchanged.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ClearedQueue {
    pub steering: Vec<String>,
    pub follow_up: Vec<String>,
}

#[derive(Default, Deserialize)]
struct ClearedQueueWire {
    #[serde(default, deserialize_with = "codec::optional_strings")]
    steering: Option<Vec<String>>,
    #[serde(
        default,
        rename = "followUp",
        deserialize_with = "codec::optional_strings"
    )]
    follow_up: Option<Vec<String>>,
}

pub fn decode_cleared_queue(data: Value) -> ClearedQueue {
    let wire = super::settings::decode_payload::<ClearedQueueWire>(data).unwrap_or_default();
    ClearedQueue {
        steering: wire.steering.unwrap_or_default(),
        follow_up: wire.follow_up.unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests;
