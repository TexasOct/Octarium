//! Focused tests for SessionPanel vertical composition and actual-pane geometry.
//!
//! The foundation tests resize the *window* and read the half-width panes that
//! follow. This module keeps the window fixed and changes the panel's own
//! allocated pane instead, so it pins the two behaviours the panel owns:
//!
//! * the retained transcript composition keys off the panel's actual bounds, not the window
//!   viewport, and a geometry-only change re-composes without reshaping or reparsing the source;
//!   and
//! * header, notices, widgets and composer stay in one vertical stack, so a growing notice or
//!   composer shrinks the stream instead of pushing the composer controls out of the pane.
//!
//! They mount the production panel inside the stock `Root` and drive it through
//! real window frames; they do not open a native window.

use std::{cell::RefCell, rc::Rc};

use gpui_kit::{
    AppContext as _, Bounds, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, Render, ScrollDelta, Size, Styled as _, TestAppContext,
    TestSupportExt as _, VisualTestContext, Window, component::StyledExt as _, div, point,
    prelude::FluentBuilder as _, px, size, test::TestWindowExt as _,
};

use super::{SessionPanel, SessionResource, activate, message, paint, seed, summary};
use crate::resource::fixture::PresentationSource;

/// A pane whose allocated size the test sets directly, so the window can stay
/// fixed while the panel's actual bounds change.
struct PaneHarness {
    resource: Entity<SessionResource>,
    panel: Option<Entity<SessionPanel>>,
    pane: Size<Pixels>,
}

impl Render for PaneHarness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().h_flex().child(
            div()
                .id("vertical-pane")
                .test_support()
                .w(self.pane.width)
                .h(self.pane.height)
                .when_some(self.panel.clone(), |pane, panel| pane.child(panel)),
        )
    }
}

#[allow(clippy::type_complexity)]
fn setup(
    cx: &mut TestAppContext,
    pane: Size<Pixels>,
    rows: usize,
) -> (
    Entity<PaneHarness>,
    PresentationSource,
    Entity<SessionResource>,
    Entity<SessionPanel>,
    &mut VisualTestContext,
) {
    cx.update(gpui_kit::init);
    let created = Rc::new(RefCell::new(None));
    let captured = created.clone();
    let (_, cx) = cx.add_window_view(|window, cx| {
        let harness = cx.new(|cx| PaneHarness {
            resource: cx.new(|_| SessionResource::new(summary("Vertical session"))),
            panel: None,
            pane,
        });
        *captured.borrow_mut() = Some(harness.clone());
        gpui_kit::component::Root::new(harness, window, cx)
    });
    let root = created
        .borrow_mut()
        .take()
        .expect("native Root creates the pane harness");
    let resource = root.read_with(cx, |harness, _| harness.resource.clone());
    let presentation_source = seed(&resource, rows, cx);
    let panel = cx.update(|window, cx| {
        root.update(cx, |harness, cx| {
            let session_id = harness.resource.read(cx).session_id().clone();
            let panel =
                cx.new(|cx| SessionPanel::new(session_id, harness.resource.clone(), window, cx));
            harness.panel = Some(panel.clone());
            cx.notify();
            panel
        })
    });
    cx.run_until_parked();
    (root, presentation_source, resource, panel, cx)
}

fn set_pane(root: &Entity<PaneHarness>, width: f32, height: f32, cx: &mut VisualTestContext) {
    root.update(cx, |harness, cx| {
        harness.pane = size(px(width), px(height));
        cx.notify();
    });
}

/// Paints frames and delivers scheduled next-frame work so the retained
/// composition consumes the latest pane measurement.
fn settle(panel: &Entity<SessionPanel>, cx: &mut VisualTestContext) {
    for _ in 0..4 {
        paint(panel, cx);
        cx.update(|window, cx| {
            window.simulate_next_frame(cx);
        });
    }
    paint(panel, cx);
}

fn stream_viewport(panel: &Entity<SessionPanel>, cx: &mut VisualTestContext) -> Bounds<Pixels> {
    panel.read_with(cx, |panel, cx| {
        panel.transcript.scroller.read(cx).viewport_bounds()
    })
}

#[gpui_kit::test]
fn pane_resize_recomposes_the_stream_while_the_window_stays_fixed(cx: &mut TestAppContext) {
    let (root, _presentation_source, _resource, panel, cx) =
        setup(cx, size(px(1180.), px(720.)), 60);
    activate(&panel, true, cx);
    settle(&panel, cx);

    let window_before = cx.update(|window, _| window.viewport_size());
    let wide = stream_viewport(&panel, cx);
    assert!(wide.size.width > px(0.));
    let compositions_before = panel.read_with(cx, |panel, _| panel.transcript.layout_renders.get());

    set_pane(&root, 600., 720., cx);
    settle(&panel, cx);

    let window_after = cx.update(|window, _| window.viewport_size());
    assert_eq!(
        window_before, window_after,
        "the window viewport must stay fixed while the pane resizes"
    );
    assert!(
        panel.read_with(cx, |panel, _| panel.transcript.layout_renders.get()) - compositions_before
            >= 1,
        "the pane measurement must reach the retained composition"
    );

    let narrow = stream_viewport(&panel, cx);
    assert!(
        narrow.size.width < wide.size.width - px(200.),
        "the stream viewport must follow the pane: {:?} -> {:?}",
        wide.size.width,
        narrow.size.width
    );

    cx.update(|window, _| {
        let pane = window.find("vertical-pane").bounds();
        assert_eq!(
            pane.size.width,
            px(600.),
            "the pane keeps its allocated width"
        );
        let composer = window.find("session-composer-column").bounds();
        assert!(composer.left() >= pane.left() - px(0.5));
        assert!(composer.right() <= pane.right() + px(0.5));
    });
}

#[gpui_kit::test]
fn short_pane_notice_shrinks_the_stream_and_keeps_the_composer_inside(cx: &mut TestAppContext) {
    let (_root, _presentation_source, _resource, panel, cx) =
        setup(cx, size(px(760.), px(360.)), 20);
    activate(&panel, true, cx);
    settle(&panel, cx);

    let before = stream_viewport(&panel, cx).size.height;
    assert!(before > px(0.));

    // No submit sink is installed, so a real submit is refused and surfaces the
    // panel's own warning notice instead of dropping the draft.
    panel.update_in(cx, |panel, window, cx| {
        panel.set_composer_value("a command the shell cannot accept yet".into(), window, cx);
        panel.submit_draft(window, cx);
    });
    settle(&panel, cx);

    let after = stream_viewport(&panel, cx).size.height;
    assert!(
        after < before,
        "the notice must reduce the stream viewport: {before:?} -> {after:?}"
    );

    cx.update(|window, _| {
        let pane = window.find("vertical-pane").bounds();
        let composer = window.find("session-composer-column").bounds();
        assert!(composer.size.height > px(0.));
        assert!(composer.top() >= pane.top());
        assert!(
            composer.bottom() <= pane.bottom() + px(0.5),
            "composer bottom {:?} must stay inside pane bottom {:?}",
            composer.bottom(),
            pane.bottom()
        );
    });
}

#[gpui_kit::test]
fn composer_growth_in_a_short_pane_shrinks_the_stream(cx: &mut TestAppContext) {
    let (root, _presentation_source, _resource, panel, cx) =
        setup(cx, size(px(1180.), px(420.)), 20);
    activate(&panel, true, cx);
    set_pane(&root, 220., 420., cx);
    settle(&panel, cx);

    let initial_composer =
        cx.update(|window, _| window.find("session-composer-column").bounds().size.height);
    let initial_stream = stream_viewport(&panel, cx).size.height;

    // The compact icon toolbar need not wrap. Grow the actual retained editor
    // while keeping the same short pane; the stream must absorb that growth.
    panel.update_in(cx, |panel, window, cx| {
        panel.set_composer_value("A retained multiline draft\n".repeat(12), window, cx);
    });
    settle(&panel, cx);

    let grown_composer =
        cx.update(|window, _| window.find("session-composer-column").bounds().size.height);
    let grown_stream = stream_viewport(&panel, cx).size.height;

    assert!(
        grown_composer > initial_composer,
        "the editor must actually grow: {initial_composer:?} -> {grown_composer:?}"
    );
    assert!(
        grown_stream < initial_stream,
        "composer growth must shrink the stream: {initial_stream:?} -> {grown_stream:?}"
    );

    cx.update(|window, _| {
        let pane = window.find("vertical-pane").bounds();
        let composer = window.find("session-composer-column").bounds();
        assert!(composer.top() >= pane.top());
        assert!(
            composer.bottom() <= pane.bottom() + px(0.5),
            "composer bottom {:?} must stay inside pane bottom {:?}",
            composer.bottom(),
            pane.bottom()
        );
    });
}

#[gpui_kit::test]
fn geometry_only_change_does_not_reparse_or_reconcile_the_projection(cx: &mut TestAppContext) {
    let (root, mut presentation_source, resource, panel, cx) =
        setup(cx, size(px(1000.), px(700.)), 0);
    activate(&panel, true, cx);
    presentation_source
        .resource
        .conversation_mut()
        .timeline
        .push(message(
            "## Heading\n\nbody **bold** and `code` kept intact\n",
        ));
    presentation_source.publish(&resource, cx);
    cx.run_until_parked();
    settle(&panel, cx);

    let metrics = resource.read_with(cx, |resource, _| resource.performance());
    let updates = metrics.scroller_updates.get();
    let prepared = |cx: &VisualTestContext| {
        panel.read_with(cx, |panel, _| {
            let projection = panel.transcript.presentation.borrow();
            let super::super::presentation::DisplayBody::Prose { blocks, .. } =
                &projection.rows[0].body
            else {
                panic!("prose")
            };
            blocks[0]
                .document
                .prepared()
                .expect("actual prose renderer prepared its document")
        })
    };
    let document = prepared(cx);
    let rows: Vec<u64> = panel.read_with(cx, |panel, _| {
        panel
            .transcript
            .presentation
            .borrow()
            .rows
            .iter()
            .map(|row| row.key.0)
            .collect()
    });
    let compositions = panel.read_with(cx, |panel, _| panel.transcript.layout_renders.get());

    set_pane(&root, 660., 700., cx);
    settle(&panel, cx);

    let rows_after: Vec<u64> = panel.read_with(cx, |panel, _| {
        panel
            .transcript
            .presentation
            .borrow()
            .rows
            .iter()
            .map(|row| row.key.0)
            .collect()
    });
    assert_eq!(
        rows, rows_after,
        "a geometry-only change must not reshape the projection"
    );
    assert_eq!(
        metrics.scroller_updates.get() - updates,
        0,
        "a geometry-only change must not reconcile transcript rows"
    );
    // Text's private layout controls pin no reparse; the mounted consumer
    // retains the exact request while its actual pane geometry changes.
    let after = prepared(cx);
    assert!(document.same_document(&after));
    assert_eq!(document.key(), after.key());
    assert_eq!(document.source(), after.source());
    assert!(
        panel.read_with(cx, |panel, _| panel.transcript.layout_renders.get()) - compositions >= 1,
        "the pane change must reach the retained composition"
    );
}

#[gpui_kit::test]
fn stable_wheel_frames_reuse_the_retained_composition(cx: &mut TestAppContext) {
    let (_root, _presentation_source, resource, panel, cx) =
        setup(cx, size(px(900.), px(600.)), 300);
    activate(&panel, true, cx);
    settle(&panel, cx);

    let metrics = resource.read_with(cx, |resource, _| resource.performance());
    let updates = metrics.scroller_updates.get();
    let compositions = panel.read_with(cx, |panel, _| panel.transcript.layout_renders.get());
    let viewport = stream_viewport(&panel, cx);

    for _ in 0..24 {
        cx.simulate_event(gpui_kit::ScrollWheelEvent {
            position: viewport.center(),
            delta: ScrollDelta::Pixels(point(px(0.), px(40.))),
            ..Default::default()
        });
        paint(&panel, cx);
    }

    assert_eq!(
        panel.read_with(cx, |panel, _| panel.transcript.layout_renders.get()) - compositions,
        0,
        "stable geometry must reuse the retained transcript composition on wheel frames"
    );
    assert_eq!(
        metrics.scroller_updates.get() - updates,
        0,
        "ordinary wheel motion must not reconcile transcript rows"
    );
}
