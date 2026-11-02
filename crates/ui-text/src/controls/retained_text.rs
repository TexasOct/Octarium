//! Work-count and lifecycle evidence for the retained `SelectableText` leaf.
//! A settled body must reuse its retained layout across ordinary redraws; a
//! real source/style change rebuilds it exactly once; width changes reuse the
//! internal wrap guard; unmounting releases the keyed state.
use std::{cell::RefCell, rc::Rc};

use gpui_kit::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, SharedString, Styled as _, TestAppContext, TestSupportExt as _, VisualTestContext,
    Window, base::TextSelection, component::StyledExt as _, div, prelude::FluentBuilder as _, px,
    test::TestWindowExt as _,
};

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
            .child(crate::TextDocument::new(key, self.source.clone()).render_plain())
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
    crate::init_themed_app(cx);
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
    let before_construction = crate::retained_text::constructions();
    let before_reuse = crate::retained_text::reuse();
    for _ in 0..8 {
        draw(cx);
    }
    assert_eq!(
        crate::retained_text::constructions(),
        before_construction,
        "stable body must not rebuild its retained leaf"
    );
    assert!(
        crate::retained_text::reuse() > before_reuse,
        "stable body must reuse the retained leaf across redraws"
    );

    // Width changes are handled by the internal wrap guard, not a rebuild.
    host.update(cx, |host, cx| {
        host.width = 700.;
        cx.notify();
    });
    let constructions = crate::retained_text::constructions();
    draw(cx);
    assert_eq!(
        crate::retained_text::constructions(),
        constructions,
        "width change must reuse the retained leaf"
    );

    // A forced fresh key cannot reuse anything: each frame rebuilds.
    host.update(cx, |host, cx| {
        host.fresh_key = true;
        cx.notify();
    });
    let forced = crate::retained_text::constructions();
    draw(cx);
    assert!(
        crate::retained_text::constructions() > forced,
        "a fresh key must rebuild a leaf instead of reusing the old one"
    );
}

#[gpui_kit::test]
fn source_change_rebuilds_once_and_mono_change_rebuilds(cx: &mut TestAppContext) {
    let (host, cx) = setup(cx, "before\n\n  padded\n", 400.);
    let before = crate::retained_text::constructions();
    host.update(cx, |host, cx| {
        host.source = "after\n\n\tchanged  body\n".into();
        cx.notify();
    });
    draw(cx);
    assert_eq!(
        crate::retained_text::constructions(),
        before + 1,
        "one real source change rebuilds the leaf once"
    );
    let settled = crate::retained_text::constructions();
    for _ in 0..6 {
        draw(cx);
    }
    assert_eq!(
        crate::retained_text::constructions(),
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
        crate::retained_text::constructions(),
        settled + 1,
        "a mono-family change rebuilds the retained leaf once"
    );
    let before_rem = crate::retained_text::constructions();
    let before_height = bounds_of(cx, "retained-host").size.height;
    let changed_rem = cx.update(|window, _| window.rem_size() * 1.5);
    host.update(cx, |host, cx| {
        host.rem = Some(changed_rem);
        cx.notify();
    });
    draw(cx);
    assert_eq!(crate::retained_text::constructions(), before_rem + 1);
    assert!(bounds_of(cx, "retained-host").size.height > before_height);
    assert_eq!(
        select_text(cx, "retained-host"),
        "after\n\n\tchanged  body\n"
    );
}

#[gpui_kit::test]
fn duplicate_mounts_keep_independent_selection_and_survive_source_changes(cx: &mut TestAppContext) {
    crate::init_themed_app(cx);
    let captured = Rc::new(RefCell::new(None));
    let capture = captured.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        struct Two {
            first: SharedString,
            second: SharedString,
            first_mounted: bool,
            second_mounted: bool,
            state: Entity<crate::retained_text::RetainedTextState>,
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
                            crate::retained_text::test_shared_state(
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
                                .child(crate::retained_text::test_shared_state(
                                    "second-key",
                                    self.second.clone(),
                                    self.state.clone(),
                                )),
                        )
                    })
            }
        }
        let state = crate::retained_text::test_state(cx);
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
    let constructions = crate::retained_text::constructions();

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
    assert_eq!(crate::retained_text::constructions(), constructions);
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
    let constructions = crate::retained_text::constructions();
    let comparisons = crate::retained_text::source_comparisons();
    host.update(cx, |host, cx| {
        host.source = SharedString::from(source);
        cx.notify();
    });
    draw(cx);
    assert_eq!(crate::retained_text::constructions(), constructions);
    assert_eq!(crate::retained_text::source_comparisons(), comparisons + 1);
    for _ in 0..8 {
        draw(cx);
    }
    assert_eq!(crate::retained_text::source_comparisons(), comparisons + 1);
}

#[gpui_kit::test]
fn duplicate_same_source_mounts_select_the_same_text(cx: &mut TestAppContext) {
    crate::init_themed_app(cx);
    let captured = Rc::new(RefCell::new(None));
    let capture = captured.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        struct Two {
            source: SharedString,
            first_mounted: bool,
            state: Entity<crate::retained_text::RetainedTextState>,
        }
        impl Render for Two {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div()
                    .id("two-retained")
                    .v_flex()
                    .w(px(300.))
                    .when(self.first_mounted, |body| {
                        body.child(div().id("dup-same-first").test_support().child(
                            crate::retained_text::test_shared_state(
                                "same-key",
                                self.source.clone(),
                                self.state.clone(),
                            ),
                        ))
                    })
                    .child(div().id("dup-same-second").test_support().child(
                        crate::retained_text::test_shared_state(
                            "same-key",
                            self.source.clone(),
                            self.state.clone(),
                        ),
                    ))
            }
        }
        let state = crate::retained_text::test_state(cx);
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
    let constructions = crate::retained_text::constructions();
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
        crate::retained_text::constructions(),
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
    let before_reuse = crate::retained_text::reuse();
    draw(cx);
    assert!(
        crate::retained_text::reuse() > before_reuse,
        "the settled leaf must reuse its layout before the selection assertion"
    );
    assert_eq!(select_text(cx, "retained-host"), source);
    let _ = host;
}

#[gpui_kit::test]
fn unmount_releases_the_keyed_retained_state(cx: &mut TestAppContext) {
    crate::init_themed_app(cx);
    let captured = Rc::new(RefCell::new(None));
    let capture = captured.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        struct Holder {
            mounted: bool,
        }
        impl Render for Holder {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().id("retained-holder").when(self.mounted, |body| {
                    body.child(crate::retained_text::render(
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
    let drops = crate::retained_text::state_drops();
    host.update(cx, |host, cx| {
        host.mounted = false;
        cx.notify();
    });
    draw(cx);
    assert!(
        crate::retained_text::state_drops() > drops,
        "unmounting the retained leaf must release its keyed state"
    );
}

#[gpui_kit::test]
fn ansi_drag_copy_uses_visible_geometry_but_select_all_copies_exact_source(
    cx: &mut TestAppContext,
) {
    let source = "\x1b[2m时间\x1b[0m \x1b[31mERROR\x1b[0m 尾部\n";
    let (host, cx) = setup(cx, source, 400.);
    cx.update(|_, cx| {
        cx.bind_keys([gpui_kit::KeyBinding::new(
            "cmd-c",
            gpui_kit::base::input::Copy,
            None,
        )]);
    });
    assert_eq!(select_text(cx, "retained-host"), "时间 ERROR 尾部\n");
    cx.simulate_keystrokes("cmd-c");
    draw(cx);
    assert_eq!(
        cx.read(|cx| cx.read_from_clipboard().and_then(|item| item.text()))
            .as_deref(),
        Some("时间 ERROR 尾部\n")
    );
    cx.simulate_keystrokes("cmd-a");
    draw(cx);
    cx.simulate_keystrokes("cmd-c");
    draw(cx);
    assert_eq!(
        cx.read(|cx| cx.read_from_clipboard().and_then(|item| item.text()))
            .as_deref(),
        Some(source)
    );
    let constructions = crate::retained_text::constructions();
    draw(cx);
    assert_eq!(crate::retained_text::constructions(), constructions);
    // A cumulative update ending inside CSI withholds the pending control;
    // completion reparses the full source and cannot inherit another row's SGR.
    host.update(cx, |host, cx| {
        host.source = "next \x1b[3".into();
        cx.notify();
    });
    draw(cx);
    assert_eq!(select_text(cx, "retained-host"), "next ");
    host.update(cx, |host, cx| {
        host.source = "next \x1b[32m绿\x1b[0m!".into();
        cx.notify();
    });
    draw(cx);
    assert_eq!(select_text(cx, "retained-host"), "next 绿!");
}

#[gpui_kit::test]
fn ansi_foreground_reaches_indexed_and_selection_fallback_painters(cx: &mut TestAppContext) {
    let source = "\x1b[31mERROR\x1b[0m plain \x1b[2mtime\x1b[0m";
    let (_, cx) = setup(cx, source, 400.);
    let mut dark = None;
    for mode in [
        crate::theme::AppearancePreference::Dark,
        crate::theme::AppearancePreference::Light,
    ] {
        // A selected payload deliberately uses the fallback painter. Clear the
        // previous drag before checking the next theme's indexed painter.
        cx.update(TextSelection::clear);
        let expected = cx.update(|window, cx| {
            crate::theme::apply_theme(crate::theme::ThemePreset::Teal, mode, window, cx);
            crate::ansi::test_highlights(
                source,
                crate::theme::MaterialTokens::current(cx).on_surface,
                cx,
            )[0]
            .1
            .color
            .unwrap()
        });
        crate::retained_text::COLORED_PAINT.lock().unwrap().clear();
        draw(cx);
        let paint = crate::retained_text::COLORED_PAINT.lock().unwrap().clone();
        assert!(
            paint
                .iter()
                .any(|(byte, color)| *byte == 0 && *color == expected),
            "{mode:?}: expected {expected:?}, painted {paint:?}"
        );
        if let Some(dark) = dark {
            assert_ne!(
                dark, expected,
                "the same mounted ANSI leaf must recolor on theme switch"
            );
        } else {
            dark = Some(expected);
        }
        let before =
            crate::retained_text::COLORED_FALLBACKS.load(std::sync::atomic::Ordering::Relaxed);
        assert_eq!(select_text(cx, "retained-host"), "ERROR plain time");
        assert!(
            crate::retained_text::COLORED_FALLBACKS.load(std::sync::atomic::Ordering::Relaxed)
                > before
        );
    }
}

#[gpui_kit::test]
fn ansi_palette_has_readable_contrast_for_every_product_theme_and_payload_surface(
    cx: &mut TestAppContext,
) {
    let (_, cx) = setup(cx, "ANSI", 400.);
    let mut source = (0..=255)
        .map(|index| format!("\x1b[38;5;{index}mcolor\x1b[2mdim\x1b[0m"))
        .collect::<String>();
    source.push_str("\x1b[2mdefault dim\x1b[0m\x1b[38;2;1;2;3mRGB\x1b[2mdim\x1b[0m");
    for preset in [
        crate::theme::ThemePreset::Teal,
        crate::theme::ThemePreset::Cyan,
        crate::theme::ThemePreset::Blue,
        crate::theme::ThemePreset::Indigo,
        crate::theme::ThemePreset::Violet,
        crate::theme::ThemePreset::Rose,
        crate::theme::ThemePreset::Amber,
        crate::theme::ThemePreset::Green,
    ] {
        for mode in [
            crate::theme::AppearancePreference::Dark,
            crate::theme::AppearancePreference::Light,
        ] {
            cx.update(|window, cx| {
                crate::theme::apply_theme(preset, mode, window, cx);
                let tokens = crate::theme::MaterialTokens::current(cx);
                let highlights = crate::ansi::test_highlights(&source, tokens.on_surface, cx);
                for (_, style) in highlights.iter() {
                    let foreground = style.color.unwrap().to_rgb();
                    for surface in [tokens.surface, tokens.surface_container_low, tokens.surface_container,
                        tokens.surface_container_high, tokens.question_surface, tokens.outer_canvas] {
                        let background = surface.to_rgb();
                        let contrast = ansi_contrast(background.blend(foreground), background);
                        assert!(contrast >= 4.5, "{preset:?}/{mode:?}: contrast {contrast}, color {foreground:?}, background {background:?}");
                    }
                }
            });
        }
    }
}

fn ansi_contrast(a: gpui_kit::Rgba, b: gpui_kit::Rgba) -> f64 {
    let luminance = |color: gpui_kit::Rgba| {
        let linear = |value: f32| {
            let value = f64::from(value);
            if value <= 0.04045 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(color.r) + 0.7152 * linear(color.g) + 0.0722 * linear(color.b)
    };
    let a = luminance(a);
    let b = luminance(b);
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}
