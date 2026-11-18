use std::{cell::Cell, rc::Rc};

use nsh_core::element::reactive::{Runtime, create_root};
use octarium_api::{BackendId, SessionKey, WorkspaceKey};
use octarium_domain::{SessionId, session::message::MessageRole, workspace::WorkspaceId};
use octarium_ui_message::{
    groups::ActivityGroups,
    input::{TranscriptRead, TranscriptRevision},
    locale::SessionLocale,
    presentation::Presentation,
    rows,
};

use super::*;

fn source(name: &str) -> ReadingSource {
    (
        SessionKey {
            workspace: WorkspaceKey {
                backend: BackendId::parse("reading-updates").unwrap(),
                workspace: WorkspaceId::parse("workspace").unwrap(),
            },
            session: SessionId::new(name),
        },
        Some(1),
        Some(1),
    )
}

fn projected(namespace: u64) -> Vec<TranscriptRow> {
    projected_with_roles(namespace, [MessageRole::User, MessageRole::Assistant])
}

fn projected_with_roles(
    namespace: u64,
    roles: impl IntoIterator<Item = MessageRole>,
) -> Vec<TranscriptRow> {
    use octarium_domain::{
        ConversationState, TimelineItem,
        session::message::{ContentBlock, NormalizedMessage},
    };
    let mut state = ConversationState::default();
    for (index, role) in roles.into_iter().enumerate() {
        state
            .timeline
            .push(TimelineItem::HistoryMessage(NormalizedMessage::new(
                role,
                vec![ContentBlock::Text(
                    format!("Synthetic reading {index}").into(),
                )],
                serde_json::Value::Null,
            )));
    }
    let mut presentation = Presentation::default();
    let read = TranscriptRead::new(
        &state.timeline,
        state.streaming.as_ref(),
        state.streaming_hidden,
        &state.phase,
        &state.activities,
        TranscriptRevision::Canonical(1),
        TranscriptRevision::NoStream,
        None,
        None,
        &[],
        state.work_started_at,
    );
    presentation.update_read(read, |_, _| true);
    let mut groups = ActivityGroups::default();
    groups.rebuild(&presentation.rows, |_| false);
    rows::project(
        namespace,
        &groups,
        &SessionLocale::new(Default::default()),
        None,
    )
}

fn notifications<T: Clone + 'static>(value: Signal<T>) -> (Memo<()>, Rc<Cell<usize>>) {
    let count = Rc::new(Cell::new(0));
    let observed = count.clone();
    // Force a dependent read after each publication: root-construction user
    // effects otherwise coalesce the whole test into one scheduling round.
    let dependent = computed(move || {
        value.with(|_| observed.set(observed.get() + 1));
    });
    dependent.get_untracked();
    (dependent, count)
}

#[test]
fn cold_reading_waits_for_visibility_and_visited_source_survives_parking() {
    let runtime = Runtime::default();
    let _entered = runtime.enter();
    let (owner, ()) = create_root(|| {
        let a = source("a");
        let b = source("b");
        let current = signal(Some(a.clone()));
        let visible = signal(false);
        let admitted = admitted_source(
            computed(move || current.get()),
            computed(move || visible.get()),
        );
        assert_eq!(admitted.get_untracked(), None);
        visible.set(true);
        assert_eq!(admitted.get_untracked(), Some(a.clone()));
        visible.set(false);
        assert_eq!(admitted.get_untracked(), Some(a.clone()));
        current.set(Some(b.clone()));
        assert_eq!(
            admitted.get_untracked(),
            None,
            "a parked replacement is cold"
        );
        visible.set(true);
        assert_eq!(admitted.get_untracked(), Some(b.clone()));
        let mut reopened = b;
        reopened.1 = Some(2);
        visible.set(false);
        current.set(Some(reopened.clone()));
        assert_eq!(
            admitted.get_untracked(),
            None,
            "incarnation is part of admission"
        );
        visible.set(true);
        assert_eq!(admitted.get_untracked(), Some(reopened.clone()));
        visible.set(false);
        reopened.2 = Some(2);
        current.set(Some(reopened.clone()));
        assert_eq!(
            admitted.get_untracked(),
            None,
            "namespace is part of admission"
        );
        visible.set(true);
        assert_eq!(admitted.get_untracked(), Some(reopened));
        current.set(None);
        assert_eq!(admitted.get_untracked(), None);
    });
    owner.dispose();
}

#[component]
fn ColdReading() -> impl IntoElement {
    use crate::nsh::{
        ui::{dock::pane::Pane, shell::layout::Layout},
        window::{
            ViewState,
            session::hosts::tests::{Mailbox, fixture_session},
        },
    };
    let mut state = ViewState::fixture_unavailable();
    state.port = Some(Rc::new(Mailbox::default()));
    provide_context(crate::nsh::ui::notifications::Notifications::new());
    let copy = signal_with(
        Rc::new(std::cell::RefCell::new(octarium_i18n::I18n::new(
            Default::default(),
        ))),
        SignalEquals::Never,
    );
    state.attach_copy(copy.read_only());
    let host = fixture_session(&state, crate::nsh::ui::dock::tree::LeafId(0));
    state.model.update(|model| {
        model.sessions[0].transcript = std::sync::Arc::new(projected(rows::next_namespace()));
        model.status = crate::nsh::model::Status::Observing;
    });
    let pane = Pane::new(&state);
    let layout = Layout::new(&state, &pane);
    let visible = signal(false);
    view()
        .w_full()
        .h_full()
        .child(
            view()
                .optional_label(Some("Toggle reading".into()))
                .on_press(move || {
                    visible.set(!visible.get_untracked());
                }),
        )
        .child(crate::nsh::ui::conversation::conversation(
            state,
            layout,
            computed(move || visible.get()),
            Some(host),
            computed(|| None),
            copy.read_only(),
        ))
}

#[test]
fn cold_mount_skips_transcript_and_parking_preserves_scroll_and_composer_nodes() {
    use nsh_core::element::Root;

    use crate::nsh::ui::shell::menu::tests::MenuHarness;
    let mut app = MenuHarness::new(&Root::new::<ColdReading>(|| ()), 1180., 780.);
    let cold_scrolls = app.vertical_scrolls.clone();
    let composers = app.components.clone();
    assert!(
        !composers.is_empty(),
        "composer must mount even for a cold reading"
    );
    let toggle = app.labels["Toggle reading"];
    let toggle_reading = |app: &mut MenuHarness| {
        assert!(app.core.component_event(
            toggle,
            nsh_core::EventKind::Press,
            &nsh_core::EventPayload::None
        ));
        app.settle();
    };
    toggle_reading(&mut app);
    let reading: Vec<_> = app
        .vertical_scrolls
        .difference(&cold_scrolls)
        .copied()
        .collect();
    assert_eq!(
        reading.len(),
        1,
        "first visit mounts exactly one reading scroll"
    );
    let nodes = app.parents.clone();
    for _ in 0..4 {
        app.updates.clear();
        toggle_reading(&mut app);
        assert!(app.vertical_scrolls.contains(&reading[0]));
        assert_eq!(app.components, composers, "composer custody changed");
        assert_eq!(
            app.parents, nodes,
            "parking/reveal replaced mounted reading nodes"
        );
        assert!(
            !app.updates
                .iter()
                .any(|(_, kind)| *kind == "delete" || *kind == "create")
        );
    }
}

thread_local! {
    static PAGING_REQUESTS: Cell<usize> = const { Cell::new(0) };
}

const OLDER_ROWS: usize = 8;
const INITIAL_ROWS: usize = 16;

fn paging_rows(namespace: u64) -> [Vec<TranscriptRow>; 3] {
    let complete = projected_with_roles(
        namespace,
        [MessageRole::User, MessageRole::Assistant]
            .into_iter()
            .cycle()
            .take(OLDER_ROWS + INITIAL_ROWS + 1),
    );
    [
        complete[OLDER_ROWS..OLDER_ROWS + INITIAL_ROWS].to_vec(),
        complete[OLDER_ROWS..].to_vec(),
        complete,
    ]
}

#[component]
fn PagingReading() -> impl IntoElement {
    let captured = source("paging");
    let transcript_source = captured.clone();
    let [original, appended, prepended] = paging_rows(rows::next_namespace());
    let published = signal(original);
    let cache_revision = signal(1);
    let list_ref = element_ref();
    let copy = signal_with(
        Rc::new(std::cell::RefCell::new(octarium_i18n::I18n::new(
            Default::default(),
        ))),
        SignalEquals::Never,
    );
    view()
        .flex_col()
        .w_full()
        .h_full()
        .child(super::super::transcript(
            captured.clone(),
            super::super::TranscriptContext {
                source: computed(move || Some(transcript_source.clone())),
                rows: computed(move || published.get()),
                disclosures: signal(HashMap::new()),
                intents: signal(HashMap::from([(captured.clone(), false)])),
                at_latest: signal(false),
                transcript_ref: element_ref(),
                list_ref,
                paging: Some(super::super::HistoryPaging {
                    status: computed(move || {
                        let revision = cache_revision.get();
                        Some(crate::HistoryStatus {
                            load: crate::HistoryLoad::Ready,
                            stale: false,
                            pages: revision as usize,
                            has_older: true,
                            cached_bytes: 0,
                            cache_revision: revision,
                            reader_revision: 1,
                        })
                    }),
                    has_earlier: computed(|| true),
                    request_generation: computed(|| 1),
                    request: Rc::new(|generation| {
                        assert_eq!(generation, 1);
                        PAGING_REQUESTS.with(|requests| requests.set(requests.get() + 1));
                        Ok(())
                    }),
                }),
                message_navigation: None,
                inset: computed(|| 0.0),
                copy: copy.read_only(),
            },
        ))
        .child(
            view()
                .optional_label(Some("Append paging tail".into()))
                .on_press(move || {
                    published.set(appended.clone());
                }),
        )
        .child(
            view()
                .optional_label(Some("Publish older page".into()))
                .on_press(move || {
                    published.set(prepended.clone());
                    cache_revision.set(2);
                }),
        )
}

#[test]
fn mounted_paging_survives_tail_append_while_measuring() {
    use nsh_core::element::Root;

    use crate::nsh::ui::shell::menu::tests::MenuHarness;
    let [original, appended, prepended] = paging_rows(rows::next_namespace());
    assert_eq!(original.len(), INITIAL_ROWS);
    assert_eq!(appended.len(), INITIAL_ROWS + 1);
    assert_eq!(prepended[OLDER_ROWS].id, original[0].id);
    assert_eq!(
        appended[..original.len()]
            .iter()
            .map(|row| row.id)
            .collect::<Vec<_>>(),
        original.iter().map(|row| row.id).collect::<Vec<_>>(),
        "appending a row must preserve the projected RowId prefix"
    );
    PAGING_REQUESTS.with(|requests| requests.set(0));
    let mut app = MenuHarness::new(&Root::new::<PagingReading>(|| ()), 900., 500.);
    assert_eq!(app.vertical_scrolls.len(), 1, "exactly one reading scroll");
    let scroll = *app.vertical_scrolls.iter().next().unwrap();
    assert!(app.core.component_event(
        scroll,
        nsh_core::EventKind::Scroll,
        &nsh_core::EventPayload::Scroll(point(px(0.), px(0.))),
    ));
    assert_eq!(PAGING_REQUESTS.with(Cell::get), 0);
    for _ in 0..2 {
        let event = WheelEvent::new(
            point(px(10.), px(10.)),
            point(px(10.), px(10.)),
            WheelDelta::Lines(point(0.0, -1.0)),
            Default::default(),
        );
        assert!(app.core.component_event(
            scroll,
            nsh_core::EventKind::Wheel,
            &nsh_core::EventPayload::Wheel(event),
        ));
    }
    app.core.run_component_tasks();
    assert_eq!(
        PAGING_REQUESTS.with(Cell::get),
        0,
        "the page request still awaits list measurement"
    );
    let append = app.labels["Append paging tail"];
    assert!(app.core.component_event(
        append,
        nsh_core::EventKind::Press,
        &nsh_core::EventPayload::None,
    ));
    app.settle();
    assert_eq!(
        PAGING_REQUESTS.with(Cell::get),
        1,
        "tail append dropped the pending page request"
    );

    let retained_text = format!("Synthetic reading {OLDER_ROWS}");
    let text_y = |app: &MenuHarness| {
        let mut positions = app.texts.iter().filter_map(|(&node, text)| {
            (text == &retained_text)
                .then(|| app.core.measure(node))
                .flatten()
                .map(|measurement| measurement.page.y.0)
        });
        let y = positions.next().expect("mounted text of the retained row");
        assert!(positions.next().is_none(), "retained row rendered twice");
        y
    };
    let before_y = text_y(&app);
    let viewport = app.core.measure(scroll).expect("reading viewport");
    assert!(before_y >= viewport.page.y.0);
    assert!(before_y < viewport.page.y.0 + viewport.frame.size.height.0);
    assert!(app.core.component_event(
        app.labels["Publish older page"],
        nsh_core::EventKind::Press,
        &nsh_core::EventPayload::None,
    ));
    app.settle();
    let drift = text_y(&app) - before_y;
    assert!(
        drift.abs() < 1.,
        "prepend moved the retained row by {drift}pt"
    );
    assert_eq!(
        PAGING_REQUESTS.with(Cell::get),
        1,
        "prepend must not page again"
    );
}

#[test]
fn unchanged_reading_cleanup_does_not_notify_disclosures() {
    let runtime = Runtime::default();
    let _entered = runtime.enter();
    let (owner, ()) = create_root(|| {
        let current = projected(rows::next_namespace()).remove(0);
        let inactive = projected(rows::next_namespace()).remove(0);
        let disclosures = signal(HashMap::from([(current.id, false), (inactive.id, true)]));
        let (dependent, count) = notifications(disclosures);
        let before = count.get();
        for _ in 0..1000 {
            retire_disclosures(
                disclosures,
                std::slice::from_ref(&current),
                current.id.namespace(),
                Some(current.id.namespace()),
            );
            dependent.get_untracked();
        }
        assert_eq!(
            count.get() - before,
            0,
            "unchanged cleanup propagated updates"
        );
        assert_eq!(disclosures.with_untracked(HashMap::len), 2);
    });
    owner.dispose();
}

#[test]
fn cleanup_retires_only_missing_current_and_replaced_namespace() {
    let runtime = Runtime::default();
    let _entered = runtime.enter();
    let (owner, ()) = create_root(|| {
        let namespace = rows::next_namespace();
        let mut current_rows = projected(namespace);
        assert_eq!(current_rows.len(), 2);
        let missing = current_rows.pop().unwrap();
        let current = current_rows.pop().unwrap();
        let replaced = projected(rows::next_namespace()).remove(0);
        let inactive = projected(rows::next_namespace()).remove(0);
        let disclosures = signal(HashMap::from([
            (current.id, false),
            (missing.id, true),
            (replaced.id, true),
            (inactive.id, false),
        ]));
        let (dependent, count) = notifications(disclosures);
        let before = count.get();
        retire_disclosures(
            disclosures,
            std::slice::from_ref(&current),
            namespace,
            Some(replaced.id.namespace()),
        );
        dependent.get_untracked();
        assert_eq!(count.get() - before, 1);
        disclosures.with_untracked(|states| {
            assert_eq!(states.len(), 2);
            assert_eq!(states.get(&current.id), Some(&false));
            assert_eq!(states.get(&inactive.id), Some(&false));
        });
    });
    owner.dispose();
}

#[test]
fn follow_intents_notify_only_on_first_insert_and_threshold_crossings() {
    let runtime = Runtime::default();
    let _entered = runtime.enter();
    let (owner, ()) = create_root(|| {
        let current = source("current");
        let inactive = source("inactive");
        let intents = signal(HashMap::from([(inactive.clone(), false)]));
        let (dependent, count) = notifications(intents);
        let before = count.get();
        // First explicit true remains recorded even though missing means follow.
        set_follow(intents, current.clone(), true);
        dependent.get_untracked();
        for _ in 0..1000 {
            set_follow(intents, current.clone(), true);
            dependent.get_untracked();
        }
        set_follow(intents, current.clone(), false);
        dependent.get_untracked();
        for _ in 0..1000 {
            set_follow(intents, current.clone(), false);
            dependent.get_untracked();
        }
        set_follow(intents, current.clone(), true);
        dependent.get_untracked();
        assert_eq!(count.get() - before, 3, "equal intents propagated updates");
        assert_eq!(
            intents.with_untracked(|states| states.get(&inactive).copied()),
            Some(false)
        );
    });
    owner.dispose();
}
