//! Mount the real Agent selector inside its floating reading chip.
use std::{cell::RefCell, collections::HashMap, rc::Rc};

use nsh_core::{
    ApproxTextEngine, Core, MountItem, NodeId, Points, Size, element::Root, prelude::*,
};
use octarium_api::{
    BackendId, ServiceId, SessionKey, WorkspaceKey,
    commands::SettingsIntent,
    snapshots::{SettingAction, SettingChoice, SettingControl},
};
use octarium_domain::{
    RuntimeState, SessionId,
    workspace::{ProjectId, WorkspaceId},
};

use super::super::floating_anchor;
use crate::{
    composer::{
        state::{Composer, ComposerModel},
        view::selectors,
    },
    controller::AgentTarget,
    row::{RowRecord, SessionRow},
};

#[derive(Clone, PartialEq)]
struct Model {
    service: ServiceId,
    row: SessionRow,
}
impl ComposerModel for Model {
    fn request(&self) -> u64 {
        1
    }
    fn connected(&self) -> bool {
        true
    }
    fn workspace(&self) -> Option<&WorkspaceKey> {
        Some(&self.row.key.workspace)
    }
    fn service(&self) -> Option<&ServiceId> {
        Some(&self.service)
    }
    fn sessions(&self) -> &[SessionRow] {
        std::slice::from_ref(&self.row)
    }
    fn permission_submission(&self) -> u64 {
        0
    }
    fn error(&self) -> Option<&str> {
        None
    }
    fn set_error(&mut self, _: String) {
        panic!("unexpected selector refusal")
    }
}

fn chip_fixture(
    backend: &str,
    choices: Vec<SettingChoice>,
    anchor_label: &str,
) -> impl IntoElement {
    let service = ServiceId {
        backend: BackendId::parse(backend).unwrap(),
        epoch: 1,
    };
    let key = SessionKey {
        workspace: WorkspaceKey {
            backend: service.backend.clone(),
            workspace: WorkspaceId::parse("workspace").unwrap(),
        },
        session: SessionId::new("session"),
    };
    let mut row = SessionRow::from_record(RowRecord {
        reading_namespace: 0,
        key: key.clone(),
        title: "session".into(),
        state: RuntimeState::Dormant,
        revision: 1,
        generation: None,
        incarnation: Some(1),
        transcript: Default::default(),
        composer: Default::default(),
        completion: Default::default(),
        agent: Default::default(),
        session_settings: Default::default(),
        subagents: Default::default(),
        stop: Default::default(),
        queue: Default::default(),
        recovery_status: String::new(),
        permissions: vec![],
        permission_timeout: None,
        history_error: None,
    });
    let settings = std::sync::Arc::make_mut(&mut row.session_settings);
    settings.target = Some(AgentTarget {
        service: service.clone(),
        session: key.clone(),
        incarnation: 1,
        generation: None,
        revision: 1,
        connection: 1,
        project: ProjectId::from_persisted_path(std::path::Path::new(&format!("/{backend}")))
            .unwrap(),
    });
    settings.agent = Some(SettingControl::new("Pi", true, choices));
    settings.enabled = true;
    let composer = Composer::new(
        signal(Model { service, row }),
        signal(Some(key)),
        None,
        Rc::new(|| {}),
    );
    let copy = signal_with(
        Rc::new(RefCell::new(octarium_i18n::I18n::new(Default::default()))),
        SignalEquals::Never,
    )
    .read_only();
    view().w(px(300.0)).h(px(150.0)).pt(px(70.0)).child(
        view().relative().child(
            floating_anchor()
                .child(selectors::agent_selector(composer, copy))
                .label(anchor_label.to_owned()),
        ),
    )
}

#[component]
fn AgentChipFixture() -> impl IntoElement {
    chip_fixture("agent-chip", vec![], "agent chip anchor")
}

#[test]
fn agent_label_and_chevron_are_centered_in_the_floating_chip() {
    let mut core = Core::new(ApproxTextEngine, Size::new(Points(300.0), Points(150.0)));
    core.set_components(nsh_base::registry());
    core.mount_root(&Root::new::<AgentChipFixture>(|| ()));
    let mut frames = HashMap::new();
    let mut parents = HashMap::new();
    let mut anchor = None;
    let mut label = None;
    for _ in 0..8 {
        let mut events = Vec::new();
        core.take_events(&mut events);
        for event in events {
            match event {
                nsh_core::element::JsEvent::LayoutListener {
                    host,
                    id,
                    listener,
                    frame,
                } => {
                    core.component_layout(host, id, &listener, frame);
                }
                nsh_core::element::JsEvent::Event(id, kind, payload) => {
                    core.component_event(id, kind, &payload);
                }
                _ => {}
            }
        }
        core.run_component_tasks();
        let Some(batch) = core.commit() else {
            continue;
        };
        for item in batch.items {
            match item {
                MountItem::Insert { parent, child, .. } => {
                    parents.insert(child, parent);
                }
                MountItem::Frame { id, frame } => {
                    frames.insert(id, frame);
                }
                MountItem::ViewProps { id, props }
                    if props.accessibility.label.as_deref() == Some("agent chip anchor") =>
                {
                    anchor = Some(id);
                }
                MountItem::Text { id, text, .. } if text.text == "Pi" => {
                    label = Some(id);
                }
                _ => {}
            }
        }
    }
    let anchor = anchor.expect("floating anchor");
    let chip = *parents
        .iter()
        .find(|(_, parent)| **parent == anchor)
        .unwrap()
        .0;
    let label = label.expect("real Pi label");
    let trigger = parents[&label];
    let chevron = *parents
        .iter()
        .find(|(node, parent)| **parent == trigger && **node != label)
        .unwrap()
        .0;
    let relative_y = |mut node: NodeId| {
        let mut y = 0.0;
        while node != chip {
            y += frames[&node].origin.y.0;
            node = parents[&node];
        }
        y
    };
    let chip_height = frames[&chip].size.height.0;
    for (name, node) in [("label", label), ("chevron", chevron)] {
        let y = relative_y(node);
        let height = frames[&node].size.height.0;
        assert!(
            (y + height / 2.0 - chip_height / 2.0).abs() <= 0.5,
            "{name} must be vertically centered: y={y}, height={height}, chip={chip_height}; frames={frames:?}"
        );
    }
}

#[component]
fn BrandedAgentPillFixture() -> impl IntoElement {
    let mut pi = SettingChoice::new(
        "session-agent-option-pi",
        "Pi",
        SettingAction::Settings(SettingsIntent::SwitchDraftAgent {
            incarnation: 1,
            membership_epoch: 1,
            agent: "pi".into(),
        }),
    );
    pi.selected = true;
    let codex_acp = SettingChoice::new(
        "session-agent-option-codex-acp",
        "Codex (ACP)",
        SettingAction::Settings(SettingsIntent::SwitchDraftAgent {
            incarnation: 1,
            membership_epoch: 1,
            agent: "codex-acp".into(),
        }),
    );
    chip_fixture(
        "agent-pill",
        vec![pi, codex_acp],
        "branded agent chip anchor",
    )
}

#[test]
fn branded_agent_pill_mounts_agent_logo_and_centers_all_parts() {
    let mut core = Core::new(ApproxTextEngine, Size::new(Points(300.0), Points(150.0)));
    core.set_components(nsh_base::registry());
    core.mount_root(&Root::new::<BrandedAgentPillFixture>(|| ()));
    let mut frames = HashMap::new();
    let mut parents = HashMap::new();
    let mut styles = HashMap::new();
    let mut drawings = HashMap::new();
    let mut label = None;
    for _ in 0..8 {
        let mut events = Vec::new();
        core.take_events(&mut events);
        for event in events {
            match event {
                nsh_core::element::JsEvent::LayoutListener {
                    host,
                    id,
                    listener,
                    frame,
                } => {
                    core.component_layout(host, id, &listener, frame);
                }
                nsh_core::element::JsEvent::Event(id, kind, payload) => {
                    core.component_event(id, kind, &payload);
                }
                _ => {}
            }
        }
        core.run_component_tasks();
        let Some(batch) = core.commit() else {
            continue;
        };
        for item in batch.items {
            match item {
                MountItem::Insert { parent, child, .. } => {
                    parents.insert(child, parent);
                }
                MountItem::Frame { id, frame } => {
                    frames.insert(id, frame);
                }
                MountItem::ViewStyle { id, style } => {
                    styles.insert(id, *style);
                }
                MountItem::Canvas { id, drawing } => {
                    drawings.insert(id, drawing);
                }
                MountItem::Text { id, text, .. } if text.text == "Pi" => {
                    label = Some(id);
                }
                _ => {}
            }
        }
    }
    let label = label.expect("real Pi label");
    let trigger = parents[&label];
    let trigger_style = &styles[&trigger];
    assert!(
        trigger_style.border_radius.0 >= frames[&trigger].size.height.0 / 2.0,
        "agent trigger keeps pill shape: {trigger_style:?}"
    );
    let children: Vec<NodeId> = parents
        .iter()
        .filter_map(|(node, parent)| (*parent == trigger).then_some(*node))
        .collect();
    let logo = children
        .iter()
        .copied()
        .find(|node| {
            drawings.contains_key(node)
                && (frames[node].size.width.0
                    - octarium_ui_theme::style::dimension::COMPOSER_AGENT_MARK)
                    .abs()
                    < 0.5
        })
        .expect("agent pill mounts brand SVG logo next to the trailing chevron");
    assert_eq!(
        frames[&logo].size.width.0,
        octarium_ui_theme::style::dimension::COMPOSER_AGENT_MARK
    );
    assert!(
        frames[&logo].origin.x.0 < frames[&label].origin.x.0,
        "logo precedes label inside the pill"
    );
    let trigger_height = frames[&trigger].size.height.0;
    for (name, node) in [("logo", logo), ("label", label)] {
        let y = frames[&node].origin.y.0;
        let height = frames[&node].size.height.0;
        assert!(
            (y + height / 2.0 - trigger_height / 2.0).abs() <= 0.5,
            "{name} must be vertically centered in pill: y={y}, height={height}, trigger={trigger_height}"
        );
    }
}
