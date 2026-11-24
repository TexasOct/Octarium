use super::*;

fn leaf(id: u32) -> LayoutNode {
    LayoutNode::Leaf {
        id,
        tabs: vec![],
        selected: None,
    }
}
fn layout() -> DesktopLayout {
    DesktopLayout {
        version: DesktopLayout::VERSION,
        root: LayoutNode::Split {
            axis: LayoutAxis::Horizontal,
            ratio: 0.4,
            first: Box::new(leaf(0)),
            second: Box::new(leaf(1)),
        },
        closed_session_tab_ids: Vec::new(),
        session_tab_labels: Default::default(),
        active_leaf: 1,
        focus: Some(LayoutFocus {
            leaf: 1,
            target: FocusTarget::Composer,
        }),
    }
}
#[test]
fn terminal_tabs_do_not_consume_the_non_terminal_tab_budget() {
    use octarium_domain::workspace::{
        TerminalAgentKind, TerminalAgentRestore, WorkspacePanelPayload as P, WorkspaceTerminalId,
        encode_panel_payload,
    };
    let mut source = layout();
    let tabs = (0..MAX_OPEN_TABS + 1)
        .map(|i| {
            let payload = if i % 2 == 0 {
                P::Terminal(WorkspaceTerminalId::new())
            } else {
                P::ManagedTerminal {
                    id: WorkspaceTerminalId::new(),
                    restore: TerminalAgentRestore::new(TerminalAgentKind::Pi),
                }
            };
            super::super::dock::PanelSnapshot {
                panel_name: payload.panel_name().into(),
                children: vec![],
                info: super::super::dock::PanelSnapshotInfo::Panel(encode_panel_payload(&payload)),
            }
        })
        .collect();
    source.root = LayoutNode::Leaf {
        id: 1,
        tabs,
        selected: Some(0),
    };
    source.validate().unwrap();
    if let LayoutNode::Leaf { tabs, .. } = &mut source.root {
        *tabs = (0..MAX_OPEN_TABS + 1)
            .map(|i| {
                let payload = P::File(
                    octarium_domain::workspace::WorkspaceFileId::new(format!("{i}.rs")).unwrap(),
                );
                super::super::dock::PanelSnapshot {
                    panel_name: payload.panel_name().into(),
                    children: vec![],
                    info: super::super::dock::PanelSnapshotInfo::Panel(encode_panel_payload(
                        &payload,
                    )),
                }
            })
            .collect();
    }
    assert!(source.validate().is_err());
}

#[test]
fn roundtrip_preserves_tree_and_focus_intent() {
    let source = layout();
    source.validate().unwrap();
    let encoded = serde_json::to_vec(&source).unwrap();
    let restored: DesktopLayout = serde_json::from_slice(&encoded).unwrap();
    assert_eq!(source, restored);
    restored.validate().unwrap();
}
#[test]
fn rejects_duplicate_ids_missing_focus_and_invalid_ratios() {
    let mut source = layout();
    source.active_leaf = 99;
    assert!(source.validate().is_err());
    source = layout();
    source.focus.as_mut().unwrap().leaf = 0;
    assert!(source.validate().is_err());
    for ratio in [f32::NAN, f32::INFINITY, -0.1, 1.1] {
        source = layout();
        if let LayoutNode::Split { ratio: value, .. } = &mut source.root {
            *value = ratio;
        }
        assert!(source.validate().is_err());
    }
    source = layout();
    if let LayoutNode::Split { second, .. } = &mut source.root {
        **second = leaf(0);
    }
    assert!(source.validate().is_err());
}
#[test]
fn closed_history_is_optional_roundtrips_and_rejects_duplicates() {
    let mut source = layout();
    let old = serde_json::to_value(&source).unwrap();
    assert!(old.get("closedSessionTabIds").is_none());
    assert!(
        serde_json::from_value::<DesktopLayout>(old)
            .unwrap()
            .closed_session_tab_ids
            .is_empty()
    );
    source
        .closed_session_tab_ids
        .push(octarium_domain::SessionId("closed".into()));
    source.validate().unwrap();
    let restored: DesktopLayout =
        serde_json::from_slice(&serde_json::to_vec(&source).unwrap()).unwrap();
    assert_eq!(restored, source);
    source
        .closed_session_tab_ids
        .push(octarium_domain::SessionId("closed".into()));
    assert!(source.validate().is_err());
}

#[test]
fn rejects_bad_selection_and_excessive_depth() {
    let mut source = layout();
    source.root = LayoutNode::Leaf {
        id: 1,
        tabs: vec![],
        selected: Some(0),
    };
    assert!(source.validate().is_err());
    source = layout();
    for id in 2..40 {
        source.root = LayoutNode::Split {
            axis: LayoutAxis::Vertical,
            ratio: 0.5,
            first: Box::new(source.root),
            second: Box::new(leaf(id)),
        };
    }
    assert!(source.validate().is_err());
}
