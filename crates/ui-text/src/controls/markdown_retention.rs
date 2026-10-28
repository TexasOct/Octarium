//! Lifecycle and work-count evidence for retained Markdown. Stable redraws
//! must not accumulate renderer captures, and unmounting must release them.
//! A real source change invalidates the document state exactly once.
use std::{cell::RefCell, rc::Rc};

use gpui_kit::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, SharedString, Styled as _, TestAppContext, VisualTestContext, Window,
    component::StyledExt as _, div, prelude::FluentBuilder as _, px, test::TestWindowExt as _,
};

struct Host {
    source: SharedString,
    width: f32,
    focus: gpui_kit::FocusHandle,
}

impl Render for Host {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = crate::theme::MaterialTokens::current(cx);
        let mono: SharedString = "Menlo".into();
        div()
            .id("retention-host")
            .track_focus(&self.focus)
            .capture_action(|_: &gpui_kit::base::input::Copy, window, cx| {
                let selected = gpui_kit::base::TextSelection::selected_text(window, cx);
                cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(selected));
                cx.stop_propagation();
            })
            .v_flex()
            .w(px(self.width))
            .min_w_0()
            .child(
                crate::TextDocument::new("retention-probe", self.source.clone()).render_markdown(
                    &tokens,
                    mono,
                    None,
                    crate::theme::typography::BODY_MEDIUM,
                ),
            )
    }
}

fn draw(cx: &mut VisualTestContext) {
    for _ in 0..4 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
}

fn setup<'a>(
    cx: &'a mut TestAppContext,
    source: &str,
    width: f32,
) -> (Entity<Host>, &'a mut VisualTestContext) {
    crate::init_themed_app(cx);
    let captured = Rc::new(RefCell::new(None));
    let capture = captured.clone();
    let source = SharedString::from(source);
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let host = cx.new(|cx| Host {
            source,
            width,
            focus: cx.focus_handle(),
        });
        let focus = host.read(cx).focus.clone();
        focus.focus(window, cx);
        *capture.borrow_mut() = Some(host.clone());
        gpui_kit::component::Root::new(host, window, cx)
    });
    let host = captured.borrow_mut().take().unwrap();
    draw(cx);
    (host, cx)
}

fn replace(host: &Entity<Host>, source: &str, cx: &mut VisualTestContext) {
    host.update(cx, |host, cx| {
        host.source = SharedString::from(source);
        cx.notify();
    });
    draw(cx);
}

struct LifecycleHost {
    mounted: Option<(crate::TextDocument, crate::markdown::FileOpenHost)>,
}

impl Render for LifecycleHost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = crate::theme::MaterialTokens::current(cx);
        div()
            .id("markdown-lifecycle-host")
            .v_flex()
            .w(px(400.))
            .min_w_0()
            .when_some(self.mounted.as_ref(), |body, (document, file_host)| {
                body.child(document.render_markdown(
                    &tokens,
                    "Menlo".into(),
                    Some(file_host.clone()),
                    crate::theme::typography::BODY_MEDIUM,
                ))
            })
    }
}

#[gpui_kit::test]
fn unmount_releases_markdown_file_host(cx: &mut TestAppContext) {
    check_markdown_file_host_lifecycle(
        cx,
        "- first **item**\n- second [file](src/lib.rs)\n".to_owned(),
        "markdown-lifecycle-probe",
        false,
    );
}

#[gpui_kit::test]
fn unmount_releases_chunked_markdown_file_host(cx: &mut TestAppContext) {
    let source = (0..80)
        .map(|index| {
            format!("## Section {index}\n\n- first **item**\n  - nested [file](src/lib.rs)\n\n")
        })
        .collect();
    check_markdown_file_host_lifecycle(cx, source, "chunked-markdown-lifecycle-probe", true);
}

fn check_markdown_file_host_lifecycle(
    cx: &mut TestAppContext,
    source: String,
    owner: &'static str,
    chunked: bool,
) {
    crate::init_themed_app(cx);
    let open: crate::markdown::FileOpenSink = std::sync::Arc::new(|_, _, _| true);
    let released = std::sync::Arc::downgrade(&open);
    let file_host = crate::markdown::FileOpenHost {
        label: "Open file".into(),
        open,
        anchor: None,
        images: None,
    };
    let captured = Rc::new(RefCell::new(None));
    let capture = captured.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let host = cx.new(|_| LifecycleHost {
            mounted: Some((crate::TextDocument::new(owner, source.into()), file_host)),
        });
        *capture.borrow_mut() = Some(host.clone());
        gpui_kit::component::Root::new(host, window, cx)
    });
    let host = captured.borrow_mut().take().unwrap();
    draw(cx);
    cx.update(|window, _| {
        assert!(
            window.find(owner).visible(),
            "the document must be rendered"
        );
    });
    if chunked {
        let geometry = crate::markdown::chunk_geometry_for(owner)
            .expect("the long document must exercise the chunk renderer");
        assert!(geometry.heights.len() > 1);
    }
    assert!(
        released.upgrade().is_some(),
        "the document must own its file host while mounted"
    );
    let mounted_references = released.strong_count();
    for _ in 0..8 {
        host.update(cx, |_, cx| cx.notify());
        draw(cx);
        assert_eq!(
            released.strong_count(),
            mounted_references,
            "stable Markdown redraws must not accumulate file host captures"
        );
    }

    host.update(cx, |host, cx| {
        host.mounted = None;
        cx.notify();
    });
    draw(cx);
    assert!(
        released.upgrade().is_none(),
        "unmounted Markdown must release its file host, including extension renderer captures"
    );
}

#[gpui_kit::test]
fn stable_source_does_not_replace_document_state_after_warm_up(cx: &mut TestAppContext) {
    let source =
        "# Stable **heading**\n\n- first item\n- second item\n\n```rust\nfn main() {}\n```\n"
            .repeat(40);
    let (host, cx) = setup(cx, &source, 400.);
    let before = crate::markdown::document_state_replacements();
    for _ in 0..8 {
        draw(cx);
    }
    assert_eq!(
        crate::markdown::document_state_replacements(),
        before,
        "stable Markdown source must not replace its document state"
    );
    host.update(cx, |host, cx| {
        host.width = 800.;
        cx.notify();
    });
    draw(cx);
    assert_eq!(
        crate::markdown::document_state_replacements(),
        before,
        "width change must not replace the Markdown document state"
    );
}

#[gpui_kit::test]
fn source_change_replaces_document_state_exactly_once(cx: &mut TestAppContext) {
    let source = "before\n\n## Heading\n".repeat(20);
    let (host, cx) = setup(cx, &source, 400.);
    let before = crate::markdown::document_state_replacements();
    let changed = "after\n\n7. ordered\n\n~~~rust\nlet value = 1;\n~~~\n".repeat(20);
    replace(&host, &changed, cx);
    assert_eq!(
        crate::markdown::document_state_replacements(),
        before + 1,
        "one real source change replaces the document state once"
    );
    let settled = crate::markdown::document_state_replacements();
    for _ in 0..8 {
        draw(cx);
    }
    assert_eq!(
        crate::markdown::document_state_replacements(),
        settled,
        "the changed source must settle without further replacements"
    );
}

#[gpui_kit::test]
fn equal_bytes_adopt_new_source_allocation_once(cx: &mut TestAppContext) {
    let source = "# Heading\n\nA paragraph with **emphasis**.\n".repeat(400);
    let (host, cx) = setup(cx, &source, 400.);
    let replacements = crate::markdown::document_state_replacements();
    let comparisons = crate::markdown::source_comparisons();
    replace(&host, &source, cx);
    assert_eq!(crate::markdown::document_state_replacements(), replacements);
    assert_eq!(crate::markdown::source_comparisons(), comparisons + 1);
    for _ in 0..8 {
        draw(cx);
    }
    assert_eq!(crate::markdown::source_comparisons(), comparisons + 1);
}

fn copy_code(index: usize, cx: &mut VisualTestContext) -> String {
    let bounds = cx.update(|window, _| {
        window
            .find(format!("retention-probe-code-{index}-text"))
            .bounds()
    });
    // Drag inside the retained text, not inside the code card's padding.
    let start = gpui_kit::point(bounds.left() + px(1.), bounds.top() + px(1.));
    let end = gpui_kit::point(bounds.right() - px(1.), bounds.bottom() - px(1.));
    cx.simulate_mouse_down(
        start,
        gpui_kit::MouseButton::Left,
        gpui_kit::Modifiers::default(),
    );
    cx.simulate_mouse_move(
        end,
        Some(gpui_kit::MouseButton::Left),
        gpui_kit::Modifiers::default(),
    );
    cx.simulate_mouse_up(
        end,
        gpui_kit::MouseButton::Left,
        gpui_kit::Modifiers::default(),
    );
    draw(cx);
    cx.simulate_keystrokes("cmd-c");
    cx.update(|_, cx| cx.read_from_clipboard().unwrap().text().unwrap())
}

#[gpui_kit::test]
fn different_code_blocks_keep_selection_and_current_copy_after_reflow(cx: &mut TestAppContext) {
    let first = "  中文 wrap wrap wrap wrap wrap wrap wrap wrap wrap wrap wrap\n\tfirst";
    let second = "\tsecond 😀\n\n  significant  spaces";
    let source = format!("```\n{first}\n```\n\n```\n{second}\n```\n");
    let (host, cx) = setup(cx, &source, 400.);
    assert_eq!(copy_code(0, cx), first);
    assert_eq!(copy_code(1, cx), second);
    draw(cx);
    assert_eq!(
        cx.update(gpui_kit::base::TextSelection::selected_text),
        second
    );
    host.update(cx, |host, cx| {
        host.width = 240.;
        cx.notify();
    });
    draw(cx);
    assert_eq!(copy_code(0, cx), first);
    assert_eq!(copy_code(1, cx), second);
    let changed = format!("```\nchanged first\n```\n\n```\n{second}\n```\n");
    replace(&host, &changed, cx);
    assert_eq!(copy_code(0, cx), "changed first");
    assert_eq!(copy_code(1, cx), second);
}
