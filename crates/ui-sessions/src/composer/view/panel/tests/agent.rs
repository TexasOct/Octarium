//! Mount the real Agent selector inside its floating reading chip.
use std::{cell::RefCell, collections::HashMap, rc::Rc};

use nsh_core::{
    ApproxTextEngine, Core, MountItem, NodeId, Points, Size, element::Root, prelude::*,
};
use octarium_api::{BackendId, ServiceId, SessionKey, WorkspaceKey, snapshots::SettingControl};
use octarium_domain::{
    RuntimeState, SessionId,
    workspace::{ProjectId, WorkspaceId},
};

use super::super::floating_chip;
use crate::{
    composer::{
        state::{Composer, ComposerModel},
        view::{AgentActions, selectors},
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

#[component]
fn AgentChipFixture() -> impl IntoElement {
    let service = ServiceId {
        backend: BackendId::parse("agent-chip").unwrap(),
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
        generation: Some(1),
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
    row.agent.target = Some(AgentTarget {
        service: service.clone(),
        session: key.clone(),
        incarnation: 1,
        generation: Some(1),
        revision: 1,
        connection: 1,
        project: ProjectId::from_persisted_path(std::path::Path::new("/agent-chip")).unwrap(),
    });
    row.agent.control = Some(SettingControl::new("Pi", true, vec![]));
    let composer = Composer::new(
        signal(Model { service, row }),
        signal(Some(key)),
        signal(false),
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
            floating_chip(selectors::agent_selector(
                composer,
                AgentActions {
                    disabled: Rc::new(|_| false),
                    create: Rc::new(|_| {}),
                },
                copy,
            ))
            .label("agent chip anchor"),
        ),
    )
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
