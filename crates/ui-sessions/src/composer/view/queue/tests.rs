//! Production queue controls in the locked NSH Core; not native AppKit acceptance.
use std::{cell::RefCell, rc::Rc};

use nsh_core::{
    ApproxTextEngine, Core, EventKind, EventPayload, MountItem, Points, Size, element::Root,
};
use octarium_api::{
    BackendId, ServiceId, SessionKey, WorkspaceKey,
    commands::PromptMode,
    identity::{QueueItemId, RuntimeLease},
};
use octarium_domain::{RuntimeState, SessionId, session::DraftMode, workspace::WorkspaceId};

use super::*;
use crate::{
    composer::{
        edits::EditAck,
        port::SessionPort,
        protocol::{EditorEvent, EditorSnapshot, EventKind as EditorKind, Selection},
    },
    controller::{
        AgentIntent, DecisionIntent, DiscoveryIntent, QueueIntent, QueueView, RemoveAttachment,
        SendIntent, SettingsSubmission, StopIntent,
    },
    row::SessionRow,
};

#[derive(Clone)]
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
        panic!("unexpected UI refusal")
    }
}
#[derive(Default)]
struct Port(
    RefCell<Vec<QueueIntent>>,
    RefCell<Vec<crate::controller::ImportAttachments>>,
);
impl SessionPort for Port {
    fn edit(&self, _: SessionKey, _: DraftMode, _: u64, _: u64, _: String) -> Result<u64, String> {
        panic!("queue controls never replace native draft text")
    }
    fn take_applied_edits(&self) -> Vec<EditAck> {
        vec![]
    }
    fn acknowledge_binding(&self, _: u64, _: SessionKey, _: u64, _: u64) -> Result<(), String> {
        Ok(())
    }
    fn composing(&self, _: bool) {}
    fn change_queue_item(&self, _: u64, intent: QueueIntent) -> Result<(), String> {
        self.0.borrow_mut().push(intent);
        Ok(())
    }
    fn send(&self, _: u64, _: SendIntent) -> Result<(), String> {
        panic!("queue control must not synthesize Send")
    }
    fn stop_work(&self, _: u64, _: StopIntent) -> Result<(), String> {
        panic!("priority must not abort")
    }
    fn import_attachments(
        &self,
        intent: crate::controller::ImportAttachments,
    ) -> Result<(), String> {
        self.1.borrow_mut().push(intent);
        Ok(())
    }
    fn remove_attachment(&self, _: RemoveAttachment) -> Result<(), String> {
        panic!("not used")
    }
    fn discover_commands(&self, _: u64, _: DiscoveryIntent) -> Result<(), String> {
        Ok(())
    }
    fn decide(&self, _: u64, _: DecisionIntent) -> Result<(), String> {
        panic!("not used")
    }
    fn new_agent_session(&self, _: u64, _: AgentIntent) -> Result<(), String> {
        panic!("not used")
    }
    fn session_settings(&self, _: SettingsSubmission) -> Result<(), String> {
        panic!("not used")
    }
}
type FixtureState = (Composer<Model>, Signal<Model>, Rc<Port>);
thread_local! {
    static FIXTURE: RefCell<Option<FixtureState>> = const { RefCell::new(None) };
    static ACTION: RefCell<Option<Box<dyn FnOnce()>>> = const { RefCell::new(None) };
    static PANEL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static TOASTS: RefCell<Vec<UiText>> = const { RefCell::new(Vec::new()) };
    static STACK_COUNT: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}
#[component]
fn Fixture() -> impl IntoElement {
    let service = ServiceId {
        backend: BackendId::parse("queue-ui").unwrap(),
        epoch: 1,
    };
    let key = SessionKey {
        workspace: WorkspaceKey {
            backend: service.backend.clone(),
            workspace: WorkspaceId::parse("workspace").unwrap(),
        },
        session: SessionId::new("session"),
    };
    let target = StopTarget {
        lease: RuntimeLease {
            service: service.clone(),
            session: key.clone(),
            generation: 1,
        },
        incarnation: 1,
    };
    let mut row = SessionRow {
        key: key.clone(),
        title: "session".into(),
        state: RuntimeState::Running,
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
        queue: QueueView::default(),
        recovery_status: String::new(),
        permissions: vec![],
        permission_timeout: None,
        history_error: None,
    };
    row.composer.binding = 1;
    row.composer.editable = true;
    row.composer.removable = true;
    row.composer.text = "unsent draft".into();
    row.queue.target = Some(target.clone());
    row.queue.cards = (1..=2)
        .map(|sequence| QueueCard {
            item: QueueItemId::new(
                target.lease.clone(),
                std::num::NonZeroU64::new(sequence).unwrap(),
            ),
            mode: PromptMode::FollowUp,
            text: "equal caption 中文".into(),
            image_count: 2,
            mutable: true,
            resume: sequence == 1,
            priority: true,
        })
        .collect();
    if let Some(count) = STACK_COUNT.get() {
        let template = row.queue.cards[0].clone();
        row.queue.cards = (1..=count)
            .map(|i| {
                let mut card = template.clone();
                card.item = QueueItemId::new(
                    card.item.lease().clone(),
                    std::num::NonZeroU64::new(i as u64).unwrap(),
                );
                card.resume = false;
                card.text = if i == 1 {
                    String::new()
                } else {
                    format!("summary {i}: {}", "unbroken/long/path/".repeat(40))
                };
                card
            })
            .collect();
    }
    let model = signal_with(Model { service, row }, SignalEquals::Never);
    let port = Rc::new(Port::default());
    let composer = Composer::new(
        model,
        signal(Some(key)),
        signal(false),
        Some(port.clone()),
        Rc::new(|| {}),
    );
    composer.start();
    let copy = signal_with(
        Rc::new(RefCell::new(octarium_i18n::I18n::new(Default::default()))),
        SignalEquals::Never,
    )
    .read_only();
    FIXTURE.set(Some((composer.clone(), model, port)));
    provide_context(super::super::ComposerFeedback(Rc::new(|message| {
        TOASTS.with(|toasts| toasts.borrow_mut().push(message))
    })));
    let root = view().label("engine action").on_press(|| {
        if let Some(action) = ACTION.take() {
            action();
        }
    });
    if PANEL.get() {
        root.child(super::super::panel(
            composer,
            super::super::AgentActions {
                disabled: Rc::new(|_| true),
                create: Rc::new(|_| {}),
            },
            view(),
            signal(600.0),
            computed(|| false),
            copy,
            super::super::ComposerOptions {
                ui_font_family: computed(|| None),
                focus: None,
            },
        ))
    } else {
        root.child(status(
            composer,
            signal(if STACK_COUNT.get().is_some() {
                300.0
            } else {
                600.0
            }),
            copy,
        ))
    }
}
fn action(
    core: &mut Core<ApproxTextEngine>,
    host: nsh_core::NodeId,
    action: impl FnOnce() + 'static,
) {
    ACTION.set(Some(Box::new(action)));
    core.component_event(host, EventKind::Press, &EventPayload::None);
    core.commit();
}
#[test]
fn mounted_queue_buttons_use_exact_occurrence_and_never_abort_or_replace_native_draft() {
    let mut core = Core::new(ApproxTextEngine, Size::new(Points(390.0), Points(600.0)));
    core.set_components(nsh_base::registry());
    core.set_content_culling(false);
    core.mount_root(&Root::new::<Fixture>(|| ()));
    let mut host = None;
    let mut edit = vec![];
    let mut priority = vec![];
    for item in core.commit().unwrap().items {
        if let MountItem::ViewProps { id, props } = item {
            match props.accessibility.label.as_deref() {
                Some("engine action") => host = Some(id),
                Some("Edit queued message") => edit.push(id),
                Some("Move to the front of the follow-up queue") => priority.push(id),
                _ => {}
            }
        }
    }
    assert_eq!(edit.len(), 2);
    assert_eq!(priority.len(), 2);
    priority.sort_by(|a, b| {
        core.measure(*a)
            .unwrap()
            .page
            .y
            .0
            .total_cmp(&core.measure(*b).unwrap().page.y.0)
    });
    edit.sort_by(|a, b| {
        core.measure(*a)
            .unwrap()
            .page
            .y
            .0
            .total_cmp(&core.measure(*b).unwrap().page.y.0)
    });
    let (composer, model, port) = FIXTURE.take().unwrap();
    let adopted = composer.clone();
    action(&mut core, host.unwrap(), move || {
        let proposal = adopted.editor_proposal().unwrap();
        adopted.editor_event(&EditorEvent {
            kind: EditorKind::Adopted,
            request_id: Some(proposal.request.request_id),
            source: Some(proposal.source),
            authority_request: Some(proposal.authority_request),
            current: EditorSnapshot {
                text: proposal.request.text,
                selection: Selection::default(),
                editable: proposal.request.editable,
            },
            marked: false,
        });
        assert!(adopted.permission_source().is_some());
    });
    core.component_event(priority[1], EventKind::Press, &EventPayload::None);
    core.commit();
    assert_eq!(port.0.borrow().len(), 1);
    assert_eq!(
        port.0.borrow()[0].item.sequence().get(),
        2,
        "equal captions do not alias"
    );
    assert_eq!(port.0.borrow()[0].action, QueueItemAction::Priority);
    action(&mut core, host.unwrap(), move || {
        assert_eq!(model.with(|m| m.row.composer.text.clone()), "unsent draft")
    });
    core.component_event(priority[1], EventKind::Press, &EventPayload::None);
    core.commit();
    assert_eq!(
        port.0.borrow().len(),
        1,
        "pending admission latch prevents duplicate click"
    );
    let next = composer.clone();
    let observed_port = port.clone();
    action(&mut core, host.unwrap(), move || {
        let submission = port.0.borrow()[0].submission;
        next.observe_watermarks(crate::controller::mailbox::Watermarks {
            queue: submission,
            ..Default::default()
        });
        model.update(|m| {
            for c in &mut m.row.queue.cards {
                c.mutable = false;
            }
        });
    });
    core.component_event(edit[0], EventKind::Press, &EventPayload::None);
    core.commit();
    // No extra command is observable in the already captured port; disabled state
    // is revalidated by Composer even if an old physical event was queued.
    assert_eq!(observed_port.0.borrow().len(), 1);
}

#[derive(Default)]
struct StackMount {
    texts: std::collections::HashMap<nsh_core::NodeId, String>,
    edits: Vec<nsh_core::NodeId>,
    parents: std::collections::HashMap<nsh_core::NodeId, nsh_core::NodeId>,
    viewport: Option<nsh_core::NodeId>,
    host: nsh_core::NodeId,
    indicators: std::collections::HashMap<nsh_core::NodeId, bool>,
    scrolling: std::collections::HashMap<nsh_core::NodeId, bool>,
    content: std::collections::HashMap<nsh_core::NodeId, Size<Points>>,
    keyboard_actions: std::collections::HashSet<nsh_core::NodeId>,
}
impl StackMount {
    fn collect(&mut self, core: &mut Core<ApproxTextEngine>) {
        if let Some(batch) = core.commit() {
            for item in batch.items {
                match item {
                    MountItem::ViewProps { id, props } => {
                        if props.accessibility.label.as_deref() == Some("engine action") {
                            self.host = id;
                        }
                        if props.accessibility.label.as_deref() == Some("Edit queued message")
                            && !self.edits.contains(&id)
                        {
                            self.edits.push(id);
                        }
                        if props.focus_stop(true)
                            && props.accessibility.label.as_deref().is_some_and(|label| {
                                [
                                    "Edit queued message",
                                    "Delete queued message",
                                    "Move to the front of the follow-up queue",
                                    "Continue queue",
                                ]
                                .contains(&label)
                            })
                        {
                            self.keyboard_actions.insert(id);
                        }
                        if props.test_id.as_deref() == Some("session-queue-viewport") {
                            self.viewport = Some(id);
                        }
                    }
                    MountItem::ScrollConfig {
                        id,
                        scrollbar_visible,
                        ..
                    } => {
                        self.indicators.insert(id, scrollbar_visible);
                    }
                    MountItem::ScrollBehavior { id, behavior } => {
                        self.scrolling.insert(id, behavior.enabled);
                    }
                    MountItem::ScrollContent { id, size } => {
                        self.content.insert(id, size);
                    }
                    MountItem::Insert { parent, child, .. } => {
                        self.parents.insert(child, parent);
                    }
                    MountItem::Text { id, text, .. } => {
                        self.texts.insert(id, text.text.to_string());
                    }
                    MountItem::Remove { id } => {
                        self.texts.remove(&id);
                        self.edits.retain(|key| *key != id);
                    }
                    _ => {}
                }
            }
        }
    }
}
#[test]
fn compact_queue_stack_counts_caps_and_reorders_stable_items_without_visible_action_prose() {
    for count in [0, 1, 3, 12] {
        STACK_COUNT.set(Some(count));
        let mut core = Core::new(ApproxTextEngine, Size::new(Points(320.0), Points(300.0)));
        core.set_components(nsh_base::registry());
        core.set_content_culling(false);
        core.mount_root(&Root::new::<Fixture>(|| ()));
        let mut mount = StackMount::default();
        mount.collect(&mut core);
        let composer = FIXTURE.with(|f| f.borrow().as_ref().unwrap().0.clone());
        ACTION.set(Some(Box::new(move || {
            let proposal = composer.editor_proposal().unwrap();
            composer.editor_event(&EditorEvent {
                kind: EditorKind::Adopted,
                request_id: Some(proposal.request.request_id),
                source: Some(proposal.source),
                authority_request: Some(proposal.authority_request),
                current: EditorSnapshot {
                    text: proposal.request.text,
                    selection: Selection::default(),
                    editable: proposal.request.editable,
                },
                marked: false,
            });
        })));
        core.component_event(mount.host, EventKind::Press, &EventPayload::None);
        mount.collect(&mut core);
        assert_eq!(mount.edits.len(), count);
        for text in mount.texts.values() {
            assert!(
                ![
                    "Edit queued message",
                    "Delete queued message",
                    "Queue action acknowledged",
                    "Priority does not interrupt"
                ]
                .iter()
                .any(|label| text.contains(label)),
                "no permanent action/explanation prose: {text}"
            );
        }
        if count > 0 {
            let viewport_id = mount.viewport.unwrap();
            let viewport = core.measure(viewport_id).unwrap();
            assert!(!mount.indicators[&viewport_id], "only indicator hidden");
            assert!(mount.scrolling.get(&viewport_id).copied().unwrap_or(true));
            assert!(viewport.frame.size.height.0 <= viewport_height(300.0) + 0.1);
            assert!(
                mount.keyboard_actions.len() >= count * 3,
                "all queue controls remain keyboard stops"
            );
            if count == 12 {
                assert!(
                    mount.content[&viewport_id].height.0 > viewport.frame.size.height.0,
                    "overflow remains scroll content"
                );
                let last = *mount
                    .edits
                    .iter()
                    .max_by(|a, b| {
                        core.measure(**a)
                            .unwrap()
                            .page
                            .y
                            .0
                            .total_cmp(&core.measure(**b).unwrap().page.y.0)
                    })
                    .unwrap();
                let before = core.measure(last).unwrap().page.y.0;
                core.set_scroll_offset(
                    viewport_id,
                    nsh_core::Point::new(Points(0.0), Points(250.0)),
                    u32::MAX,
                );
                mount.collect(&mut core);
                assert!(
                    core.measure(last).unwrap().page.y.0 < before,
                    "native scroll updates still reveal later actions"
                );
                core.set_scroll_offset(
                    viewport_id,
                    nsh_core::Point::new(Points(0.0), Points(0.0)),
                    u32::MAX,
                );
                mount.collect(&mut core);
            }
            let mut ordered = mount.edits.clone();
            ordered.sort_by(|a, b| {
                core.measure(*a)
                    .unwrap()
                    .page
                    .y
                    .0
                    .total_cmp(&core.measure(*b).unwrap().page.y.0)
            });
            for (index, id) in ordered.iter().enumerate() {
                let button = core.measure(*id).unwrap();
                assert!(
                    button.page.x.0 >= 0.0 && button.page.x.0 + button.frame.size.width.0 <= 320.1,
                    "actions remain inside narrow bar"
                );
                let wrapper = mount.parents[id];
                let bar = mount.parents.get(&wrapper).copied().unwrap_or(wrapper);
                let ordinal = (index + 1).to_string();
                assert!(
                    mount
                        .texts
                        .iter()
                        .any(|(id, text)| text == &ordinal && mount.parents.get(id) == Some(&bar)),
                    "ordinal {ordinal} matches actual ordered bar"
                );
                if index > 0 {
                    assert!(button.page.y.0 > core.measure(ordered[index - 1]).unwrap().page.y.0);
                }
            }
            let before = ordered.clone();
            let (_, model, _) = FIXTURE.take().unwrap();
            ACTION.set(Some(Box::new(move || {
                model.update(|m| m.row.queue.cards.reverse())
            })));
            core.component_event(mount.host, EventKind::Press, &EventPayload::None);
            mount.collect(&mut core);
            ordered.sort_by(|a, b| {
                core.measure(*a)
                    .unwrap()
                    .page
                    .y
                    .0
                    .total_cmp(&core.measure(*b).unwrap().page.y.0)
            });
            assert_eq!(
                ordered,
                before.into_iter().rev().collect::<Vec<_>>(),
                "reorder moves the same native actions; no duplicate overlays"
            );
            assert_eq!(mount.edits.len(), count);
        }
        STACK_COUNT.set(None);
    }
    assert!((viewport_height(300.0) - 54.0).abs() < 0.01);
    assert!(viewport_height(900.0) <= 3.0 * (dimension::CONTROL_HEIGHT + space::XS));
    assert_eq!(viewport_height(f32::NAN), 0.0);
}

#[test]
fn legacy_proof_without_other_status_has_persistent_keyboard_ax_diagnostic_and_one_toast() {
    TOASTS.with(|toasts| toasts.borrow_mut().clear());
    let mut core = Core::new(ApproxTextEngine, Size::new(Points(390.0), Points(600.0)));
    core.set_components(nsh_base::registry());
    core.set_content_culling(false);
    core.mount_root(&Root::new::<Fixture>(|| ()));
    let mut mount = StackMount::default();
    mount.collect(&mut core);
    let (_, model, port) = FIXTURE.take().unwrap();
    ACTION.set(Some(Box::new(move || {
        model.update(|m| {
            m.row.queue.cards.clear();
            m.row.queue.paused = false;
            m.row.queue.status = UiText::message(MessageId::SessionQueueLegacyProof);
            assert!(m.row.recovery_status.is_empty());
            assert!(m.row.stop.status.is_empty());
            assert!(m.row.permission_timeout.is_none());
        })
    })));
    core.component_event(mount.host, EventKind::Press, &EventPayload::None);
    let expected = "An older import record has ambiguous ownership. Returned work is retained; no additional import or acknowledgment.";
    let mut diagnostic = None;
    for item in core.commit().unwrap().items {
        if let MountItem::ViewProps { id, props } = item
            && props.accessibility.label.as_deref() == Some(expected)
        {
            assert!(
                props.focus_stop(false),
                "read-only status is keyboard inspectable"
            );
            diagnostic = Some(id);
        }
    }
    let diagnostic = diagnostic
        .expect("LegacyProof remains visible even with no cards/paused/Stop/recovery status");
    assert_eq!(
        TOASTS.with(|toasts| toasts.borrow().clone()),
        vec![UiText::message(MessageId::SessionQueueLegacyProof)]
    );
    assert!(core.component_event(diagnostic, EventKind::Focus, &EventPayload::None));
    let mut readout = None;
    for item in core.commit().unwrap().items {
        if let MountItem::ViewProps { id, props } = item
            && props.test_id.as_deref() == Some("session-queue-diagnostic-text")
        {
            readout = Some(id);
        }
    }
    let readout =
        readout.expect("focus mounts a visible full diagnostic, not just the pointer tooltip");
    assert!(
        core.measure(readout)
            .is_some_and(|bounds| bounds.frame.size.height.0 > 0.0)
    );
    for width in [320.0, 900.0, 390.0] {
        ACTION.set(Some(Box::new(move || {
            model.update(|m| m.row.revision += 1)
        })));
        core.component_event(mount.host, EventKind::Press, &EventPayload::None);
        core.set_viewport(Size::new(Points(width), Points(300.0)));
        mount.collect(&mut core);
        assert!(
            core.measure(diagnostic)
                .is_some_and(|bounds| bounds.frame.size.width.0 > 0.0)
        );
    }
    assert_eq!(
        TOASTS.with(|toasts| toasts.borrow().len()),
        1,
        "model publications, keyboard inspection and resize do not replay toast"
    );
    assert!(
        port.0.borrow().is_empty(),
        "inspecting a recovery block never emits a queue mutation"
    );
}

#[test]
fn native_attachment_paste_freezes_exact_adopted_source_snapshot_and_connection() {
    use crate::{
        composer::protocol::AttachmentPaste,
        controller::{AttachmentContent, AttachmentView},
    };
    let mut core = Core::new(ApproxTextEngine, Size::new(Points(640.0), Points(600.0)));
    core.set_components(nsh_base::registry());
    core.mount_root(&Root::new::<Fixture>(|| ()));
    let host = core
        .commit()
        .unwrap()
        .items
        .into_iter()
        .find_map(|item| match item {
            MountItem::ViewProps { id, props }
                if props.accessibility.label.as_deref() == Some("engine action") =>
            {
                Some(id)
            }
            _ => None,
        })
        .unwrap();
    let (composer, model, _) = FIXTURE.take().unwrap();
    action(&mut core, host, move || {
        let proposal = composer.editor_proposal().unwrap();
        let snapshot = EditorSnapshot {
            text: proposal.request.text.clone(),
            selection: Selection::default(),
            editable: true,
        };
        composer.editor_event(&EditorEvent {
            kind: EditorKind::Adopted,
            request_id: Some(proposal.request.request_id),
            source: Some(proposal.source.clone()),
            authority_request: Some(proposal.authority_request),
            current: snapshot.clone(),
            marked: false,
        });
        let mut paste = AttachmentPaste {
            proposal,
            snapshot,
            files: vec!["file:///tmp/frozen.txt".into()],
            image: None,
            failure: None,
        };
        assert!(composer.attachment_paste_current(&paste));
        paste.snapshot.selection.head = 1;
        assert!(
            !composer.attachment_paste_current(&paste),
            "never retarget a changed native selection"
        );
        paste.snapshot.selection.head = 0;
        paste.proposal.authority_request += 1;
        assert!(
            !composer.attachment_paste_current(&paste),
            "never borrow a later connection"
        );
        model.update(|m| {
            m.row.composer.attachments.push(AttachmentView {
                occurrence: 91,
                name: "bad.pdf".into(),
                mime_type: String::new(),
                encoded_bytes: 0,
                content: AttachmentContent::Failed(UiText::message(
                    MessageId::ComposerAttachmentBinaryUnsupported,
                )),
                preview: None,
                thumbnail: None,
            })
        });
    });
}

#[test]
fn mounted_native_paste_enters_existing_import_once_and_attachment_failures_only_toast() {
    use crate::{
        composer::protocol::AttachmentPaste,
        controller::{AttachmentContent, AttachmentView},
    };
    PANEL.set(true);
    TOASTS.with(|t| t.borrow_mut().clear());
    let mut core = Core::new(ApproxTextEngine, Size::new(Points(640.0), Points(600.0)));
    core.set_components(nsh_base::registry());
    core.set_content_culling(false);
    core.mount_root(&Root::new::<Fixture>(|| ()));
    let mut native = None;
    let mut host = 0;
    let mut labels = vec![];
    let mut text = vec![];
    for item in core.commit().unwrap().items {
        match item {
            MountItem::Component { id, name } if name.as_ref() == crate::composer::macos::NAME => {
                native = Some(id)
            }
            MountItem::ViewProps { id, props } => {
                if let Some(label) = props.accessibility.label {
                    if label.as_ref() == "engine action" {
                        host = id;
                    }
                    labels.push(label.to_string());
                }
            }
            MountItem::Text { text: value, .. } => text.push(value.text.to_string()),
            _ => {}
        }
    }
    let add =
        octarium_i18n::I18n::new(Default::default()).tr(MessageId::ComposerAttachmentAdd, &[]);
    assert_eq!(
        labels.iter().filter(|label| *label == &add).count(),
        1,
        "one paperclip button"
    );
    assert!(!text.iter().any(|text| text == &add
        || text == "Paste attachment"
        || text == "Send"
        || text == "Add message to queue"));
    let (composer, model, port) = FIXTURE.take().unwrap();
    let captured = Rc::new(RefCell::new(None));
    let slot = captured.clone();
    action(&mut core, host, move || {
        let proposal = composer.editor_proposal().unwrap();
        let snapshot = EditorSnapshot {
            text: proposal.request.text.clone(),
            selection: Selection::default(),
            editable: true,
        };
        composer.editor_event(&EditorEvent {
            kind: EditorKind::Adopted,
            request_id: Some(proposal.request.request_id),
            source: Some(proposal.source.clone()),
            authority_request: Some(proposal.authority_request),
            current: snapshot.clone(),
            marked: false,
        });
        *slot.borrow_mut() = Some(AttachmentPaste {
            proposal,
            snapshot,
            files: vec!["file:///tmp/frozen%20source.txt".into()],
            image: Some("data:image/png;base64,later-image-must-not-win".into()),
            failure: None,
        });
    });
    assert!(core.component_event(
        native.unwrap(),
        EventKind::NativeEvent,
        &EventPayload::Native {
            name: "attachmentPaste".into(),
            data: serde_json::to_value(captured.borrow().as_ref().unwrap()).unwrap()
        }
    ));
    core.commit();
    assert_eq!(port.1.borrow().len(), 1);
    assert!(
        port.1.borrow()[0].sources
            == vec![crate::controller::AttachmentSource::Path(
                "/tmp/frozen source.txt".into()
            )]
    );
    assert!(TOASTS.with(|t| t.borrow().is_empty()));
    let updates = model;
    action(&mut core, host, move || {
        updates.update(|m| {
            m.row.composer.attachments.push(AttachmentView {
                occurrence: 91,
                name: "bad.pdf".into(),
                mime_type: String::new(),
                encoded_bytes: 0,
                content: AttachmentContent::Failed(UiText::message(
                    MessageId::ComposerAttachmentBinaryUnsupported,
                )),
                preview: None,
                thumbnail: None,
            })
        })
    });
    assert_eq!(TOASTS.with(|t| t.borrow().len()), 1);
    // A fresh model publication and resize do not replay the failed occurrence.
    action(&mut core, host, move || {
        updates.update(|m| m.row.revision += 1)
    });
    core.set_viewport(Size::new(Points(390.0), Points(300.0)));
    let mut inline_error = false;
    if let Some(batch) = core.commit() {
        for item in batch.items {
            if let MountItem::Text { text, .. } = item {
                inline_error |= text.text.contains("Only UTF-8")
                    || text.text.contains("Attachment unavailable");
            }
        }
    }
    assert_eq!(TOASTS.with(|t| t.borrow().len()), 1);
    assert!(
        !inline_error,
        "attachment error must not own composer text height"
    );
    ACTION.set(Some(Box::new(move || {
        updates.update(|m| {
            for occurrence in 92..=94 {
                m.row.composer.attachments.push(AttachmentView {
                    occurrence,
                    name: format!("very-long-filename-{occurrence}.txt"),
                    mime_type: "text/plain".into(),
                    encoded_bytes: 20,
                    content: AttachmentContent::Loading,
                    preview: None,
                    thumbnail: None,
                });
            }
        })
    })));
    core.component_event(host, EventKind::Press, &EventPayload::None);
    let mut tiles = Vec::new();
    let mut new_native = false;
    for _ in 0..4 {
        if let Some(batch) = core.commit() {
            for item in batch.items {
                match item {
                    MountItem::ViewProps { id, props }
                        if props.test_id.as_deref() == Some("composer-attachment-tile") =>
                    {
                        tiles.push(id)
                    }
                    MountItem::Component { name, .. }
                        if name.as_ref() == crate::composer::macos::NAME =>
                    {
                        new_native = true
                    }
                    _ => {}
                }
            }
        }
    }
    assert_eq!(
        tiles.len(),
        3,
        "three additional native tiles, not filename rows"
    );
    assert!(
        !new_native,
        "adding/removing media never remounts the editor"
    );
    let native_rect = core.measure(native.unwrap()).unwrap();
    let first_y = core.measure(tiles[0]).unwrap().page.y.0;
    for tile in tiles {
        let tile = core.measure(tile).unwrap();
        assert_eq!(tile.frame.size.width.0, dimension::COMPOSER_ATTACHMENT_TILE);
        assert_eq!(
            tile.frame.size.height.0,
            dimension::COMPOSER_ATTACHMENT_TILE
        );
        assert!(
            (tile.page.y.0 - first_y).abs() < 0.2,
            "one horizontal scroll row"
        );
        assert!(
            tile.page.y.0 + tile.frame.size.height.0 <= native_rect.page.y.0,
            "media is above text input"
        );
    }
    PANEL.set(false);
}
