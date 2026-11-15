use std::{cell::Cell, rc::Rc};

use nsh_core::element::reactive::{Runtime, create_root};
use octarium_api::{BackendId, SessionKey, WorkspaceKey};
use octarium_domain::{SessionId, workspace::WorkspaceId};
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
    use octarium_domain::{
        ConversationState, TimelineItem,
        session::message::{ContentBlock, MessageRole, NormalizedMessage},
    };
    let mut state = ConversationState::default();
    for role in [MessageRole::User, MessageRole::Assistant] {
        state
            .timeline
            .push(TimelineItem::HistoryMessage(NormalizedMessage::new(
                role,
                vec![ContentBlock::Text("synthetic reading".into())],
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
