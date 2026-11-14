use super::*;
use crate::{FieldKind, FieldSpec, IdentityKind, Level};

static OPENED: EventSpec = EventSpec::new(
    "octarium::runtime",
    Level::Info,
    "runtime.operation.completed",
    "Session opened",
    &[
        FieldSpec::new("operation", FieldKind::Label(&["open_session"])),
        FieldSpec::new("result", FieldKind::Label(&["opened"])),
        FieldSpec::new("reason", FieldKind::Label(&["none"])),
        FieldSpec::new("kind", FieldKind::Label(&["command"])),
        FieldSpec::new("phase", FieldKind::Label(&["execute"])),
        FieldSpec::new("effect", FieldKind::Label(&["confirmed"])),
    ],
);

#[test]
fn text_disambiguates_action_and_operation_without_repeating_request_or_success_defaults() {
    let identities = crate::identity::Identities::new([1; 32]);
    let request = identities
        .reference(IdentityKind::Request, None, "1")
        .unwrap();
    let context = LogContext::new()
        .with_reference(IdentityKind::Operation, request.clone())
        .with_reference(IdentityKind::Request, request.clone());
    let mut fields = EventFields::new(&OPENED);
    fields
        .label("operation", "open_session")
        .label("result", "opened")
        .label("reason", "none")
        .label("kind", "command")
        .label("phase", "execute")
        .label("effect", "confirmed");
    let record = render(
        &OPENED,
        &fields,
        &context,
        1,
        "run",
        0,
        crate::ProcessRole::Client,
    )
    .unwrap();
    let text = String::from_utf8(record.text).unwrap();
    assert!(
        text.contains(&format!("operation_id={}", request.as_str())),
        "{text}"
    );
    assert!(text.contains("action=\"open_session\""), "{text}");
    assert_eq!(text.matches(request.as_str()).count(), 1, "{text}");
    for default in ["reason=", "kind=", "phase=", "effect="] {
        assert!(!text.contains(default), "{text}");
    }
    let json: serde_json::Value = serde_json::from_slice(&record.json).unwrap();
    assert_eq!(json["context"]["operation_id"], request.as_str());
    assert_eq!(json["context"]["request_ref"], request.as_str());
    assert_eq!(json["fields"]["operation"], "open_session");
    assert_eq!(json["fields"]["reason"], "none");
    assert_eq!(json["fields"]["effect"], "confirmed");
    let mut colored = render(
        &OPENED,
        &fields,
        &context,
        1,
        "run",
        0,
        crate::ProcessRole::Client,
    )
    .unwrap();
    color_stderr(&mut colored, &OPENED, &fields, &context);
    assert_eq!(
        super::color_tests::strip_ansi(colored.stderr.as_ref().unwrap()),
        colored.text
    );
    assert!(!colored.text.contains(&27) && !colored.json.contains(&27));
}

#[test]
fn action_and_operation_fields_never_collapse_to_duplicate_text_keys() {
    static BOTH: EventSpec = EventSpec::new(
        "octarium::test",
        Level::Info,
        "test.actions",
        "Actions",
        &[
            FieldSpec::new("action", FieldKind::Label(&["retry"])),
            FieldSpec::new("operation", FieldKind::Label(&["open_session"])),
        ],
    );
    let mut fields = EventFields::new(&BOTH);
    fields
        .label("action", "retry")
        .label("operation", "open_session");
    let record = render(
        &BOTH,
        &fields,
        &LogContext::new(),
        1,
        "run",
        0,
        crate::ProcessRole::Client,
    )
    .unwrap();
    let text = std::str::from_utf8(&record.text).unwrap();
    assert_eq!(text.matches(" action=").count(), 1);
    assert!(text.contains(" operation=\"open_session\""));
    let json: serde_json::Value = serde_json::from_slice(&record.json).unwrap();
    assert_eq!(json["fields"]["operation"], "open_session");
    assert_eq!(json["fields"]["action"], "retry");
}

#[test]
fn independent_request_and_failure_evidence_remain_visible() {
    let ids = crate::identity::Identities::new([2; 32]);
    let operation = ids
        .reference(IdentityKind::Operation, None, "batch")
        .unwrap();
    let request = ids
        .reference(IdentityKind::Request, None, "request")
        .unwrap();
    let context = LogContext::new()
        .with_reference(IdentityKind::Operation, operation.clone())
        .with_reference(IdentityKind::Request, request.clone());
    static FAILED: EventSpec = EventSpec::new(
        "octarium::runtime",
        Level::Error,
        "runtime.operation.failed",
        "Open failed",
        &[
            FieldSpec::new("reason", FieldKind::Label(&["permission_denied"])),
            FieldSpec::new("phase", FieldKind::Label(&["admission"])),
            FieldSpec::new("effect", FieldKind::Label(&["uncertain"])),
        ],
    );
    let mut fields = EventFields::new(&FAILED);
    fields
        .label("reason", "permission_denied")
        .label("phase", "admission")
        .label("effect", "uncertain");
    let record = render(
        &FAILED,
        &fields,
        &context,
        1,
        "run",
        0,
        crate::ProcessRole::Client,
    )
    .unwrap();
    let text = String::from_utf8(record.text).unwrap();
    assert!(text.contains(operation.as_str()) && text.contains(request.as_str()));
    assert!(text.contains("reason=\"permission_denied\""));
    assert!(text.contains("phase=\"admission\""));
    assert!(text.contains("effect=\"uncertain\""));
}
