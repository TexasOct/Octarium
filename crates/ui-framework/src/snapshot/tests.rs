use super::{dock_from_gpui, dock_to_gpui};
use gpui_kit::component::dock::DockAreaState;
use minipi_backend::workspaces::dock::{
    DockSnapshot, PanelSnapshotInfo, WorkspaceRestoreError, WorkspaceSnapshot,
    WorkspaceSnapshotAdapter, empty_dock_state,
};
use serde_json::{Value, json};

// Frozen gpui-base 0.6.4 fixture data, kept here independently of the Cargo cache.
const LAYOUT: &str = r#"{
  "center": {
    "panel_name": "StackPanel",
    "children": [
      {"panel_name":"TabPanel","children":[
        {"panel_name":"StoryContainer","children":[],"info":{"panel":{"story_klass":"ButtonStory"}}},
        {"panel_name":"StoryContainer","children":[],"info":{"panel":{"story_klass":"InputStory"}}},
        {"panel_name":"StoryContainer","children":[],"info":{"panel":{"story_klass":"TextStory"}}},
        {"panel_name":"StoryContainer","children":[],"info":{"panel":{"story_klass":"SelectStory"}}},
        {"panel_name":"StoryContainer","children":[],"info":{"panel":{"story_klass":"DialogStory"}}},
        {"panel_name":"StoryContainer","children":[],"info":{"panel":{"story_klass":"SwitchStory"}}},
        {"panel_name":"StoryContainer","children":[],"info":{"panel":{"story_klass":"ProgressStory"}}},
        {"panel_name":"StoryContainer","children":[],"info":{"panel":{"story_klass":"DataTableStory"}}},
        {"panel_name":"StoryContainer","children":[],"info":{"panel":{"story_klass":"ImageStory"}}},
        {"panel_name":"StoryContainer","children":[],"info":{"panel":{"story_klass":"IconStory"}}},
        {"panel_name":"StoryContainer","children":[],"info":{"panel":{"story_klass":"TooltipStory"}}},
        {"panel_name":"StoryContainer","children":[],"info":{"panel":{"story_klass":"ProgressStory"}}},
        {"panel_name":"StoryContainer","children":[],"info":{"panel":{"story_klass":"CalendarStory"}}},
        {"panel_name":"StoryContainer","children":[],"info":{"panel":{"story_klass":"ResizableStory"}}},
        {"panel_name":"StoryContainer","children":[],"info":{"panel":{"story_klass":"ScrollbarStory"}}}
      ],"info":{"tabs":{"active_index":0}}},
      {"panel_name":"TabPanel","children":[
        {"panel_name":"StoryContainer","children":[],"info":{"panel":{"story_klass":"PopupStory"}}}
      ],"info":{"tabs":{"active_index":0}}}
    ],
    "info":{"stack":{"sizes":[704.0,263.0],"axis":1}}
  },
  "left_dock":{"panel":{"panel_name":"TabPanel","children":[
    {"panel_name":"StoryContainer","children":[],"info":{"panel":{"story_klass":"ListStory"}}}
  ],"info":{"tabs":{"active_index":0}}},"placement":"left","size":350.0,"open":true,"resizeable":true},
  "right_dock":{"panel":{"panel_name":"TabPanel","children":[
    {"panel_name":"StoryContainer","children":[],"info":{"panel":{"story_klass":"ImageStory"}}}
  ],"info":{"tabs":{"active_index":0}}},"placement":"right","size":320.0,"open":true,"resizeable":true},
  "bottom_dock":{"panel":{"panel_name":"TabPanel","children":[
    {"panel_name":"StoryContainer","children":[],"info":{"panel":{"story_klass":"TextStory"}}},
    {"panel_name":"StoryContainer","children":[],"info":{"panel":{"story_klass":"IconStory"}}}
  ],"info":{"tabs":{"active_index":0}}},"placement":"bottom","size":200.0,"open":true,"resizeable":true}
}"#;

const NESTED: &str = r#"{
  "version":1,
  "center":{"panel_name":"StackPanel","children":[
    {"panel_name":"StackPanel","children":[
      {"panel_name":"TabPanel","children":[{"panel_name":"Alpha","children":[],"info":{"panel":null}}],"info":{"tabs":{"active_index":0}}},
      {"panel_name":"TabPanel","children":[{"panel_name":"Beta","children":[],"info":{"panel":null}}],"info":{"tabs":{"active_index":0}}}
    ],"info":{"stack":{"sizes":[50.0,150.0],"axis":0}}},
    {"panel_name":"StackPanel","children":[
      {"panel_name":"TabPanel","children":[{"panel_name":"Gamma","children":[],"info":{"panel":null}}],"info":{"tabs":{"active_index":0}}}
    ],"info":{"stack":{"sizes":[300.0],"axis":1}}}
  ],"info":{"stack":{"sizes":[400.0,300.0],"axis":0}}}
}"#;

const ZERO: &str = r#"{
  "center":{"panel_name":"StackPanel","children":[
    {"panel_name":"TabPanel","children":[{"panel_name":"Alpha","children":[],"info":{"panel":null}}],"info":{"tabs":{"active_index":0}}},
    {"panel_name":"TabPanel","children":[{"panel_name":"Beta","children":[],"info":{"panel":null}}],"info":{"tabs":{"active_index":0}}}
  ],"info":{"stack":{"sizes":[0.0,200.0],"axis":0}}}
}"#;

const UNREGISTERED: &str = r#"{
  "center":{"panel_name":"StackPanel","children":[
    {"panel_name":"TabPanel","children":[{"panel_name":"PanelFromTheFuture","children":[],"info":{"panel":{"keep":"me"}}}],"info":{"tabs":{"active_index":0}}}
  ],"info":{"stack":{"sizes":[0.0],"axis":0}}}
}"#;

const LEGACY_EMPTY: &str = r#"{
  "center":{"panel_name":"StackPanel","children":[
    {"panel_name":"TabPanel","children":[],"info":{"panel":null}}
  ],"info":{"stack":{"sizes":[0.0],"axis":0}}}
}"#;

const BARE_TAB: &str = r#"{
  "panel_name":"TabPanel","children":[
    {"panel_name":"StoryContainer","children":[],"info":{"panel":{"story_klass":"ListStory"}}}
  ],"info":{"tabs":{"active_index":0}}
}"#;

fn equivalent(raw: Value) -> DockSnapshot {
    let neutral: DockSnapshot = serde_json::from_value(raw.clone()).unwrap();
    let live: DockAreaState = serde_json::from_value(raw).unwrap();
    assert_eq!(dock_to_gpui(&neutral), live);
    assert_eq!(dock_from_gpui(&live), neutral);
    assert_eq!(dock_from_gpui(&dock_to_gpui(&neutral)), neutral);
    assert_eq!(dock_to_gpui(&dock_from_gpui(&live)), live);
    assert_eq!(
        serde_json::to_value(&neutral).unwrap(),
        serde_json::to_value(&live).unwrap()
    );
    assert_eq!(
        serde_json::to_string(&neutral).unwrap(),
        serde_json::to_string(&live).unwrap()
    );
    neutral
}

fn rejected(raw: Value) {
    assert!(
        serde_json::from_value::<DockSnapshot>(raw.clone()).is_err(),
        "neutral accepted {raw}"
    );
    assert!(
        serde_json::from_value::<DockAreaState>(raw.clone()).is_err(),
        "GPUI accepted {raw}"
    );
}

fn workspace(dock: DockSnapshot) -> WorkspaceSnapshot {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path().canonicalize().unwrap();
    let mut snapshot =
        WorkspaceSnapshot::for_workspace(minipi_domain::workspace::WorkspaceId::new(), &root);
    snapshot.dock = dock;
    snapshot
}

#[test]
fn frozen_wire_fixtures_match_locked_gpui_state_in_both_directions() {
    for fixture in [LAYOUT, NESTED, ZERO, UNREGISTERED, LEGACY_EMPTY] {
        equivalent(serde_json::from_str(fixture).unwrap());
    }
    equivalent(json!({"center":serde_json::from_str::<Value>(BARE_TAB).unwrap()}));
    equivalent(serde_json::to_value(empty_dock_state()).unwrap());
    equivalent(serde_json::to_value(DockSnapshot::default()).unwrap());
    assert_eq!(
        dock_from_gpui(&DockAreaState::default()),
        DockSnapshot::default()
    );
    assert_eq!(
        dock_to_gpui(&DockSnapshot::default()),
        DockAreaState::default()
    );
}

#[test]
fn nested_order_indexes_fractional_sizes_and_arbitrary_payloads_are_preserved() {
    let mut raw: Value = serde_json::from_str(NESTED).unwrap();
    raw["center"]["info"]["stack"]["sizes"] = json!([400.125, -0.0]);
    raw["center"]["children"][0]["info"]["stack"]["sizes"] = json!([50, 150.875]);
    let tabs = &mut raw["center"]["children"][0]["children"][0];
    tabs["children"] = json!([
        {"panel_name":"MiniPiSessionPanel","children":[],"info":{"panel":{"kind":"session","sessionId":"saved"}}},
        {"panel_name":"MiniPiFilePanel","children":[],"info":{"panel":{"kind":"file","path":"src/main.rs"}}},
        {"panel_name":"FuturePanel","children":[],"info":{"panel":{"kind":"future_resource","id":"42","opaque":[null,true,false,7,1.25,{"nested":["value",{}]}]}}}
    ]);
    tabs["info"]["tabs"]["active_index"] = json!(2);
    let expected = raw["center"]["children"][0]["children"][0]["children"].clone();
    let neutral = equivalent(raw);
    let output = serde_json::to_value(&neutral).unwrap();
    assert_eq!(
        output["center"]["children"][0]["children"][0]["children"],
        expected
    );
    let PanelSnapshotInfo::Stack { sizes, .. } = neutral.center.info else {
        panic!("split")
    };
    assert_eq!(sizes[1].to_bits(), (-0.0_f32).to_bits());

    for payload in [
        Value::Null,
        json!(true),
        json!(42),
        json!("opaque"),
        json!([null, {"x":[1,2]}]),
    ] {
        equivalent(
            json!({"center":{"panel_name":"FuturePanel","children":[],"info":{"panel":payload}}}),
        );
    }
}

#[test]
fn accepted_nested_workspace_keeps_known_and_future_restore_descriptors() {
    let directory = tempfile::tempdir().unwrap();
    let service = minipi_backend::files::WorkspaceService::new(directory.path()).unwrap();
    let mut raw: Value = serde_json::from_str(NESTED).unwrap();
    let tabs = &mut raw["center"]["children"][0]["children"][0];
    tabs["children"] = json!([
        {"panel_name":"MiniPiSessionPanel","children":[],"info":{"panel":{"kind":"session","sessionId":"saved"}}},
        {"panel_name":"MiniPiFilePanel","children":[],"info":{"panel":{"kind":"file","path":"src/main.rs"}}},
        {"panel_name":"FuturePanel","children":[],"info":{"panel":{"kind":"future_resource","id":"42"}}}
    ]);
    tabs["info"]["tabs"]["active_index"] = json!(2);
    for pointer in [
        "/center/children/0/children/1/children/0/info/panel",
        "/center/children/1/children/0/children/0/info/panel",
    ] {
        *raw.pointer_mut(pointer).unwrap() = json!({"kind":"future_resource"});
    }
    let neutral = equivalent(raw);
    let future = neutral.center.children[0].children[0].children[2].clone();
    let mut snapshot = WorkspaceSnapshot::empty(&service).unwrap();
    snapshot.dock = neutral;
    let validated =
        WorkspaceSnapshotAdapter::validate_for_restore(&snapshot, &service, |_| true).unwrap();
    assert_eq!(validated.snapshot(), &snapshot);
    assert_eq!(validated.tabs().len(), 5);
    assert!(matches!(
        validated.tabs()[0],
        minipi_backend::workspaces::dock::RestoredTabDescriptor::Available(_)
    ));
    let minipi_backend::workspaces::dock::RestoredTabDescriptor::Unavailable(descriptor) =
        &validated.tabs()[2]
    else {
        panic!("future panel must remain unavailable");
    };
    assert_eq!(descriptor.original_panel, future);
}

#[test]
fn side_fields_preserve_closed_center_and_mismatched_placements() {
    for field in ["left_dock", "right_dock", "bottom_dock"] {
        for placement in ["center", "left", "bottom", "right"] {
            for open in [false, true] {
                let mut raw = serde_json::to_value(empty_dock_state()).unwrap();
                raw[field] =
                    json!({"panel":raw["center"],"placement":placement,"size":0.0,"open":open});
                let neutral = equivalent(raw.clone());
                assert_eq!(serde_json::to_value(&neutral).unwrap()[field], raw[field]);
                assert_eq!(
                    WorkspaceSnapshotAdapter::validate_structure(&workspace(neutral)),
                    Err(WorkspaceRestoreError::SideDockNotSupported)
                );
            }
        }
    }
}

#[test]
fn optional_fields_and_ignored_extras_follow_the_existing_writer_contract() {
    let mut raw = serde_json::to_value(empty_dock_state()).unwrap();
    raw.as_object_mut().unwrap().remove("version");
    let absent = equivalent(raw.clone());
    raw["version"] = Value::Null;
    for field in ["left_dock", "right_dock", "bottom_dock"] {
        raw[field] = Value::Null;
    }
    assert_eq!(equivalent(raw), absent);
    let written = serde_json::to_value(&absent).unwrap();
    assert!(written["version"].is_null());
    assert!(written.get("left_dock").is_none());
    assert!(written.get("right_dock").is_none());
    assert!(written.get("bottom_dock").is_none());

    let mut raw: Value = serde_json::from_str(LAYOUT).unwrap();
    let clean = equivalent(raw.clone());
    for path in [
        "",
        "/center",
        "/center/info/stack",
        "/center/children/0",
        "/center/children/0/info/tabs",
        "/left_dock",
        "/left_dock/panel",
    ] {
        raw.pointer_mut(path)
            .unwrap()
            .as_object_mut()
            .unwrap()
            .insert("ignored".into(), json!({"anything":true}));
    }
    assert_eq!(equivalent(raw), clean);
}

#[test]
fn required_fields_and_enum_errors_are_rejected_by_both_schemas() {
    let raw: Value = serde_json::from_str(LAYOUT).unwrap();
    for (path, fields) in [
        ("", &["center"][..]),
        ("/center", &["panel_name", "children", "info"][..]),
        ("/center/info/stack", &["sizes", "axis"][..]),
        ("/center/children/0/info/tabs", &["active_index"][..]),
        ("/left_dock", &["panel", "placement", "size", "open"][..]),
    ] {
        for field in fields {
            let mut missing = raw.clone();
            missing
                .pointer_mut(path)
                .unwrap()
                .as_object_mut()
                .unwrap()
                .remove(*field);
            rejected(missing);
            let mut null = raw.clone();
            null.pointer_mut(path).unwrap()[*field] = Value::Null;
            rejected(null);
        }
    }
    for (path, bad_values) in [
        (
            "/center/info",
            vec![
                json!({"unknown":{}}),
                json!({"stack":{"sizes":[],"axis":0},"panel":null}),
                json!({}),
                json!({"stack":null}),
                json!({"tabs":null}),
            ],
        ),
        ("/center/info/stack/axis", vec![json!(-1), json!(0.5)]),
        (
            "/center/children/0/info/tabs/active_index",
            vec![json!(-1), json!(0.5)],
        ),
        (
            "/center/info/stack/sizes",
            vec![json!([null]), json!("size")],
        ),
        ("/left_dock/placement", vec![json!("unknown")]),
    ] {
        for bad in bad_values {
            let mut invalid = raw.clone();
            *invalid.pointer_mut(path).unwrap() = bad;
            rejected(invalid);
        }
    }
}

#[test]
fn invalid_geometry_survives_conversion_and_keeps_validation_errors() {
    let mut valid: Value = serde_json::from_str(ZERO).unwrap();
    valid["version"] = json!(1);
    for child in valid["center"]["children"].as_array_mut().unwrap() {
        child["children"][0]["info"]["panel"] =
            json!({"kind":"future_resource","id":child["children"][0]["panel_name"]});
    }
    assert!(
        WorkspaceSnapshotAdapter::validate_structure(&workspace(equivalent(valid.clone()))).is_ok()
    );
    for (path, bad, error) in [
        (
            "/center/info/stack/axis",
            json!(2),
            WorkspaceRestoreError::InvalidStack,
        ),
        (
            "/center/info/stack/sizes",
            json!([-0.5, 200]),
            WorkspaceRestoreError::InvalidStack,
        ),
        (
            "/center/info/stack/sizes",
            json!([0]),
            WorkspaceRestoreError::InvalidStack,
        ),
        (
            "/center/info/stack/sizes",
            json!([0, 200, 300]),
            WorkspaceRestoreError::InvalidStack,
        ),
        (
            "/center/children/0/info/tabs/active_index",
            json!(99),
            WorkspaceRestoreError::InvalidTabs,
        ),
    ] {
        let mut invalid = valid.clone();
        *invalid.pointer_mut(path).unwrap() = bad;
        assert_eq!(
            WorkspaceSnapshotAdapter::validate_structure(&workspace(equivalent(invalid))),
            Err(error)
        );
    }
    for size in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let mut neutral: DockSnapshot = serde_json::from_value(valid.clone()).unwrap();
        let PanelSnapshotInfo::Stack { sizes, .. } = &mut neutral.center.info else {
            panic!("split")
        };
        sizes[0] = size;
        let restored = dock_from_gpui(&dock_to_gpui(&neutral));
        let PanelSnapshotInfo::Stack { sizes, .. } = &restored.center.info else {
            panic!("split")
        };
        assert_eq!(sizes[0].to_bits(), size.to_bits());
        assert_eq!(
            WorkspaceSnapshotAdapter::validate_structure(&workspace(restored)),
            Err(WorkspaceRestoreError::InvalidStack)
        );
    }
    let mut legacy: Value = serde_json::from_str(LEGACY_EMPTY).unwrap();
    legacy["version"] = json!(1);
    assert_eq!(
        WorkspaceSnapshotAdapter::validate_structure(&workspace(equivalent(legacy))),
        Err(WorkspaceRestoreError::InvalidStack)
    );
    let bare =
        equivalent(json!({"version":1,"center":serde_json::from_str::<Value>(BARE_TAB).unwrap()}));
    assert_eq!(
        WorkspaceSnapshotAdapter::validate_structure(&workspace(bare)),
        Err(WorkspaceRestoreError::InvalidContainer("TabPanel".into()))
    );
}

#[test]
fn shared_panel_codec_preserves_every_existing_leaf_and_exact_wire_bytes() {
    use minipi_backend::workspaces::dock::encode_panel_snapshot;
    use minipi_domain::SessionId;
    use minipi_domain::session::subagents::observation::ObservationIdentity;
    use minipi_domain::workspace::{WorkspaceFileId, WorkspacePanelPayload, WorkspaceTerminalId};

    let session = SessionId::new("saved-会話");
    for payload in [
        WorkspacePanelPayload::Session(session.clone()),
        WorkspacePanelPayload::Subagents(session.clone()),
        WorkspacePanelPayload::Agent {
            session_id: session.clone(),
            identity: ObservationIdentity {
                owner_session_uuid: session.0.clone(),
                provider_id: "pi-subagents".into(),
                run_id: "opaque run / 空格".into(),
                node_id: "child:0".into(),
            }
            .into(),
        },
        WorkspacePanelPayload::File(WorkspaceFileId::new("./src/会話.rs").unwrap()),
        WorkspacePanelPayload::File(
            WorkspaceFileId::from_absolute_path(std::env::temp_dir().join("outside.log")).unwrap(),
        ),
        WorkspacePanelPayload::Terminal(WorkspaceTerminalId::parse("terminal-one").unwrap()),
    ] {
        let persisted = encode_panel_snapshot(&payload);
        let previous = super::panel_to_gpui(&persisted);
        let shared = super::encode_panel_state(&payload);
        assert_eq!(shared, previous);
        assert_eq!(super::panel_from_gpui(&shared), persisted);
        assert_eq!(
            serde_json::to_vec(&shared).unwrap(),
            serde_json::to_vec(&persisted).unwrap()
        );
        assert_eq!(shared.panel_name, payload.panel_name());
        assert!(shared.children.is_empty());
    }
}
