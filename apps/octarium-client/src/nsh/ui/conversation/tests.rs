use std::{cell::Cell, rc::Rc};

use octarium_api::{BackendId, SessionKey, WorkspaceKey};
use octarium_domain::{SessionId, session::message::MessageRole, workspace::WorkspaceId};
use octarium_ui_message::{
    groups::ActivityGroups,
    input::{TranscriptRead, TranscriptRevision},
    locale::SessionLocale,
    presentation::Presentation,
    rows::{self, TranscriptRow},
    view::transcript::{ReadingSource, transcript},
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
                vec![ContentBlock::Text(format!("Synthetic reading {index}"))],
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

#[component]
fn ColdReading() -> impl IntoElement {
    use crate::nsh::{
        ui::shell::layout::Layout,
        window::{
            ViewState,
            pane::projection::Pane,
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
    let host = fixture_session(&state, octarium_ui_surface::dock::tiling::LeafId(0));
    state.model.update(|model| {
        model.sessions[0].transcript = std::sync::Arc::new(projected(rows::next_namespace()));
        model.status = crate::nsh::window::model::Status::Observing;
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

#[component]
fn WaitingForDetail() -> impl IntoElement {
    waiting_fixture(false)
}

#[component]
fn WaitingWithCachedDetail() -> impl IntoElement {
    waiting_fixture(true)
}

fn waiting_fixture(cached: bool) -> impl IntoElement {
    use crate::{
        nsh::window::{
            model::Status,
            pane::projection::Pane,
            session::hosts::tests::{Mailbox, fixture_session},
        },
        runtime::{files::create::tests::Harness, session::history::HistoryView},
    };
    let mut state = ViewState::fixture_unavailable();
    state.port = Some(Rc::new(Mailbox::default()));
    let copy = signal_with(
        Rc::new(std::cell::RefCell::new(octarium_i18n::I18n::new(
            octarium_domain::settings::locale::SupportedLocale::EnUs,
        ))),
        SignalEquals::Never,
    );
    state.attach_copy(copy.read_only());
    let host = fixture_session(&state, octarium_ui_surface::dock::tiling::LeafId(0));
    let key = host.id.key.clone();
    // Only the fixture publishes detail; no worker may race the baseline button.
    let (connection, _) = Harness::new().detach();
    state.model.update(|model| {
        model.status = Status::Observing;
        if cached {
            let service = model.service.clone().unwrap();
            let since = connection.set_fixture_visible(model.request, &service, &key);
            model.viewport_previews.insert(
                key.clone(),
                crate::runtime::viewport_cache::fixture_preview(key.clone(), service, since),
            );
        }
    });
    state.connection = Some(Rc::new(connection));
    let model = state.model;
    let layout = Layout::new(&state, &Pane::new(&state));
    view()
        .flex_col()
        .w_full()
        .h_full()
        .child(
            view()
                .optional_label(Some("Publish detail baseline".into()))
                .on_press(move || {
                    model.update(|model| {
                        model.history.insert(
                            key.clone(),
                            HistoryView {
                                status: crate::HistoryStatus {
                                    load: crate::HistoryLoad::NotLoaded,
                                    stale: false,
                                    pages: 0,
                                    has_older: false,
                                    cached_bytes: 0,
                                    cache_revision: 0,
                                    reader_revision: 1,
                                },
                                join: octarium_ui_message::transcripts::HistoryJoin::NoBoundary,
                                has_earlier: false,
                                restore_failure: None,
                                navigation: Default::default(),
                            },
                        );
                    });
                }),
        )
        .child(conversation(
            state,
            layout,
            computed(|| true),
            Some(host),
            computed(|| None),
            copy.read_only(),
        ))
}

#[test]
fn empty_detail_first_frame_keeps_the_composer_in_place() {
    use nsh_core::element::Root;

    use crate::nsh::ui::shell::menu::tests::MenuHarness;

    let mut app = MenuHarness::new(&Root::new::<WaitingForDetail>(|| ()), 1180., 780.);
    let editors = app.components.clone();
    assert_eq!(editors.len(), 1, "expected the retained composer");
    let editor = *editors.keys().next().unwrap();
    let editor_y = |app: &MenuHarness| app.core.measure(editor).unwrap().page.y.0;
    let before = editor_y(&app);
    assert!(app.texts.values().any(|text| text == "Loading messages…"));
    assert!(!app.texts.values().any(|text| text == "No conversation yet"));
    let scrolls = app.vertical_scrolls.clone();
    app.press("Publish detail baseline");
    assert!(!app.texts.values().any(|text| text == "Loading messages…"));
    assert!(app.texts.values().any(|text| text == "No conversation yet"));
    assert_eq!(app.components, editors, "first detail replaced the editor");
    assert_eq!(app.vertical_scrolls.difference(&scrolls).count(), 1);
    assert!(
        before > 390.,
        "composer must remain near the bottom before detail: {before}pt"
    );
    let drift = editor_y(&app) - before;
    assert!(
        drift.abs() < 1.,
        "first detail moved the composer by {drift}pt"
    );
}

#[test]
fn verified_preview_occupies_the_body_until_live_detail_without_moving_composer() {
    use nsh_core::element::Root;

    use crate::nsh::ui::shell::menu::tests::MenuHarness;

    let mut app = MenuHarness::new(&Root::new::<WaitingWithCachedDetail>(|| ()), 1180., 780.);
    let editors = app.components.clone();
    let editor = *editors.keys().next().unwrap();
    let y = |app: &MenuHarness| app.core.measure(editor).unwrap().page.y.0;
    let before = y(&app);
    let reading_scrolls = |app: &MenuHarness| {
        app.vertical_scrolls
            .iter()
            .filter(|&&id| {
                app.core
                    .measure(id)
                    .is_some_and(|bounds| bounds.frame.size.height.0 > 300.0)
            })
            .count()
    };
    assert_eq!(reading_scrolls(&app), 1);
    assert!(
        app.texts
            .values()
            .any(|text| text == "Verified cached prose")
    );
    assert!(
        !app.texts
            .values()
            .any(|text| text == "Loading messages…" || text == "No conversation yet")
    );
    app.press("Publish detail baseline");
    assert!(
        !app.texts
            .values()
            .any(|text| text == "Verified cached prose")
    );
    assert!(app.texts.values().any(|text| text == "No conversation yet"));
    assert_eq!(reading_scrolls(&app), 1);
    assert_eq!(app.components, editors);
    assert!((y(&app) - before).abs() < 1.0);
}

#[component]
fn LiveAfterPreview() -> impl IntoElement {
    use octarium_ui_message::navigation::{NavigationView, ViewportAnchor};

    let namespace = rows::next_namespace();
    let rows = projected_with_roles(namespace, std::iter::repeat_n(MessageRole::User, 24));
    let source = (source("handoff").0, None, Some(namespace));
    let row = rows[6].id;
    let transcript_source = source.clone();
    let copy = signal_with(
        Rc::new(std::cell::RefCell::new(octarium_i18n::I18n::new(
            Default::default(),
        ))),
        SignalEquals::Never,
    );
    view()
        .w_full()
        .h_full()
        .flex_col()
        .child(transcript_with_handoff(
            source,
            TranscriptContext {
                source: computed(move || Some(transcript_source.clone())),
                rows: computed(move || rows.clone()),
                reading: ReadingState::new(element_ref()),
                active: None,
                paging: None,
                message_navigation: Some(MessageNavigation::new(
                    computed(|| Some(NavigationView::default())),
                    computed(|| None),
                    |_| {},
                )),
                inset: computed(|| 0.0),
                copy: copy.read_only(),
                probe: None,
            },
            Some(ViewportAnchor { row, intra: 0.0 }),
            history_feedback,
        ))
}

#[test]
fn mounted_live_handoff_restores_a_middle_row_instead_of_following_the_tail() {
    use nsh_core::element::Root;

    use crate::nsh::ui::shell::menu::tests::MenuHarness;

    let app = MenuHarness::new(&Root::new::<LiveAfterPreview>(|| ()), 900., 500.);
    let scroll = *app.vertical_scrolls.iter().next().expect("live scroll");
    let viewport = app.core.measure(scroll).unwrap();
    let y = app
        .texts
        .iter()
        .find_map(|(&id, text)| {
            (text == "Synthetic reading 6")
                .then(|| app.core.measure(id))
                .flatten()
        })
        .expect("anchor should be mounted in the restored window")
        .page
        .y
        .0;
    assert!(
        y >= viewport.page.y.0 && y < viewport.page.y.0 + 80.,
        "anchor at {y}, viewport starts at {}",
        viewport.page.y.0
    );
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
    paging_fixture(false, false)
}

#[component]
fn ShortPagingReading() -> impl IntoElement {
    paging_fixture(true, false)
}

#[component]
fn FollowingReading() -> impl IntoElement {
    paging_fixture(false, true)
}

fn paging_fixture(short: bool, following: bool) -> impl IntoElement {
    let captured = source("paging");
    let transcript_source = captured.clone();
    let [original, appended, prepended] = paging_rows(rows::next_namespace());
    let published = signal(if short {
        original[..1].to_vec()
    } else {
        original
    });
    let cache_revision = signal(1);
    let reading = ReadingState::new(element_ref());
    reading.set_follow(captured.clone(), following);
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
        .child(transcript(
            captured.clone(),
            TranscriptContext {
                active: None,
                source: computed(move || Some(transcript_source.clone())),
                rows: computed(move || published.get()),
                reading,
                paging: Some(HistoryPaging {
                    status: computed(move || {
                        let revision = cache_revision.get();
                        Some(HistoryReadStatus {
                            load: HistoryLoad::Idle,
                            stale: false,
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
                probe: None,
            },
            history_feedback,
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
                    published.set(if short {
                        prepended[OLDER_ROWS - 1..OLDER_ROWS + 1].to_vec()
                    } else {
                        prepended.clone()
                    });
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
fn prefetch_arriving_after_reader_reaches_hard_top_keeps_first_row() {
    use nsh_core::{EventKind, EventPayload, element::Root};

    use crate::nsh::ui::shell::menu::tests::MenuHarness;
    PAGING_REQUESTS.with(|v| v.set(0));
    let mut app = MenuHarness::new(&Root::new::<PagingReading>(|| ()), 900., 500.);
    let scroll = *app.vertical_scrolls.iter().next().unwrap();
    let go = |app: &mut MenuHarness, y| {
        let point = point(px(0.), px(y));
        app.scroll_offsets.insert(scroll, point);
        app.core.set_scroll_offset(scroll, point, 0);
        assert!(
            app.core
                .component_event(scroll, EventKind::Scroll, &EventPayload::Scroll(point))
        );
        app.settle();
    };
    go(&mut app, 0.);
    go(&mut app, 300.);
    go(&mut app, 15.);
    let wheel = WheelEvent::new(
        point(px(10.), px(10.)),
        point(px(10.), px(10.)),
        WheelDelta::Lines(point(0., -1.)),
        Default::default(),
    );
    assert!(
        app.core
            .component_event(scroll, EventKind::Wheel, &EventPayload::Wheel(wheel))
    );
    app.settle();
    assert_eq!(
        PAGING_REQUESTS.with(Cell::get),
        1,
        "must prefetch before reaching zero"
    );
    go(&mut app, 0.);
    let label = format!("Synthetic reading {OLDER_ROWS}");
    let anchor_y = |app: &MenuHarness| {
        app.texts
            .iter()
            .find_map(|(node, value)| {
                (value == &label)
                    .then(|| app.core.measure(*node))
                    .flatten()
                    .map(|m| m.page.y.0)
            })
            .expect("first old row is mounted")
    };
    let before = anchor_y(&app);
    assert!(app.core.component_event(
        app.labels["Publish older page"],
        EventKind::Press,
        &EventPayload::None
    ));
    app.settle();
    let drift = anchor_y(&app) - before;
    assert!(drift.abs() <= 1., "hard-top anchor drifted by {drift}pt");
    assert_eq!(PAGING_REQUESTS.with(Cell::get), 1);
}

#[test]
fn short_transcript_loads_once_per_upward_wheel_burst() {
    use nsh_core::element::Root;

    use crate::nsh::ui::shell::menu::tests::MenuHarness;
    PAGING_REQUESTS.with(|requests| requests.set(0));
    let mut app = MenuHarness::new(&Root::new::<ShortPagingReading>(|| ()), 900., 700.);
    let scroll = *app.vertical_scrolls.iter().next().unwrap();
    assert!(app.core.component_event(
        scroll,
        nsh_core::EventKind::Scroll,
        &nsh_core::EventPayload::Scroll(point(px(0.), px(0.))),
    ));
    let wheel = |app: &mut MenuHarness| {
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
        app.settle();
    };
    wheel(&mut app);
    assert_eq!(PAGING_REQUESTS.with(Cell::get), 1);
    assert!(app.core.component_event(
        app.labels["Publish older page"],
        nsh_core::EventKind::Press,
        &nsh_core::EventPayload::None,
    ));
    app.settle();
    wheel(&mut app);
    assert_eq!(
        PAGING_REQUESTS.with(Cell::get),
        1,
        "same burst drained another page"
    );

    std::thread::sleep(std::time::Duration::from_millis(300));
    wheel(&mut app);
    assert_eq!(
        PAGING_REQUESTS.with(Cell::get),
        2,
        "a fresh upward gesture must work at offset zero"
    );
}

#[test]
fn tail_follow_survives_resize_and_append_but_not_reading_upward() {
    use nsh_core::{EventKind, EventPayload, element::Root};

    use crate::nsh::ui::shell::menu::tests::MenuHarness;
    let mut app = MenuHarness::new(&Root::new::<FollowingReading>(|| ()), 900., 500.);
    let scroll = *app.vertical_scrolls.iter().next().unwrap();
    let offset = |app: &MenuHarness| app.scroll_offsets.get(&scroll).map_or(0., |p| p.y.0);
    let end = |app: &MenuHarness| {
        let (_, content, viewport, _) = app.core.scroll_listener(scroll).unwrap();
        (content.height.0 - viewport.height.0).max(0.0)
    };
    let user_scroll = |app: &mut MenuHarness, y| {
        let point = point(px(0.), px(y));
        app.scroll_offsets.insert(scroll, point);
        app.core.set_scroll_offset(scroll, point, 0);
        assert!(
            app.core
                .component_event(scroll, EventKind::Scroll, &EventPayload::Scroll(point))
        );
    };
    let append = |app: &mut MenuHarness| {
        assert!(app.core.component_event(
            app.labels["Append paging tail"],
            EventKind::Press,
            &EventPayload::None
        ));
        app.settle();
    };

    assert!(end(&app) > 400.);
    assert!((end(&app) - offset(&app)).abs() < 1.);
    app.core
        .set_viewport(nsh_core::Size::new(px(900.), px(700.)));
    app.settle();
    let before_append = end(&app);
    user_scroll(&mut app, before_append);
    append(&mut app);
    assert!(end(&app) > before_append);
    assert!((end(&app) - offset(&app)).abs() < 1.);

    let away = end(&app) - 180.;
    let wheel = WheelEvent::new(
        point(px(10.), px(10.)),
        point(px(10.), px(10.)),
        WheelDelta::Lines(point(0., -1.)),
        Default::default(),
    );
    assert!(
        app.core
            .component_event(scroll, EventKind::Wheel, &EventPayload::Wheel(wheel))
    );
    user_scroll(&mut app, away);
    assert!(app.core.component_event(
        app.labels["Publish older page"],
        EventKind::Press,
        &EventPayload::None
    ));
    app.settle();
    assert!(
        end(&app) - offset(&app) > 100.,
        "new layout pulled a history reader to the tail"
    );
}
