//! Count production property callbacks and assert live control behavior together.
use std::collections::HashMap;

use super::*;

struct Panel {
    core: Core<ApproxTextEngine>,
    host: nsh_core::NodeId,
    native: nsh_core::NodeId,
    props: HashMap<nsh_core::NodeId, nsh_core::ViewProps>,
}
impl Panel {
    fn new() -> Self {
        PANEL.set(true);
        let mut core = Core::new(ApproxTextEngine, Size::new(Points(640.), Points(600.)));
        core.set_components(nsh_base::registry());
        core.set_content_culling(false);
        core.mount_root(&Root::new::<Fixture>(|| ()));
        let mut panel = Self {
            core,
            host: Default::default(),
            native: Default::default(),
            props: HashMap::new(),
        };
        panel.collect();
        PANEL.set(false);
        panel
    }
    fn collect(&mut self) {
        if let Some(batch) = self.core.commit() {
            for item in batch.items {
                match item {
                    MountItem::Component { id, name }
                        if name.as_ref() == crate::composer::macos::NAME =>
                    {
                        self.native = id
                    }
                    MountItem::ViewProps { id, props } => {
                        if props.accessibility.label.as_deref() == Some("engine action") {
                            self.host = id;
                        }
                        self.props.insert(id, *props);
                    }
                    MountItem::Delete { id } => {
                        self.props.remove(&id);
                    }
                    _ => {}
                }
            }
        }
    }
    fn action<T: 'static>(&mut self, action: impl FnOnce() -> T + 'static) -> T {
        let value = Rc::new(RefCell::new(None));
        let output = value.clone();
        ACTION.set(Some(Box::new(move || {
            *output.borrow_mut() = Some(action())
        })));
        assert!(
            self.core
                .component_event(self.host, EventKind::Press, &EventPayload::None)
        );
        self.collect();
        value.borrow_mut().take().unwrap()
    }
    fn editor(
        &mut self,
        c: &Composer<Model>,
        kind: EditorKind,
        text: &str,
        marked: bool,
        head: usize,
    ) {
        let c = c.clone();
        let proposal = self.action(move || c.editor_proposal().unwrap());
        assert!(
            self.core.component_event(
                self.native,
                EventKind::NativeEvent,
                &EventPayload::Native {
                    name: "editor".into(),
                    data: serde_json::to_value(EditorEvent {
                        kind,
                        request_id: Some(proposal.request.request_id),
                        source: Some(proposal.source),
                        authority_request: Some(proposal.authority_request),
                        current: EditorSnapshot {
                            text: text.into(),
                            selection: Selection { anchor: head, head },
                            editable: proposal.request.editable
                        },
                        marked,
                    })
                    .unwrap(),
                }
            )
        );
        self.collect();
    }
    fn control(&self, label: MessageId) -> (nsh_core::NodeId, &nsh_core::ViewProps) {
        let label = octarium_i18n::I18n::new(Default::default()).tr(label, &[]);
        self.props
            .iter()
            .find(|(_, props)| props.accessibility.label.as_deref() == Some(label.as_str()))
            .map(|(id, props)| (*id, props))
            .unwrap_or_else(|| panic!("missing control {label}"))
    }
    fn disabled(&self, label: MessageId) -> bool {
        self.control(label).1.accessibility.state.disabled
    }
}

#[test]
fn native_candidate_and_caret_updates_do_not_recompute_unchanged_control_properties() {
    let mut panel = Panel::new();
    let (composer, model, port) = FIXTURE.take().unwrap();
    *port.2.borrow_mut() = Some(Vec::new());
    panel.action(move || model.update(|m| m.row.composer.sendable = true));
    panel.editor(&composer, EditorKind::Adopted, "unsent draft", false, 12);
    let send = panel.control(MessageId::SessionSendAccessibility).0;
    let add = panel.control(MessageId::ComposerAttachmentAdd).0;
    assert!(!panel.disabled(MessageId::SessionSendAccessibility));
    assert!(!panel.disabled(MessageId::ComposerAttachmentAdd));
    panel.editor(&composer, EditorKind::Changed, "unsent draft候", true, 13);
    assert!(panel.disabled(MessageId::SessionSendAccessibility));
    assert!(panel.disabled(MessageId::ComposerAttachmentAdd));
    super::super::super::probes::take();
    for (text, head) in [
        ("unsent draft候选", 14),
        ("unsent draft候選", 14),
        ("unsent draft候選", 13),
        ("unsent draft候選", 14),
    ] {
        panel.editor(&composer, EditorKind::Changed, text, true, head);
    }
    let counts = super::super::super::probes::take();
    assert_eq!(
        counts,
        (0, 0),
        "stable marked-input controls recomputed: {counts:?}"
    );
    assert!(panel.disabled(MessageId::SessionSendAccessibility));
    assert!(panel.disabled(MessageId::ComposerAttachmentAdd));
    panel.editor(&composer, EditorKind::Changed, "unsent draft", false, 12);
    assert!(
        panel.disabled(MessageId::SessionSendAccessibility),
        "native commit still waits for its worker ACK"
    );
    let c = composer.clone();
    panel.action(move || nsh_core::element::batch(|| c.submit_pending()));
    let ack = port.2.borrow().as_ref().unwrap().last().unwrap().0.clone();
    let c = composer.clone();
    panel.action(move || {
        nsh_core::element::batch(|| {
            model.update(|m| m.row.composer.edit_version = ack.version);
            c.retire_applied_edits(vec![ack]);
        })
    });
    assert!(
        !panel.disabled(MessageId::SessionSendAccessibility),
        "unmark + exact ACK must restore Send"
    );
    assert!(!panel.disabled(MessageId::ComposerAttachmentAdd));
    assert_eq!(panel.control(MessageId::SessionSendAccessibility).0, send);
    assert_eq!(panel.control(MessageId::ComposerAttachmentAdd).0, add);
    super::super::super::probes::take();
    for head in [11, 12, 11, 12] {
        panel.editor(&composer, EditorKind::Changed, "unsent draft", false, head);
    }
    assert_eq!(
        super::super::super::probes::take(),
        (0, 0),
        "unmarked caret motion must not republish unchanged button properties"
    );

    // The equality boundary must not freeze real admission or label changes.
    panel.action(move || {
        model.update(|m| {
            m.row.composer.sendable = false;
            m.row.composer.removable = false;
            m.row.stop.visible = true;
            m.row.stop.enabled = true;
            m.row.composer.mode = Some(PromptMode::FollowUp);
        })
    });
    assert!(panel.disabled(MessageId::SessionQueueAdd));
    assert!(panel.disabled(MessageId::ComposerAttachmentAdd));
    assert!(!panel.disabled(MessageId::SessionStopAccessibility));
    assert_eq!(panel.control(MessageId::SessionQueueAdd).0, send);
    panel.action(move || {
        model.update(|m| {
            m.row.composer.sendable = true;
            m.row.composer.removable = true;
            m.row.stop.enabled = false;
            m.row.composer.mode = Some(PromptMode::Prompt);
        })
    });
    assert!(!panel.disabled(MessageId::SessionSendAccessibility));
    assert!(!panel.disabled(MessageId::ComposerAttachmentAdd));
    assert!(panel.disabled(MessageId::SessionStopAccessibility));

    let selected = SELECTED.take().unwrap();
    panel.action(move || selected.set(None));
    assert!(panel.disabled(MessageId::SessionSendAccessibility));
    assert!(panel.disabled(MessageId::ComposerAttachmentAdd));
    // Complete the real revocation before asking the native host to adopt the
    // selected source again; selection alone never acknowledges a proposal.
    panel.editor(&composer, EditorKind::Adopted, "unsent draft", false, 12);
    panel.action(move || selected.set(Some(model.with(|m| m.row.key.clone()))));
    panel.editor(&composer, EditorKind::Adopted, "unsent draft", false, 12);
    assert!(!panel.disabled(MessageId::SessionSendAccessibility));
    assert!(!panel.disabled(MessageId::ComposerAttachmentAdd));
}
