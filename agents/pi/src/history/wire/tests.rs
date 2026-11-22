use serde_json::json;

use super::*;

#[test]
fn header_version_retains_legacy_default_and_unsigned_policy() {
    for version in [Value::Null, json!("3"), json!(-1), json!(3.5), json!({})] {
        let header: SessionHeaderWire = serde_json::from_value(json!({"version":version})).unwrap();
        assert_eq!(header.version.unwrap_or(1), 1);
    }
    let header: SessionHeaderWire =
        serde_json::from_value(json!({"version":3,"extra":true})).unwrap();
    assert_eq!(header.version, Some(3));
    assert_eq!(SessionHeaderWire::default().version.unwrap_or(1), 1);
}
