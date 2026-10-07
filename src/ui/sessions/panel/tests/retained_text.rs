//! Work-count and lifecycle evidence for the retained `SelectableText` leaf.
//! A settled body must reuse its retained layout across ordinary redraws; a
//! real source/style change rebuilds it exactly once; width changes reuse the
//! internal wrap guard; unmounting releases the keyed state.
use gpui_kit::base::TextSelection;
use gpui_kit::component::StyledExt as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, SharedString, Styled as _, TestAppContext, TestSupportExt as _, VisualTestContext,
    Window, div, px,
};
use std::{cell::RefCell, rc::Rc};

struct Host {
    source: SharedString,
    width: f32,
    key: String,
    mono: bool,
    /// When true, a fresh key is used every frame so the leaf cannot be reused.
    fresh_key: bool,
    frame: usize,
    rem: Option<gpui_kit::Pixels>,
}

impl Render for Host {
    fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(rem) = self.rem {
            window.set_rem_size(rem);
        }
        let key = if self.fresh_key {
            self.frame += 1;
            format!("{}-{}", self.key, self.frame)
        } else {
            self.key.clone()
        };
        div()
            .id("retained-host")
            .test_support()
            .v_flex()
            .w(px(self.width))
            .min_w_0()
            .when(self.mono, |body| body.font_family("Menlo"))
            .child(super::super::retained_text::render(
                key,
                self.source.clone(),
            ))
    }
}

fn draw(cx: &mut VisualTestContext) {
    for _ in 0..4 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
}

fn bounds_of(cx: &mut VisualTestContext, id: &'static str) -> gpui_kit::Bounds<gpui_kit::Pixels> {
    cx.update(|window, _| window.find(id).bounds())
}

/// Drags across the observed element's bounds and returns the window text
/// selection. This exercises the real registration/origin path: with a shared
/// selection handle the second participant would overwrite the first's origin
/// and return the wrong text here.
fn select_text(cx: &mut VisualTestContext, id: &'static str) -> String {
    let bounds = bounds_of(cx, id);
    let from = gpui_kit::point(
        bounds.left() + gpui_kit::px(1.),
        bounds.top() + gpui_kit::px(1.),
    );
    let to = gpui_kit::point(
        bounds.right() - gpui_kit::px(1.),
        bounds.bottom() - gpui_kit::px(1.),
    );
    cx.simulate_mouse_down(
        from,
        gpui_kit::MouseButton::Left,
        gpui_kit::Modifiers::default(),
    );
    cx.simulate_mouse_move(
        to,
        Some(gpui_kit::MouseButton::Left),
        gpui_kit::Modifiers::default(),
    );
    cx.simulate_mouse_up(
        to,
        gpui_kit::MouseButton::Left,
        gpui_kit::Modifiers::default(),
    );
    draw(cx);
    cx.update(TextSelection::selected_text)
}

fn setup<'a>(
    cx: &'a mut TestAppContext,
    source: &str,
    width: f32,
) -> (Entity<Host>, &'a mut VisualTestContext) {
    crate::ui::test_support::app::init_themed_app(cx);
    let captured = Rc::new(RefCell::new(None));
    let capture = captured.clone();
    let source: SharedString = source.to_owned().into();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let host = cx.new(|_| Host {
            source,
            width,
            key: "retained-probe".into(),
            mono: false,
            fresh_key: false,
            frame: 0,
            rem: None,
        });
        *capture.borrow_mut() = Some(host.clone());
        gpui_kit::component::Root::new(host, window, cx)
    });
    let host = captured.borrow_mut().take().unwrap();
    draw(cx);
    (host, cx)
}

#[gpui_kit::test]
fn stable_body_reuses_retained_leaf_and_forced_key_control_rebuilds(cx: &mut TestAppContext) {
    let source = "line with  spaces\t and a tab\n".repeat(600);
    let (host, cx) = setup(cx, &source, 400.);
    let before_construction = super::super::retained_text::constructions();
    let before_reuse = super::super::retained_text::reuse();
    for _ in 0..8 {
        draw(cx);
    }
    assert_eq!(
        super::super::retained_text::constructions(),
        before_construction,
        "stable body must not rebuild its retained leaf"
    );
    assert!(
        super::super::retained_text::reuse() > before_reuse,
        "stable body must reuse the retained leaf across redraws"
    );

    // Width changes are handled by the internal wrap guard, not a rebuild.
    host.update(cx, |host, cx| {
        host.width = 700.;
        cx.notify();
    });
    let constructions = super::super::retained_text::constructions();
    draw(cx);
    assert_eq!(
        super::super::retained_text::constructions(),
        constructions,
        "width change must reuse the retained leaf"
    );

    // A forced fresh key cannot reuse anything: each frame rebuilds.
    host.update(cx, |host, cx| {
        host.fresh_key = true;
        cx.notify();
    });
    let forced = super::super::retained_text::constructions();
    draw(cx);
    assert!(
        super::super::retained_text::constructions() > forced,
        "a fresh key must rebuild a leaf instead of reusing the old one"
    );
}

#[gpui_kit::test]
fn source_change_rebuilds_once_and_mono_change_rebuilds(cx: &mut TestAppContext) {
    let (host, cx) = setup(cx, "before\n\n  padded\n", 400.);
    let before = super::super::retained_text::constructions();
    host.update(cx, |host, cx| {
        host.source = "after\n\n\tchanged  body\n".into();
        cx.notify();
    });
    draw(cx);
    assert_eq!(
        super::super::retained_text::constructions(),
        before + 1,
        "one real source change rebuilds the leaf once"
    );
    let settled = super::super::retained_text::constructions();
    for _ in 0..6 {
        draw(cx);
    }
    assert_eq!(
        super::super::retained_text::constructions(),
        settled,
        "the changed source must settle without further rebuilds"
    );

    // Effective typography (mono family) is part of the identity.
    host.update(cx, |host, cx| {
        host.mono = true;
        cx.notify();
    });
    draw(cx);
    assert_eq!(
        super::super::retained_text::constructions(),
        settled + 1,
        "a mono-family change rebuilds the retained leaf once"
    );
    let before_rem = super::super::retained_text::constructions();
    let before_height = bounds_of(cx, "retained-host").size.height;
    let changed_rem = cx.update(|window, _| window.rem_size() * 1.5);
    host.update(cx, |host, cx| {
        host.rem = Some(changed_rem);
        cx.notify();
    });
    draw(cx);
    assert_eq!(super::super::retained_text::constructions(), before_rem + 1);
    assert!(bounds_of(cx, "retained-host").size.height > before_height);
    assert_eq!(
        select_text(cx, "retained-host"),
        "after\n\n\tchanged  body\n"
    );
}

#[gpui_kit::test]
fn duplicate_mounts_keep_independent_selection_and_survive_source_changes(cx: &mut TestAppContext) {
    crate::ui::test_support::app::init_themed_app(cx);
    let captured = Rc::new(RefCell::new(None));
    let capture = captured.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        struct Two {
            first: SharedString,
            second: SharedString,
            first_mounted: bool,
            second_mounted: bool,
            state: Entity<super::super::retained_text::RetainedTextState>,
            focus: gpui_kit::FocusHandle,
        }
        impl Render for Two {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div()
                    .id("two-retained")
                    .track_focus(&self.focus)
                    .capture_action(|_: &gpui_kit::base::input::Copy, window, cx| {
                        let selected = TextSelection::selected_text(window, cx);
                        cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(selected));
                        cx.stop_propagation();
                    })
                    .v_flex()
                    .w(px(300.))
                    .when(self.first_mounted, |body| {
                        body.child(div().id("dup-first").test_support().child(
                            super::super::retained_text::test_shared_state(
                                "first-key",
                                self.first.clone(),
                                self.state.clone(),
                            ),
                        ))
                    })
                    .when(self.second_mounted, |body| {
                        body.child(
                            div()
                                .id("dup-second")
                                .test_support()
                                .font_family("Menlo")
                                .child(super::super::retained_text::test_shared_state(
                                    "second-key",
                                    self.second.clone(),
                                    self.state.clone(),
                                )),
                        )
                    })
            }
        }
        let state = super::super::retained_text::test_state(cx);
        let host = cx.new(|cx| Two {
            first: "first duplicate body".into(),
            second: "second duplicate body".into(),
            first_mounted: true,
            second_mounted: true,
            state,
            focus: cx.focus_handle(),
        });
        let focus = host.read(cx).focus.clone();
        focus.focus(window, cx);
        *capture.borrow_mut() = Some(host.clone());
        gpui_kit::component::Root::new(host, window, cx)
    });
    let host = captured.borrow_mut().take().unwrap();
    draw(cx);
    let constructions = super::super::retained_text::constructions();

    // Different sources at different positions must each select/copy their own
    // text. A shared selection handle would let the second participant
    // overwrite the first's registration and return the wrong text.
    assert_eq!(select_text(cx, "dup-first"), "first duplicate body");
    assert_eq!(select_text(cx, "dup-second"), "second duplicate body");
    cx.simulate_keystrokes("cmd-c");
    assert_eq!(
        cx.update(|_, cx| cx.read_from_clipboard().unwrap().text().unwrap()),
        "second duplicate body"
    );

    // Stable redraws keep both participants correct.
    draw(cx);
    draw(cx);
    assert_eq!(super::super::retained_text::constructions(), constructions);
    assert_eq!(
        cx.update(TextSelection::selected_text),
        "second duplicate body",
        "redraw must retain the duplicate's existing selection"
    );
    assert_eq!(select_text(cx, "dup-first"), "first duplicate body");
    assert_eq!(select_text(cx, "dup-second"), "second duplicate body");

    host.update(cx, |host, cx| {
        host.first_mounted = false;
        cx.notify();
    });
    draw(cx);
    assert_eq!(
        cx.update(TextSelection::selected_text),
        "second duplicate body",
        "removing the earlier sibling must retain the surviving mount's selection handle"
    );
    host.update(cx, |host, cx| {
        host.first_mounted = true;
        cx.notify();
    });
    draw(cx);

    // Removing the duplicate and changing the primary source must not leak the
    // removed participant's text or return a stale leased instance.
    host.update(cx, |host, cx| {
        host.second_mounted = false;
        host.first = "replaced primary body".into();
        cx.notify();
    });
    draw(cx);
    assert_eq!(select_text(cx, "dup-first"), "replaced primary body");
    let _ = host;
}

#[gpui_kit::test]
fn equal_bytes_adopt_new_source_allocation_without_leaf_rebuild(cx: &mut TestAppContext) {
    let source = "long unchanged line\n".repeat(1000);
    let (host, cx) = setup(cx, &source, 400.);
    let constructions = super::super::retained_text::constructions();
    let comparisons = super::super::retained_text::source_comparisons();
    host.update(cx, |host, cx| {
        host.source = SharedString::from(source);
        cx.notify();
    });
    draw(cx);
    assert_eq!(super::super::retained_text::constructions(), constructions);
    assert_eq!(
        super::super::retained_text::source_comparisons(),
        comparisons + 1
    );
    for _ in 0..8 {
        draw(cx);
    }
    assert_eq!(
        super::super::retained_text::source_comparisons(),
        comparisons + 1
    );
}

#[gpui_kit::test]
fn duplicate_same_source_mounts_select_the_same_text(cx: &mut TestAppContext) {
    crate::ui::test_support::app::init_themed_app(cx);
    let captured = Rc::new(RefCell::new(None));
    let capture = captured.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        struct Two {
            source: SharedString,
            first_mounted: bool,
            state: Entity<super::super::retained_text::RetainedTextState>,
        }
        impl Render for Two {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div()
                    .id("two-retained")
                    .v_flex()
                    .w(px(300.))
                    .when(self.first_mounted, |body| {
                        body.child(div().id("dup-same-first").test_support().child(
                            super::super::retained_text::test_shared_state(
                                "same-key",
                                self.source.clone(),
                                self.state.clone(),
                            ),
                        ))
                    })
                    .child(div().id("dup-same-second").test_support().child(
                        super::super::retained_text::test_shared_state(
                            "same-key",
                            self.source.clone(),
                            self.state.clone(),
                        ),
                    ))
            }
        }
        let state = super::super::retained_text::test_state(cx);
        let host = cx.new(|_| Two {
            source: "same duplicate body".into(),
            first_mounted: true,
            state,
        });
        *capture.borrow_mut() = Some(host.clone());
        gpui_kit::component::Root::new(host, window, cx)
    });
    let host = captured.borrow_mut().take().unwrap();
    draw(cx);
    assert_eq!(select_text(cx, "dup-same-first"), "same duplicate body");
    assert_eq!(select_text(cx, "dup-same-second"), "same duplicate body");
    draw(cx);
    assert_eq!(
        cx.update(TextSelection::selected_text),
        "same duplicate body"
    );
    host.update(cx, |host, cx| {
        host.first_mounted = false;
        cx.notify();
    });
    draw(cx);
    assert_eq!(
        cx.update(TextSelection::selected_text),
        "same duplicate body"
    );
    let _ = host;
}

#[gpui_kit::test]
fn width_change_reflows_the_retained_layout_without_rebuilding(cx: &mut TestAppContext) {
    // A long line must wrap at the narrow width and measure a taller block than
    // at the wide width, while the retained leaf itself is reused. Constructor
    // counts alone do not prove reflow geometry.
    let source = "wrap wrap wrap wrap wrap wrap wrap wrap wrap wrap wrap wrap\n".repeat(48);
    let (host, cx) = setup(cx, &source, 700.);
    let wide = bounds_of(cx, "retained-host");
    let constructions = super::super::retained_text::constructions();
    host.update(cx, |host, cx| {
        host.width = 200.;
        cx.notify();
    });
    draw(cx);
    let narrow = bounds_of(cx, "retained-host");
    assert!(
        narrow.size.height > wide.size.height,
        "narrowing must reflow the retained layout to a taller block (narrow={:?}, wide={:?})",
        narrow.size,
        wide.size
    );
    assert_eq!(
        super::super::retained_text::constructions(),
        constructions,
        "a width-only change must reuse the retained leaf and reflow through the wrap guard"
    );
    let _ = host;
}

#[gpui_kit::test]
fn retained_leaf_preserves_unicode_tabs_and_leading_blanks_in_selection(cx: &mut TestAppContext) {
    // Tabs, significant spaces and multi-byte Unicode must survive selection
    // intact after the retained leaf settles and reuses its layout.
    let source = "\u{20ac}\u{4e2d}\u{6587}  tabbed\t\t  padded  \u{1f600}\nsecond line\n";
    let (host, cx) = setup(cx, source, 400.);
    let before_reuse = super::super::retained_text::reuse();
    draw(cx);
    assert!(
        super::super::retained_text::reuse() > before_reuse,
        "the settled leaf must reuse its layout before the selection assertion"
    );
    assert_eq!(select_text(cx, "retained-host"), source);
    let _ = host;
}

#[gpui_kit::test]
fn unmount_releases_the_keyed_retained_state(cx: &mut TestAppContext) {
    crate::ui::test_support::app::init_themed_app(cx);
    let captured = Rc::new(RefCell::new(None));
    let capture = captured.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        struct Holder {
            mounted: bool,
        }
        impl Render for Holder {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().id("retained-holder").when(self.mounted, |body| {
                    body.child(super::super::retained_text::render(
                        "release-key".into(),
                        SharedString::from("release body"),
                    ))
                })
            }
        }
        let host = cx.new(|_| Holder { mounted: true });
        *capture.borrow_mut() = Some(host.clone());
        gpui_kit::component::Root::new(host, window, cx)
    });
    let host = captured.borrow_mut().take().unwrap();
    draw(cx);
    let drops = super::super::retained_text::state_drops();
    host.update(cx, |host, cx| {
        host.mounted = false;
        cx.notify();
    });
    draw(cx);
    assert!(
        super::super::retained_text::state_drops() > drops,
        "unmounting the retained leaf must release its keyed state"
    );
}
