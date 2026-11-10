//! Desktop text commands through the production panel and stock Root.
use std::{cell::RefCell, rc::Rc};

use gpui_kit::{
    AppContext as _, Bounds, ClipboardItem, Entity, MouseButton, Pixels, Point, TestAppContext,
    VisualTestContext, base::TextSelection, component::Root, point, px, size,
    test::TestWindowExt as _,
};
use serde_json::json;

use super::{SessionPanel, SessionResource, activate, summary};
use crate::{
    domain::TimelineItem, pi::protocol::normalize_message, resource::fixture::PresentationSource,
};

#[cfg(target_os = "macos")]
const SELECT_ALL: &str = "cmd-a";
#[cfg(not(target_os = "macos"))]
const SELECT_ALL: &str = "ctrl-a";
#[cfg(target_os = "macos")]
const COPY: &str = "cmd-c";
#[cfg(not(target_os = "macos"))]
const COPY: &str = "ctrl-c";
const SENTINEL: &str = "clipboard untouched before desktop copy";
const DRAFT: &str = "composer draft stays separate";

fn source() -> String {
    let mut body =
        String::from("\r\n  alpha beta gamma ordinary read output\t中文 😀 e\u{301} €  \r\n");
    for index in 0..512 {
        body.push_str(&format!(
            "row {index:04} complete plain output\t  中文 😀 e\u{301} €  \r\n"
        ));
    }
    body.push_str("\r\n  final source line\t末尾 😀  \r\n \t ");
    assert!(!super::super::markdown::has_markdown_structure(&body));
    body
}

fn draw(cx: &mut VisualTestContext) {
    for _ in 0..4 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
}

fn setup<'a>(
    cx: &'a mut TestAppContext,
    body: &str,
) -> (Entity<SessionPanel>, String, &'a mut VisualTestContext) {
    let (_, panel, key, cx) = setup_with_source(cx, body);
    (panel, key, cx)
}

fn setup_with_source<'a>(
    cx: &'a mut TestAppContext,
    body: &str,
) -> (
    PresentationSource,
    Entity<SessionPanel>,
    String,
    &'a mut VisualTestContext,
) {
    crate::test_support::app::init_sessions_app(cx);
    let saved = Rc::new(RefCell::new(None));
    let capture = saved.clone();
    let body = body.to_owned();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let resource = cx.new(|_| {
            let mut resource = SessionResource::new(summary("Plain command regression"));
            resource.drafts_mut().prompt = DRAFT.into();
            resource
        });
        let mut source = PresentationSource::new(resource.read(cx).summary().clone());
        source.resource.conversation_mut().timeline = vec![
            TimelineItem::Message(normalize_message(json!({
                "role": "assistant",
                "content": [{"type": "toolCall", "id": "plain-read", "name": "read",
                    "arguments": {"path": "notes.txt"}}]
            }))),
            TimelineItem::Message(normalize_message(json!({
                "role": "toolResult", "toolCallId": "plain-read", "toolName": "read",
                "content": [{"type": "text", "text": body}], "isError": false
            }))),
        ];
        source.publish(&resource, cx);
        let panel = cx.new(|cx| {
            SessionPanel::new(resource.read(cx).session_id().clone(), resource, window, cx)
        });
        *capture.borrow_mut() = Some((panel.clone(), source));
        Root::new(panel, window, cx)
    });
    let (panel, source) = saved.borrow_mut().take().expect("stock Root mounts panel");
    cx.simulate_resize(size(px(1000.), px(700.)));
    activate(&panel, true, cx);
    super::reveal_activity_groups(&panel, cx);
    draw(cx);
    let key = panel.read_with(cx, |panel, _| {
        let projection = panel.transcript.presentation.borrow();
        let (index, _) = projection
            .source_location(1, 0)
            .expect("read Output exists");
        projection.rows[index].key.disclosure()
    });
    assert!(!panel.read_with(cx, |panel, cx| panel.resource.read(cx).is_expanded(&key)));
    cx.update(|window, cx| window.click(format!("{key}-header"), cx));
    draw(cx);
    assert!(panel.read_with(cx, |panel, cx| panel.resource.read(cx).is_expanded(&key)));
    // Expansion can leave the following list at the end of a very tall row.
    // Use the actual outer stream's wheel input to bring its beginning into view.
    for _ in 0..4 {
        let viewport = viewport(&panel, cx);
        cx.simulate_event(gpui_kit::ScrollEvent {
            position: viewport.center(),
            delta: gpui_kit::ScrollDelta::Pixels(point(px(0.), px(1_000_000.))),
            ..Default::default()
        });
        draw(cx);
        let top = panel.read_with(cx, |panel, cx| {
            panel.transcript.scroller.read(cx).logical_scroll_top()
        });
        if top.item_ix == 0 && top.offset_in_item == px(0.) {
            break;
        }
    }
    (source, panel, key, cx)
}

fn viewport(panel: &Entity<SessionPanel>, cx: &mut VisualTestContext) -> Bounds<Pixels> {
    panel.read_with(cx, |panel, cx| {
        panel.transcript.scroller.read(cx).viewport_bounds()
    })
}

fn output_bounds(key: &str, cx: &mut VisualTestContext) -> Bounds<Pixels> {
    cx.update(|window, _| {
        window
            .within(format!("{key}-Output"))
            .find("session-detail-expanded-content")
            .bounds()
    })
}

fn rendered_output_document(
    panel: &Entity<SessionPanel>,
    cx: &VisualTestContext,
) -> octarium_ui_text::TextDocument {
    panel.read_with(cx, |panel, _| {
        let projection = panel.transcript.presentation.borrow();
        let (index, _) = projection.source_location(1, 0).unwrap();
        let super::super::presentation::DisplayBody::Information(info) =
            &projection.rows[index].body
        else {
            panic!("tool Output")
        };
        info.sections
            .iter()
            .find(|section| section.kind == super::super::presentation::SectionKind::Output)
            .unwrap()
            .contents[0]
            .prepared_document()
            .expect("actual mounted Output prepared its render request")
    })
}

#[gpui_kit::test]
fn prepared_provider_documents_render_exact_plain_and_skill_sources_through_wheels(
    cx: &mut TestAppContext,
) {
    for body in [
        (0..2000)
            .map(|i| format!("line {i}\t  trailing  \n"))
            .collect::<String>(),
        include_str!("../../../tests/fixtures/humanizer-skill.md").to_owned(),
    ] {
        let (panel, key, visual) = setup(cx, &body);
        let document = rendered_output_document(&panel, visual);
        assert_eq!(document.source().as_ref(), body);
        assert!(output_bounds(&key, visual).size.height > viewport(&panel, visual).size.height);
        let navigation = panel.read_with(visual, |panel, cx| {
            panel.transcript.scroller.read(cx).navigation()
        });
        panel.update(visual, |panel, _| {
            panel.transcript.rendered_rows.borrow_mut().clear()
        });
        for _ in 0..30 {
            let bounds = viewport(&panel, visual);
            visual.simulate_event(gpui_kit::ScrollEvent {
                position: bounds.center(),
                delta: gpui_kit::ScrollDelta::Pixels(point(px(0.), px(-24.))),
                ..Default::default()
            });
            draw(visual);
        }
        assert_eq!(
            panel.read_with(visual, |panel, cx| panel
                .transcript
                .scroller
                .read(cx)
                .navigation()),
            navigation + 30
        );
        assert!(
            !panel.read_with(visual, |panel, _| panel
                .transcript
                .rendered_rows
                .borrow()
                .is_empty()),
            "real virtual rows rendered during wheels"
        );
        let retained = rendered_output_document(&panel, visual);
        assert!(document.same_document(&retained));
        assert_eq!(document.key(), retained.key());
        assert_eq!(retained.source().as_ref(), body);
        for _ in 0..4 {
            let bounds = viewport(&panel, visual);
            visual.simulate_event(gpui_kit::ScrollEvent {
                position: bounds.center(),
                delta: gpui_kit::ScrollDelta::Pixels(point(px(0.), px(1_000_000.))),
                ..Default::default()
            });
            draw(visual);
        }
        visual.update(|window, cx| {
            window.click(format!("{key}-payload-1-0-copy-control"), cx);
            assert_eq!(
                cx.read_from_clipboard().unwrap().text().as_deref(),
                Some(body.as_str())
            );
        });
    }
}

fn glyph_position(
    panel: &Entity<SessionPanel>,
    key: &str,
    cx: &mut VisualTestContext,
) -> Point<Pixels> {
    let output = output_bounds(key, cx);
    let viewport = viewport(panel, cx);
    assert!(
        output.size.height > viewport.size.height * 10.,
        "complete output must extend offscreen"
    );
    let line_height = crate::theme::typography::BODY_SMALL.line_height;
    // The source begins with CRLF, then two spaces and the word alpha.
    let position = point(output.left() + px(20.), output.top() + line_height * 1.5);
    assert!(
        viewport.contains(&position),
        "first visible glyph must be inside the stream viewport"
    );
    position
}

fn clipboard(cx: &mut VisualTestContext) -> String {
    cx.update(|_, cx| {
        cx.read_from_clipboard()
            .and_then(|item| item.text())
            .unwrap_or_default()
    })
}

fn sentinel(cx: &mut VisualTestContext) {
    cx.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string(SENTINEL.into())));
}

fn drag_visible_text(
    panel: &Entity<SessionPanel>,
    key: &str,
    body: &str,
    cx: &mut VisualTestContext,
) -> String {
    let from = glyph_position(panel, key, cx);
    let to = from + point(px(82.), px(0.));
    cx.simulate_mouse_down(from, MouseButton::Left, Default::default());
    cx.simulate_mouse_move(to, Some(MouseButton::Left), Default::default());
    cx.simulate_mouse_up(to, MouseButton::Left, Default::default());
    draw(cx);
    let selected = cx.update(TextSelection::selected_text);
    assert!(
        !selected.is_empty(),
        "visible glyph drag must hit selectable production text"
    );
    assert!(
        selected.len() < body.len() && body.contains(&selected),
        "range must belong to this Output"
    );
    eprintln!("production plain range: from={from:?} to={to:?} selected={selected:?}");
    selected
}

#[gpui_kit::test]
fn expanded_plain_read_desktop_select_all_copies_exact_offscreen_source(cx: &mut TestAppContext) {
    let body = source();
    let (panel, key, cx) = setup(cx, &body);
    // Prove the same visible location belongs to the real selection participant.
    drag_visible_text(&panel, &key, &body, cx);
    let position = glyph_position(&panel, &key, cx);
    cx.simulate_click(position, Default::default());
    draw(cx);
    assert!(cx.update(TextSelection::selected_text).is_empty());
    sentinel(cx);
    cx.simulate_keystrokes(SELECT_ALL);
    draw(cx);
    let selected = cx.update(TextSelection::selected_text);
    cx.simulate_keystrokes(COPY);
    draw(cx);
    let copied = clipboard(cx);
    let copied_head: String = copied.chars().take(80).collect();
    eprintln!(
        "production plain desktop commands: keys={SELECT_ALL},{COPY} expected_bytes={} selected_bytes={} clipboard_bytes={} clipboard_changed={} clipboard_head={copied_head:?}",
        body.len(),
        selected.len(),
        copied.len(),
        copied != SENTINEL
    );
    assert!(
        copied.as_bytes() == body.as_bytes(),
        "desktop SelectAll/Copy must preserve every Output byte, including offscreen text and outer whitespace; expected {} bytes, got {} bytes (prefix {copied_head:?})",
        body.len(),
        copied.len()
    );
    assert_eq!(
        selected, body,
        "full selection belongs only to the plain Output participant"
    );
    assert!(panel.read_with(cx, |panel, cx| panel.resource.read(cx).is_expanded(&key)));
    assert_eq!(
        panel.read_with(cx, |panel, cx| panel
            .composer_state
            .composer
            .read(cx)
            .value()
            .to_string()),
        DRAFT
    );
}

#[gpui_kit::test]
fn retained_markdown_file_link_routes_exact_target_to_original_session_sink(
    cx: &mut TestAppContext,
) {
    let body = "[open file](./src/main.rs:12:3)\n";
    let (panel, key, cx) = setup(cx, body);
    let captured = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let sink = captured.clone();
    panel.update(cx, |panel, cx| {
        panel.set_file_open_sink(std::sync::Arc::new(move |target, _, _| {
            sink.lock().unwrap().push(target.clone());
            true
        }));
        cx.notify();
    });
    draw(cx);
    let document = rendered_output_document(&panel, cx);
    let bounds = output_bounds(&key, cx);
    cx.simulate_click(
        point(bounds.left() + px(20.), bounds.top() + px(10.)),
        Default::default(),
    );
    draw(cx);
    let targets = captured.lock().unwrap();
    assert_eq!(
        targets.len(),
        1,
        "actual provider link click reaches the originating Session sink"
    );
    assert_eq!(targets[0].original, "./src/main.rs:12:3");
    assert_eq!(targets[0].path, std::path::PathBuf::from("./src/main.rs"));
    assert_eq!(targets[0].line, Some(12));
    assert_eq!(targets[0].column, Some(3));
    assert!(document.same_document(&rendered_output_document(&panel, cx)));
    assert_eq!(document.source().as_ref(), body);
}

#[gpui_kit::test]
fn retained_markdown_image_uses_session_loader_and_preserves_source(cx: &mut TestAppContext) {
    let body = "![preview](./shot.png)\n";
    let (panel, _, cx) = setup(cx, body);
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
        1200,
        600,
        image::Rgba([255, 0, 0, 255]),
    ))
    .write_to(&mut bytes, image::ImageFormat::Png)
    .unwrap();
    let bytes: std::sync::Arc<[u8]> = bytes.into_inner().into();
    let calls = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let opened = calls.clone();
    panel.update(cx, |panel, cx| {
        panel.set_file_open_sink(std::sync::Arc::new(move |target, _, _| {
            opened.lock().unwrap().push(target.original.clone());
            true
        }));
        panel.set_file_image_loader(Some(octarium_ui_text::image::ImageLoader::new(
            move |path| {
                assert_eq!(path, std::path::Path::new("./shot.png"));
                Ok(bytes.clone())
            },
        )));
        cx.notify();
    });
    draw(cx);
    cx.update(|window, cx| {
        let image = window.find("markdown-image-0");
        assert!(image.visible());
        assert!(image.bounds().size.width > px(0.));
        assert!(image.bounds().size.width <= px(760.));
        // Expanded tool Output is a local scroll viewport. Its tall image can
        // have an offscreen center; activate the actually visible leading edge.
        window.click_at("markdown-image-0", point(px(12.), px(12.)), cx);
    });
    assert_eq!(*calls.lock().unwrap(), vec!["./shot.png"]);
    assert_eq!(rendered_output_document(&panel, cx).source().as_ref(), body);
}

#[gpui_kit::test]
fn unrelated_background_refresh_retains_the_mounted_output_request(cx: &mut TestAppContext) {
    let body = source();
    let (mut source, panel, key, cx) = setup_with_source(cx, &body);
    let document = rendered_output_document(&panel, cx);
    let resource = panel.read_with(cx, |panel, _| panel.resource.clone());
    source.resource.conversation_mut().timeline.push(
        TimelineItem::Message(normalize_message(
            json!({"role": "assistant", "content": [{"type": "text", "text": "unrelated background refresh"}]}),
        )),
    );
    source.publish(&resource, cx);
    cx.run_until_parked();
    draw(cx);
    let retained = rendered_output_document(&panel, cx);
    assert!(document.same_document(&retained));
    assert_eq!(document.key(), retained.key());
    assert_eq!(retained.source().as_ref(), body);
    assert!(output_bounds(&key, cx).size.height > viewport(&panel, cx).size.height);
    cx.update(|window, cx| {
        window.click(format!("{key}-payload-1-0-copy-control"), cx);
        assert_eq!(
            cx.read_from_clipboard().unwrap().text().as_deref(),
            Some(body.as_str())
        );
    });
}

#[gpui_kit::test]
fn expanded_plain_read_range_drag_copies_selected_bytes(cx: &mut TestAppContext) {
    let body = source();
    let (panel, key, cx) = setup(cx, &body);
    let selected = drag_visible_text(&panel, &key, &body, cx);
    sentinel(cx);
    cx.simulate_keystrokes(COPY);
    draw(cx);
    assert_eq!(
        clipboard(cx),
        selected,
        "production Copy must route the ordinary mouse range"
    );
    assert!(panel.read_with(cx, |panel, cx| panel.resource.read(cx).is_expanded(&key)));
}

#[gpui_kit::test]
fn composer_desktop_select_all_copies_draft_without_body_selection(cx: &mut TestAppContext) {
    let body = source();
    let (panel, key, cx) = setup(cx, &body);
    let selected = drag_visible_text(&panel, &key, &body, cx);
    assert!(!selected.is_empty());
    let composer = cx.update(|window, _| window.find("session-composer-column").bounds());
    // The textarea occupies the top of the real composer frame, above its toolbar.
    cx.simulate_click(
        point(composer.left() + px(24.), composer.top() + px(24.)),
        Default::default(),
    );
    draw(cx);
    assert!(cx.update(|window, cx| panel.read(cx).composer_focus_handle(cx).is_focused(window)));
    sentinel(cx);
    cx.simulate_keystrokes(SELECT_ALL);
    draw(cx);
    cx.simulate_keystrokes(COPY);
    draw(cx);
    assert_eq!(clipboard(cx), DRAFT);
    assert!(
        cx.update(TextSelection::selected_text).is_empty(),
        "composer keys must leave transcript unselected"
    );
    assert_eq!(
        panel.read_with(cx, |panel, cx| panel
            .composer_state
            .composer
            .read(cx)
            .value()
            .to_string()),
        DRAFT
    );
    assert!(panel.read_with(cx, |panel, cx| panel.resource.read(cx).is_expanded(&key)));
}

#[gpui_kit::test]
fn desktop_full_selection_survives_outer_scroll_and_reflow_then_returns_to_range_copy(
    cx: &mut TestAppContext,
) {
    let full_source = source();
    let body = full_source.split_once("row 0096").unwrap().0.replace(
        "complete plain output",
        "complete plain output with enough additional words to force narrow wrapping",
    );
    let (panel, key, cx) = setup(cx, &body);
    let output = output_bounds(&key, cx);
    let document = rendered_output_document(&panel, cx);
    assert_eq!(document.source().as_ref(), body);
    let visible = viewport(&panel, cx);
    assert!(output.size.height > visible.size.height * 2.);
    let position = point(
        output.left() + px(20.),
        output.top() + crate::theme::typography::BODY_SMALL.line_height * 1.5,
    );
    assert!(visible.contains(&position));
    cx.simulate_click(position, Default::default());
    draw(cx);
    cx.simulate_keystrokes(SELECT_ALL);
    draw(cx);
    assert_eq!(cx.update(TextSelection::selected_text), body);
    let wide = output_bounds(&key, cx);
    cx.simulate_resize(size(px(480.), px(700.)));
    draw(cx);
    let narrow = output_bounds(&key, cx);
    assert!(
        narrow.size.height > wide.size.height,
        "resize must reflow complete Output: wide={wide:?}, narrow={narrow:?}"
    );
    let visible = viewport(&panel, cx);
    cx.simulate_event(gpui_kit::ScrollEvent {
        position: visible.center(),
        delta: gpui_kit::ScrollDelta::Pixels(point(px(0.), px(-120.))),
        ..Default::default()
    });
    draw(cx);
    assert!(output_bounds(&key, cx).top() < wide.top());
    sentinel(cx);
    cx.simulate_keystrokes(COPY);
    draw(cx);
    assert_eq!(
        clipboard(cx),
        body,
        "Copy after reflow needs no reselection"
    );
    assert_eq!(cx.update(TextSelection::selected_text), body);

    // A new pointer range must clear participant-local SelectAll and use the
    // current geometry after both the origin and wrapping have changed.
    let visible = viewport(&panel, cx);
    let mut selected = String::new();
    let output = output_bounds(&key, cx);
    let line_height = crate::theme::typography::BODY_SMALL.line_height;
    let first_line = ((visible.top() - output.top()) / line_height)
        .ceil()
        .max(0.);
    for row in 0..12 {
        let from = point(
            output.left() + px(20.),
            output.top() + line_height * (first_line + row as f32 + 0.5),
        );
        let to = from + point(px(82.), px(0.));
        cx.simulate_mouse_down(from, MouseButton::Left, Default::default());
        cx.simulate_mouse_move(to, Some(MouseButton::Left), Default::default());
        cx.simulate_mouse_up(to, MouseButton::Left, Default::default());
        draw(cx);
        selected = cx.update(TextSelection::selected_text);
        if !selected.is_empty() && selected.len() < body.len() {
            break;
        }
    }
    assert!(!selected.is_empty());
    assert!(selected.len() < body.len() && body.contains(&selected));
    sentinel(cx);
    cx.simulate_keystrokes(COPY);
    draw(cx);
    assert_eq!(clipboard(cx), selected);
    let retained = rendered_output_document(&panel, cx);
    assert!(document.same_document(&retained));
    assert_eq!(document.key(), retained.key());
    assert_eq!(retained.source().as_ref(), body);
}

#[gpui_kit::test]
fn markdown_document_select_all_precedes_retained_code_leaf_commands(cx: &mut TestAppContext) {
    let code = "  alpha beta gamma\t中文 😀 e\u{301}  \n".repeat(512);
    let body = format!(" \n```\n{code}```\n\n# Whole document\n\nTrailing prose  \n");
    let (panel, key, cx) = setup(cx, &body);
    let code_bounds = cx.update(|window, _| {
        window
            .find(format!("{key}-payload-1-0-document-markdown-0"))
            .bounds()
    });
    let position = point(code_bounds.left() + px(30.), code_bounds.top() + px(15.));
    assert!(viewport(&panel, cx).contains(&position));
    let to = position + point(px(65.), px(0.));
    cx.simulate_mouse_down(position, MouseButton::Left, Default::default());
    cx.simulate_mouse_move(to, Some(MouseButton::Left), Default::default());
    cx.simulate_mouse_up(to, MouseButton::Left, Default::default());
    draw(cx);
    let selected = cx.update(TextSelection::selected_text);
    assert!(!selected.is_empty() && code.contains(&selected));
    cx.simulate_click(position, Default::default());
    draw(cx);
    sentinel(cx);
    cx.simulate_keystrokes(SELECT_ALL);
    draw(cx);
    cx.simulate_keystrokes(COPY);
    draw(cx);
    assert_eq!(
        clipboard(cx),
        body,
        "Markdown captures the complete original document"
    );
    assert_eq!(cx.update(TextSelection::selected_text), body);
    assert!(panel.read_with(cx, |panel, cx| panel.resource.read(cx).is_expanded(&key)));
}
