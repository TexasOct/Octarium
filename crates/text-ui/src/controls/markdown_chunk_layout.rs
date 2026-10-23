//! Layout-versioned chunk geometry for a windowed Markdown document.
//!
//! These tests cover three layers of the same contract. The pure
//! state-machine tests pin how a layout key retires measurements to estimates
//! and how a spacer stays out of the measurement set. The rendered tests drive
//! the real [`render_shared`] path in a headless window: they check that a
//! fixed-window width change re-measures only the chunks near the viewport,
//! that offscreen chunks keep a stale estimate, that the source is not reparsed
//! and its full bytes still copy, and that a chunk remounts when it re-enters
//! the viewport.
//!
//! The fixture deliberately produces several chunks so the windowed path is
//! active: a single-chunk document keeps the original one-`TextView` path and
//! is checked separately.

use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::component::Root;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AppContext as _, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, Styled as _, TestAppContext, VisualTestContext,
    Window, div, px, size,
};

use crate::markdown::chunk_layout::{ChunkLayout, LayoutKey, TextMetrics};
use crate::markdown::{
    ChunkGeometry, block_render_visits, chunk_geometry_for, document_state_replacements,
    fragment_builds_for, render_shared,
};

const MONO: &str = "Menlo";

struct SkillTraversalHost {
    document: crate::TextDocument,
    scroll: gpui_kit::ScrollHandle,
}

impl Render for SkillTraversalHost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        use gpui_kit::StatefulInteractiveElement as _;
        use gpui_kit::TestSupportExt as _;
        let mut tokens = crate::theme::MaterialTokens::current(cx);
        tokens.on_surface = tokens.on_surface_variant;
        div()
            .id("skill-traversal-viewport")
            .test_support()
            .w_full()
            .h_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .child(self.document.render_markdown(
                &tokens,
                MONO.into(),
                None,
                crate::theme::TypeToken {
                    size: px(12.),
                    line_height: px(20.),
                },
            ))
    }
}

#[gpui_kit::test]
fn expanded_skill_production_request_preserves_remaining_full_document_traversal(
    cx: &mut TestAppContext,
) {
    let body = include_str!("../../tests/fixtures/humanizer-skill.md");
    crate::init_themed_app(cx);
    let captured = Rc::new(RefCell::new(None));
    let capture = captured.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let host = cx.new(|_| SkillTraversalHost {
            document: crate::TextDocument::new("skill-traversal", body.into()),
            scroll: gpui_kit::ScrollHandle::new(),
        });
        *capture.borrow_mut() = Some(host.clone());
        Root::new(host, window, cx)
    });
    let host = captured.borrow_mut().take().unwrap();
    cx.simulate_resize(size(px(760.), px(420.)));
    let mut measurements = Vec::new();
    for repeats in [1, 3] {
        let source = body.repeat(repeats);
        host.update(cx, |host, cx| {
            host.document = crate::TextDocument::new("skill-traversal", source.clone().into());
            host.scroll
                .set_offset(gpui_kit::point(px(0.), px(-1_000_000.)));
            cx.notify();
        });
        draw(cx);
        host.update(cx, |host, cx| {
            host.scroll.set_offset(gpui_kit::point(px(0.), px(0.)));
            cx.notify();
        });
        draw(cx);
        let replacements = document_state_replacements();
        let visits = block_render_visits();
        for _ in 0..20 {
            let viewport = cx.update(|window, _| window.find("skill-traversal-viewport").bounds());
            cx.simulate_event(gpui_kit::ScrollWheelEvent {
                position: viewport.center(),
                delta: gpui_kit::ScrollDelta::Pixels(gpui_kit::point(px(0.), px(-24.))),
                ..Default::default()
            });
            cx.update(|window, cx| window.draw(cx).clear(cx));
        }
        assert_eq!(document_state_replacements(), replacements);
        let visited = block_render_visits() - visits;
        measurements.push(visited);
        eprintln!(
            "remaining Markdown traversal: complete_skill_repetitions={repeats} body_bytes={} wheel_events=20 custom_block_render_visits={visited}",
            source.len()
        );
    }
    assert!(
        measurements[1] < measurements[0] * 2,
        "windowed Markdown must render near-viewport chunks, not the complete document"
    );
}

fn metrics() -> TextMetrics {
    TextMetrics::theme(px(16.))
}

fn key(width: f32, mono: &str) -> LayoutKey {
    LayoutKey::for_render(px(width), &SharedString::from(mono), metrics())
}

/// A document with far more blocks than one chunk holds, so the windowed path
/// runs and most chunks start offscreen.
fn document() -> String {
    let paragraph =
        "Body text that reflows across the reading width. 中文段落内容会随着可用宽度改变行数。 ";
    let mut source = String::new();
    for index in 0..120 {
        source.push_str(&format!("# Section {index}\n\n"));
        source.push_str(paragraph);
        source.push_str("\n\n");
    }
    source
}

fn geometry(owner: &str) -> ChunkGeometry {
    chunk_geometry_for(owner).expect("the windowed Markdown path records chunk geometry")
}

struct Host {
    id: String,
    source: SharedString,
    width: f32,
    mono: SharedString,
    offset: f32,
    focus: FocusHandle,
}

impl Render for Host {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = crate::theme::MaterialTokens::current(cx);
        div()
            .id("chunk-host")
            .track_focus(&self.focus)
            .capture_action(|_: &gpui_kit::base::input::Copy, window, cx| {
                let selected = gpui_kit::base::TextSelection::selected_text(window, cx);
                cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(selected));
                cx.stop_propagation();
            })
            .w_full()
            .h_full()
            .overflow_hidden()
            .child(
                div()
                    .w(px(self.width))
                    .min_w_0()
                    .mt(px(-self.offset))
                    .child(render_shared(
                        self.id.clone(),
                        self.source.clone(),
                        &tokens,
                        self.mono.clone(),
                    )),
            )
    }
}

fn draw(cx: &mut VisualTestContext) {
    for _ in 0..6 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
}

fn setup<'a>(
    cx: &'a mut TestAppContext,
    id: &str,
    source: &str,
    width: f32,
) -> (Entity<Host>, &'a mut VisualTestContext) {
    crate::init_themed_app(cx);
    let captured = Rc::new(RefCell::new(None));
    let capture = captured.clone();
    let id = id.to_owned();
    let source = SharedString::from(source.to_owned());
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let host = cx.new(|cx| Host {
            id,
            source,
            width,
            mono: SharedString::from(MONO),
            offset: 0.,
            focus: cx.focus_handle(),
        });
        let focus = host.read(cx).focus.clone();
        focus.focus(window, cx);
        *capture.borrow_mut() = Some(host.clone());
        Root::new(host, window, cx)
    });
    let host = captured
        .borrow_mut()
        .take()
        .expect("stock Root mounts the host");
    cx.simulate_resize(size(px(760.), px(420.)));
    draw(cx);
    (host, cx)
}

fn resize(host: &Entity<Host>, width: f32, cx: &mut VisualTestContext) {
    host.update(cx, |host, cx| {
        host.width = width;
        cx.notify();
    });
    draw(cx);
}

fn offset(host: &Entity<Host>, offset: f32, cx: &mut VisualTestContext) {
    host.update(cx, |host, cx| {
        host.offset = offset;
        cx.notify();
    });
    draw(cx);
}

fn set_mono(host: &Entity<Host>, mono: &str, cx: &mut VisualTestContext) {
    host.update(cx, |host, cx| {
        host.mono = SharedString::from(mono);
        cx.notify();
    });
    draw(cx);
}

/// Clicks real prose, selects the whole document and copies through the
/// production selection path.
fn copy_all(owner: &str, cx: &mut VisualTestContext) -> String {
    let bounds = cx.update(|window, _| window.find(format!("{owner}-markdown-0")).bounds());
    cx.simulate_click(bounds.center(), gpui_kit::Modifiers::default());
    draw(cx);
    cx.simulate_keystrokes("cmd-a");
    draw(cx);
    cx.simulate_keystrokes("cmd-c");
    draw(cx);
    cx.update(|_, cx| {
        cx.read_from_clipboard()
            .and_then(|item| item.text())
            .unwrap_or_default()
    })
}

#[test]
fn layout_key_covers_width_typography_mono_and_rem_but_not_colour() {
    let base = key(400., MONO);
    assert_ne!(base, key(401., MONO), "content width is part of the key");
    assert_ne!(base, key(400., "Courier"), "mono family is part of the key");

    let mut bigger_body = metrics();
    bigger_body.body_size = px(15.);
    assert_ne!(
        base,
        LayoutKey::for_render(px(400.), &SharedString::from(MONO), bigger_body),
        "resolved typography is part of the key"
    );

    let mut bigger_rem = metrics();
    bigger_rem.rem_size = px(20.);
    assert_ne!(
        base,
        LayoutKey::for_render(px(400.), &SharedString::from(MONO), bigger_rem),
        "rem-relative block geometry is part of the key"
    );

    assert_eq!(
        base,
        key(400., MONO),
        "a colour-only theme step keeps the same key and reuses measurements"
    );
}

#[test]
fn adopting_a_new_key_retires_measurements_to_estimates() {
    let mut layout = ChunkLayout::new();
    layout.reset(2);
    let first = key(600., MONO);
    layout.observe(0, first, Some(px(120.)), true);
    layout.observe(1, first, Some(px(90.)), false);
    assert!(layout.is_current(0) && layout.is_current(1));

    let second = key(320., MONO);
    let outcome = layout.observe(0, second, Some(px(210.)), true);
    assert!(
        outcome.version_changed,
        "a new width advances the layout version"
    );
    assert_eq!(
        layout.height(1),
        Some(px(90.)),
        "the offscreen chunk keeps its height as an estimate"
    );
    assert!(
        !layout.is_current(1),
        "the old measurement is retired, not adopted as current"
    );
    assert!(
        !layout.needs_layout(1),
        "the offscreen chunk reserves its estimate instead of re-laying out"
    );
    assert!(
        layout.is_current(0),
        "the visible chunk measures under the new key"
    );
    assert_eq!(layout.height(0), Some(px(210.)));
}

#[test]
fn a_spacer_can_never_reenter_its_stale_height_as_a_measurement() {
    let mut layout = ChunkLayout::new();
    layout.reset(1);
    let first = key(600., MONO);
    layout.observe(0, first, Some(px(90.)), true);
    let second = key(320., MONO);
    layout.observe(0, second, Some(px(210.)), true);

    // Offscreen now: the spacer reports no measurement, so only visibility
    // changes and the measured height stays current.
    let spacer = layout.observe(0, second, None, false);
    assert!(!spacer.version_changed);
    assert_eq!(layout.height(0), Some(px(210.)));
    assert!(layout.is_current(0));

    // A new width while the wrapper holds only that spacer must not commit the
    // inherited height as a measurement for the new key.
    let third = key(300., MONO);
    let retired = layout.observe(0, third, None, false);
    assert!(retired.version_changed);
    assert!(
        !layout.is_current(0),
        "the inherited height is an estimate under the new key"
    );
    assert_eq!(
        layout.height(0),
        Some(px(210.)),
        "the estimate keeps the last measured height"
    );
}

#[test]
fn stable_frames_commit_nothing() {
    let mut layout = ChunkLayout::new();
    layout.reset(1);
    let only = key(600., MONO);
    let initial = layout.observe(0, only, Some(px(100.)), true);
    assert!(initial.version_changed && initial.value_changed);

    let repeat = layout.observe(0, only, Some(px(100.)), true);
    assert!(
        !repeat.version_changed && !repeat.value_changed,
        "a settled frame reports no geometry change, so it schedules no follow-up"
    );

    let grown = layout.observe(0, only, Some(px(140.)), true);
    assert!(!grown.version_changed && grown.value_changed);
}

#[gpui_kit::test]
fn fixed_window_width_change_remeasures_near_viewport_and_keeps_offscreen_estimates(
    cx: &mut TestAppContext,
) {
    let owner = "chunk-shrink";
    let source = document();
    let (host, cx) = setup(cx, owner, &source, 600.);
    let wide = geometry(owner);
    assert!(
        wide.heights.len() > 3,
        "fixture must produce several chunks"
    );
    assert_eq!(wide.key_width, Some(600.));
    assert!(
        wide.current.iter().all(|current| *current),
        "the first pass lays out every chunk once and measures it"
    );
    let last = wide.heights.len() - 1;
    let tail_wide = wide.heights[last].expect("offscreen chunk was measured once");
    let visible_index = wide.visible.iter().position(|visible| *visible).unwrap();

    let replacements = document_state_replacements();
    let fragments = fragment_builds_for(owner);

    // One frame at the new width: only the chunks near the viewport lay out
    // their blocks. If the offscreen chunks were re-laid-out, this would climb
    // toward a full document traversal.
    let visits = block_render_visits();
    host.update(cx, |host, cx| {
        host.width = 320.;
        cx.notify();
    });
    cx.update(|window, cx| window.render_frame(cx));
    let laid_out = block_render_visits() - visits;
    let full_traversal = wide.heights.len() * 8;
    assert!(
        laid_out > 0,
        "the near-viewport chunks still lay out their blocks"
    );
    assert!(
        laid_out < full_traversal,
        "a width change must not re-lay-out the whole document: {laid_out} of {full_traversal} blocks"
    );
    draw(cx);

    let narrow = geometry(owner);
    assert_eq!(
        narrow.key_width,
        Some(320.),
        "the key follows the content width"
    );
    assert_ne!(
        narrow.key_fingerprint, wide.key_fingerprint,
        "a width change advances the layout version"
    );
    assert_eq!(
        narrow.heights[last],
        Some(tail_wide),
        "the offscreen chunk keeps its old height as a stale estimate"
    );
    assert!(
        !narrow.current[last],
        "the offscreen estimate is not adopted as a new-width measurement"
    );
    assert!(
        narrow.current[visible_index],
        "a visible chunk is measured under the new key"
    );
    assert!(
        narrow.heights[visible_index].unwrap() > wide.heights[visible_index].unwrap(),
        "narrower text wraps taller"
    );
    assert_eq!(
        document_state_replacements(),
        replacements,
        "a width change must not replace or reparse the document source"
    );
    assert_eq!(
        fragment_builds_for(owner),
        fragments,
        "a width change reuses the parsed fragment cache"
    );
}

#[gpui_kit::test]
fn history_scroll_remeasures_into_the_same_layout_version(cx: &mut TestAppContext) {
    let owner = "chunk-history";
    let source = document();
    let (host, cx) = setup(cx, owner, &source, 600.);
    let wide = geometry(owner);
    let last = wide.heights.len() - 1;
    let tail_wide = wide.heights[last].expect("the tail was measured once at the wide width");

    // A width change retires the offscreen tail to an estimate.
    resize(&host, 320., cx);
    let retired = geometry(owner);
    assert!(
        !retired.current[last],
        "the offscreen tail is a stale estimate"
    );
    let metrics = metrics();
    let gap = metrics.paragraph_gap_rems * f32::from(metrics.rem_size);
    let total: f32 = retired.heights.iter().flatten().copied().sum::<f32>() + (last as f32) * gap;

    let replacements = document_state_replacements();
    let fragments = fragment_builds_for(owner);
    offset(&host, (total - 160.).max(0.), cx);

    let tail = geometry(owner);
    assert!(
        tail.visible[last],
        "the tail chunk is now inside the viewport plus overscan"
    );
    assert!(
        tail.current[last],
        "scrolling re-measures the retired tail instead of trusting the estimate"
    );
    assert!(
        tail.heights[last].unwrap() > tail_wide,
        "the tail is taller at the narrower width"
    );
    assert_eq!(
        tail.key_fingerprint, retired.key_fingerprint,
        "scrolling never advances the layout version"
    );
    assert_eq!(
        document_state_replacements(),
        replacements,
        "scrolling must not reparse the source"
    );
    assert_eq!(
        fragment_builds_for(owner),
        fragments,
        "scrolling reuses the parsed fragment cache"
    );
}

#[gpui_kit::test]
fn restoring_the_width_returns_to_the_first_layout_version(cx: &mut TestAppContext) {
    let owner = "chunk-restore";
    let source = document();
    let (host, cx) = setup(cx, owner, &source, 600.);
    let wide = geometry(owner);

    resize(&host, 320., cx);
    let narrow = geometry(owner);
    assert_ne!(narrow.key_fingerprint, wide.key_fingerprint);

    resize(&host, 600., cx);
    let restored = geometry(owner);
    assert_eq!(
        restored.key_fingerprint, wide.key_fingerprint,
        "the restored width rebuilds the original layout version"
    );
    assert_eq!(
        restored.heights, wide.heights,
        "the measured geometry returns to its original values"
    );
}

#[gpui_kit::test]
fn mono_change_advances_the_version_without_reparsing(cx: &mut TestAppContext) {
    let owner = "chunk-mono";
    let source = document();
    let (host, cx) = setup(cx, owner, &source, 600.);
    let before = geometry(owner);
    let replacements = document_state_replacements();
    let fragments = fragment_builds_for(owner);

    set_mono(&host, "Courier New", cx);
    let after = geometry(owner);
    assert_ne!(
        after.key_fingerprint, before.key_fingerprint,
        "a mono family change advances the layout version"
    );
    assert_eq!(
        after.key_width, before.key_width,
        "the width itself is unchanged"
    );
    assert_eq!(
        document_state_replacements(),
        replacements,
        "a font change must not reparse the source"
    );
    assert_eq!(
        fragment_builds_for(owner),
        fragments,
        "a font change reuses the parsed fragment cache"
    );
}

#[gpui_kit::test]
fn full_source_copy_survives_a_width_change(cx: &mut TestAppContext) {
    let owner = "chunk-copy";
    let source = document();
    let (host, cx) = setup(cx, owner, &source, 600.);
    assert_eq!(
        copy_all(owner, cx),
        source,
        "full source copies at the wide width"
    );

    resize(&host, 320., cx);
    assert_eq!(
        copy_all(owner, cx),
        source,
        "full source still copies after the width change"
    );
}

#[gpui_kit::test]
fn a_single_chunk_document_keeps_the_original_path(cx: &mut TestAppContext) {
    let owner = "chunk-single";
    let source = "# Only heading\n\nA single short paragraph.\n";
    let (_host, cx) = setup(cx, owner, source, 600.);
    assert!(
        chunk_geometry_for(owner).is_none(),
        "a one-chunk document never enters the windowed geometry path"
    );
    assert_eq!(
        copy_all(owner, cx),
        source,
        "the one-chunk path still copies source"
    );
}

#[test]
fn heading_and_small_code_metrics_invalidate_every_layout_input() {
    let base = metrics();
    let key_for = |metrics| LayoutKey::for_render(px(400.), &SharedString::from(MONO), metrics);
    for level in 0..6 {
        let mut changed = base;
        changed.heading_sizes[level] += px(1.);
        assert_ne!(key_for(base), key_for(changed));
        changed = base;
        changed.heading_line_heights[level] += px(1.);
        assert_ne!(key_for(base), key_for(changed));
    }
    let small = TextMetrics::for_body(
        px(16.),
        crate::theme::TypeToken {
            size: px(10.),
            line_height: px(17.),
        },
    );
    assert_eq!(small.code_size, px(10.));
    assert_eq!(small.code_line_height, px(17.));
    for mutate in [0, 1] {
        let mut changed = small;
        if mutate == 0 {
            changed.code_size += px(1.);
        } else {
            changed.code_line_height += px(1.);
        }
        assert_ne!(key_for(small), key_for(changed));
    }
    assert_ne!(key_for(base), key_for(small));
}
