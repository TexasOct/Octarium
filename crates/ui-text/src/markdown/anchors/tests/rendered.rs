//! Rendered preview anchor jumps across virtualized chunks and their fallbacks.
use gpui_kit::{Context, Render, TestAppContext, test::TestWindowExt as _};

use super::super::*;
struct Preview {
    source: SharedString,
    scroll: gpui_kit::ScrollHandle,
    opened: Arc<Mutex<Vec<String>>>,
}
impl Render for Preview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let opened = self.opened.clone();
        div()
            .id("viewport")
            .test_support()
            .w(px(400.))
            .h(px(200.))
            .mt(px(80.))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .child(render_preview_shared(
                "preview",
                self.source.clone(),
                &theme::MaterialTokens::current(cx),
                "Menlo".into(),
                Some(FileOpenHost {
                    label: "Open file".into(),
                    anchor: None,
                    images: None,
                    open: Arc::new(move |target, _, _| {
                        opened.lock().unwrap().push(target.original.clone());
                        true
                    }),
                }),
                self.scroll.clone(),
            ))
    }
}
#[gpui_kit::test]
fn preview_anchor_scrolls_to_heading_across_virtualized_chunks(cx: &mut TestAppContext) {
    check_anchor(cx, 170, "destination", "# Destination", false);
}
#[gpui_kit::test]
fn preview_anchor_scrolls_to_heading_in_single_chunk(cx: &mut TestAppContext) {
    check_anchor(cx, 4, "destination", "# Destination", false);
}
#[gpui_kit::test]
fn preview_chinese_encoded_anchor_scrolls_across_chunks(cx: &mut TestAppContext) {
    check_anchor(
        cx,
        170,
        "%E4%B8%AD%E6%96%87-%E6%A0%87%E9%A2%98",
        "# 中文 标题",
        false,
    );
}
#[gpui_kit::test]
fn preview_encoded_anchor_scrolls_to_list_heading(cx: &mut TestAppContext) {
    check_anchor(
        cx,
        4,
        "%E4%B8%AD%E6%96%87-%E6%A0%87%E9%A2%98",
        "- # 中文 标题",
        true,
    );
}
#[gpui_kit::test]
fn preview_encoded_anchor_scrolls_to_nested_list_heading_across_chunks(cx: &mut TestAppContext) {
    check_anchor(
        cx,
        170,
        "%E4%B8%AD%E6%96%87-%E6%A0%87%E9%A2%98",
        "- parent\n  - # 中文 标题",
        true,
    );
}
fn check_anchor(cx: &mut TestAppContext, count: usize, fragment: &str, heading: &str, list: bool) {
    crate::init_themed_app(cx);
    let output = std::rc::Rc::new(std::cell::RefCell::new(None));
    let capture = output.clone();
    let source = format!(
        "[Jump](#{fragment})\n\n{}\n{heading}\n\n{}",
        "paragraph words\n\n".repeat(count),
        "tail\n\n".repeat(if count > 4 { 20 } else { 3 })
    );
    let ranges = document_plan(&source).1;
    let target = source.find("# ").unwrap();
    let chunk = ranges
        .iter()
        .position(|range| range.contains(&target))
        .unwrap();
    let chunk_source = &source[ranges[chunk].clone()];
    let ast = ::markdown::to_mdast(chunk_source, &::markdown::ParseOptions::gfm()).unwrap();
    let heading_id = if list {
        format!("list-heading-{}", target - ranges[chunk].start)
    } else {
        let ordinal = ast
            .children()
            .unwrap()
            .iter()
            .position(|node| matches!(node, Node::Heading(_)))
            .unwrap();
        if chunk == 0 {
            format!("preview-markdown-{ordinal}")
        } else {
            format!("preview-chunk-{chunk}-markdown-{ordinal}")
        }
    };
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|_| Preview {
            source: source.into(),
            scroll: gpui_kit::ScrollHandle::new(),
            opened: Default::default(),
        });
        capture.replace(Some(view.clone()));
        gpui_kit::component::Root::new(view, window, cx)
    });
    let view = output.borrow().clone().unwrap();
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    cx.simulate_click(
        gpui_kit::point(px(12.), px(90.)),
        gpui_kit::Modifiers::default(),
    );
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    view.read_with(cx, |view, _| {
        assert!(
            view.scroll.offset().y < px(-100.),
            "anchor did not scroll: {:?}",
            view.scroll.offset()
        );
        assert!(view.opened.lock().unwrap().is_empty());
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        let heading = window.find(heading_id).bounds();
        let viewport = window.find("viewport").bounds();
        assert!(
            heading.top() >= viewport.top() - px(1.) && heading.bottom() <= viewport.bottom(),
            "heading {heading:?} outside viewport {viewport:?}"
        );
    });
    if ranges.len() > 1 {
        let geometry = chunk_geometry_for("preview").unwrap();
        assert_eq!(geometry.heights.len(), ranges.len());
    }
}
#[gpui_kit::test]
fn preview_invalid_encoded_fragments_keep_exact_copy_fallback(cx: &mut TestAppContext) {
    crate::init_themed_app(cx);
    for target in [
        "#%",
        "#%2",
        "#%GG",
        "#%FF",
        "#%00",
        "#missing",
        "other.md#heading",
    ] {
        let opened = Arc::new(Mutex::new(Vec::new()));
        let requests = opened.clone();
        let (_, cx) = cx.add_window_view(|window, cx| {
            let view = cx.new(|_| Preview {
                source: format!("[Jump]({target})\n\n# Heading").into(),
                scroll: gpui_kit::ScrollHandle::new(),
                opened: requests,
            });
            gpui_kit::component::Root::new(view, window, cx)
        });
        cx.run_until_parked();
        cx.update(|window, cx| window.render_frame(cx));
        cx.simulate_click(
            gpui_kit::point(px(12.), px(90.)),
            gpui_kit::Modifiers::default(),
        );
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.render_frame(cx);
            assert_eq!(window.find("markdown-link-target").label(), Some(target));
            window.click("markdown-copy-target", cx);
        });
        assert_eq!(
            cx.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text())),
            Some(target.to_owned())
        );
        assert!(opened.lock().unwrap().is_empty());
        assert!(cx.opened_url().is_none());
    }
}
#[gpui_kit::test]
fn preview_local_links_use_host_and_web_links_use_browser(cx: &mut TestAppContext) {
    crate::init_themed_app(cx);
    let opened = Arc::new(Mutex::new(Vec::new()));
    let requests = opened.clone();
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|_| Preview {
            source: "[Local](../other.md)\n\n[Web](https://example.com)".into(),
            scroll: gpui_kit::ScrollHandle::new(),
            opened: requests,
        });
        gpui_kit::component::Root::new(view, window, cx)
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    cx.simulate_click(
        gpui_kit::point(px(12.), px(90.)),
        gpui_kit::Modifiers::default(),
    );
    assert_eq!(*opened.lock().unwrap(), vec!["../other.md"]);
    cx.simulate_click(
        gpui_kit::point(px(12.), px(130.)),
        gpui_kit::Modifiers::default(),
    );
    assert_eq!(cx.opened_url(), Some("https://example.com".into()));
}
