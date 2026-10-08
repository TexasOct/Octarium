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

#[cfg(test)]
mod tests {
    use super::RpcResponseWire;
    use crate::protocol::{DecodedRecord, decode_record};
    use serde_json::{Value, json};

    #[test]
    fn response_wire_matches_existing_tolerant_fields_and_raw() {
        for fields in [
            json!({}),
            json!({"id":"r", "command":"future_command", "success":true, "data":null, "error":""}),
            json!({"id":null, "command":false, "success":"true", "data":{"nested":[null]}, "error":null}),
            json!({"id":[], "command":{}, "success":null, "data":false, "error":{"reason":"bad"}}),
            json!({"id":12, "command":[], "success":1, "data":[], "error":false}),
            json!({"error":[1,"x"]}),
            json!({"error":42}),
        ] {
            let mut raw = fields;
            raw["type"] = json!("response");
            raw["futureField"] = json!({"keep":[true,null]});
            let wire: RpcResponseWire = serde_json::from_value(raw.clone()).unwrap();
            let DecodedRecord::Response(response) = decode_record(raw.clone()) else {
                panic!("response was not routed");
            };
            assert_eq!(wire.into_response(raw.clone()), response);
            assert_eq!(
                response.id,
                raw.get("id").and_then(Value::as_str).map(str::to_owned)
            );
            assert_eq!(
                response.command,
                raw.get("command")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
            );
            assert_eq!(
                response.success,
                raw.get("success").and_then(Value::as_bool).unwrap_or(false)
            );
            assert_eq!(response.data, raw.get("data").cloned());
            assert_eq!(
                response.error,
                raw.get("error").map(|value| value
                    .as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| value.to_string()))
            );
            assert_eq!(response.raw, raw);
        }
    }

    #[test]
    fn response_wire_rejects_other_tags_and_nonobjects_without_changing_routing() {
        for raw in [
            json!(null),
            json!(true),
            json!(42),
            json!("response"),
            json!([]),
            json!([{"type":"response"}]),
            json!({}),
            json!({"type":null}),
            json!({"type":false}),
        ] {
            assert!(serde_json::from_value::<RpcResponseWire>(raw.clone()).is_err());
            assert_eq!(decode_record(raw.clone()), DecodedRecord::Unknown(raw));
        }
        for raw in [json!({"type":"future"}), json!({"type":"agent_start"})] {
            assert!(serde_json::from_value::<RpcResponseWire>(raw.clone()).is_err());
            assert!(matches!(decode_record(raw), DecodedRecord::Event(_)));
        }
    }
}
