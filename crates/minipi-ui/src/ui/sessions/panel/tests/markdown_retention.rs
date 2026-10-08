//! Work-count evidence for the stable Markdown document state. A settled body
//! must not rebuild its parser state on ordinary redraws; a real source change
//! invalidates it exactly once.
use gpui_kit::component::StyledExt as _;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, SharedString, Styled as _, TestAppContext, VisualTestContext, Window, div, px,
};
use std::{cell::RefCell, rc::Rc};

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
            .child(super::super::markdown::render_shared(
                "retention-probe",
                self.source.clone(),
                &tokens,
                mono,
            ))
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
    crate::ui::test_support::app::init_themed_app(cx);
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

#[gpui_kit::test]
fn stable_source_does_not_replace_document_state_after_warm_up(cx: &mut TestAppContext) {
    let source =
        "# Stable **heading**\n\n- first item\n- second item\n\n```rust\nfn main() {}\n```\n"
            .repeat(40);
    let (host, cx) = setup(cx, &source, 400.);
    let before = super::super::markdown::document_state_replacements();
    for _ in 0..8 {
        draw(cx);
    }
    assert_eq!(
        super::super::markdown::document_state_replacements(),
        before,
        "stable Markdown source must not replace its document state"
    );
    host.update(cx, |host, cx| {
        host.width = 800.;
        cx.notify();
    });
    draw(cx);
    assert_eq!(
        super::super::markdown::document_state_replacements(),
        before,
        "width change must not replace the Markdown document state"
    );
}

#[gpui_kit::test]
fn source_change_replaces_document_state_exactly_once(cx: &mut TestAppContext) {
    let source = "before\n\n## Heading\n".repeat(20);
    let (host, cx) = setup(cx, &source, 400.);
    let before = super::super::markdown::document_state_replacements();
    let changed = "after\n\n7. ordered\n\n~~~rust\nlet value = 1;\n~~~\n".repeat(20);
    replace(&host, &changed, cx);
    assert_eq!(
        super::super::markdown::document_state_replacements(),
        before + 1,
        "one real source change replaces the document state once"
    );
    let settled = super::super::markdown::document_state_replacements();
    for _ in 0..8 {
        draw(cx);
    }
    assert_eq!(
        super::super::markdown::document_state_replacements(),
        settled,
        "the changed source must settle without further replacements"
    );
}

#[gpui_kit::test]
fn equal_bytes_adopt_new_source_allocation_once(cx: &mut TestAppContext) {
    let source = "# Heading\n\nA paragraph with **emphasis**.\n".repeat(400);
    let (host, cx) = setup(cx, &source, 400.);
    let replacements = super::super::markdown::document_state_replacements();
    let comparisons = super::super::markdown::source_comparisons();
    replace(&host, &source, cx);
    assert_eq!(
        super::super::markdown::document_state_replacements(),
        replacements
    );
    assert_eq!(
        super::super::markdown::source_comparisons(),
        comparisons + 1
    );
    for _ in 0..8 {
        draw(cx);
    }
    assert_eq!(
        super::super::markdown::source_comparisons(),
        comparisons + 1
    );
}

fn copy_code(index: usize, cx: &mut VisualTestContext) -> String {
    let bounds = cx.update(|window, _| {
        window
            .find(format!("retention-probe-markdown-{index}"))
            .bounds()
    });
    let start = gpui_kit::point(bounds.left() + px(8.), bounds.top() + px(8.));
    let end = gpui_kit::point(bounds.right() - px(8.), bounds.bottom() - px(8.));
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
