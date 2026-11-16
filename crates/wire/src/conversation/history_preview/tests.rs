use octarium_api as api;

use super::*;

#[test]
fn history_preview_source_and_selection_roundtrip() {
    let source = api::history_preview::SessionHistoryPreviewSource {
        path: std::path::PathBuf::from("/tmp/session.jsonl"),
        fingerprint: octarium_domain::files::FileFingerprint {
            size: 12,
            modified_nanos: Some(34),
            identity: Some((1, 2)),
            content_digest: [7; 32],
        },
        recorded_cwd: std::path::PathBuf::from("/tmp"),
        format_version: 1,
    };
    let wire = WireSessionHistoryPreviewSource::try_from(&source).unwrap();
    let json = serde_json::to_value(&wire).unwrap();
    assert_eq!(json["format_version"], 1);
    assert_eq!(json["path"], "/tmp/session.jsonl");
    let restored: api::history_preview::SessionHistoryPreviewSource = wire.try_into().unwrap();
    assert_eq!(restored, source);

    let recorded = api::history_preview::RecordedHistorySelection {
        model: Some(api::commands::ModelChoice::new("provider", "model")),
        thinking: Some(api::commands::ThinkingChoice("high".into())),
        preceding_model_change: None,
        has_messages: true,
    };
    let wire = WireRecordedHistorySelection::from(&recorded);
    let restored: api::history_preview::RecordedHistorySelection = wire.into();
    assert_eq!(restored, recorded);
}
