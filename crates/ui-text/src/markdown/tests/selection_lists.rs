use gpui_kit::{Bounds, Pixels};

use super::*;

fn glyphs(cx: &mut VisualTestContext) -> Vec<Bounds<Pixels>> {
    cx.update(|window, _| {
        let scale = window.scale_factor();
        let mut glyphs: Vec<_> = window
            .painted_quads()
            .into_iter()
            .filter(|quad| {
                quad.background.as_solid() == Some(gpui_kit::rgb(TEXT_BACKGROUND).into())
            })
            .map(|quad| {
                Bounds::new(
                    point(
                        px(quad.bounds.left().as_f32() / scale),
                        px(quad.bounds.top().as_f32() / scale),
                    ),
                    gpui_kit::size(
                        px(quad.bounds.size.width.as_f32() / scale),
                        px(quad.bounds.size.height.as_f32() / scale),
                    ),
                )
            })
            .collect();
        glyphs.sort_by(|a, b| {
            a.top()
                .partial_cmp(&b.top())
                .unwrap()
                .then(a.left().partial_cmp(&b.left()).unwrap())
        });
        glyphs
    })
}

fn assert_list_selected(lines: &[Bounds<Pixels>], cx: &mut VisualTestContext) {
    assert_list_highlight(lines, true, cx);
}

fn assert_list_highlight(lines: &[Bounds<Pixels>], selected: bool, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        let scale = window.scale_factor();
        let color = crate::theme::MaterialTokens::current(cx)
            .primary
            .alpha(0.22);
        let quads = window.painted_quads();
        for line in lines {
            // Observe inside the actual list text, not its bullet/wrapper.
            let sample = line.origin + point(px(4.), line.size.height / 2.);
            let contains = |bounds: Bounds<gpui_kit::ScaledPixels>| {
                bounds.left().as_f32() <= sample.x.as_f32() * scale
                    && bounds.right().as_f32() > sample.x.as_f32() * scale
                    && bounds.top().as_f32() <= sample.y.as_f32() * scale
                    && bounds.bottom().as_f32() > sample.y.as_f32() * scale
            };
            assert_eq!(
                quads.iter().any(|q| q.background.as_solid() == Some(color)
                    && contains(q.bounds)
                    && contains(q.content_mask.bounds)),
                selected,
                "list selection fill at {sample:?}"
            );
        }
    });
}

#[gpui_kit::test]
fn unordered_list_text_highlights_when_selected_between_surrounding_paragraphs(
    cx: &mut TestAppContext,
) {
    let source = "before paragraph\n\n- **Octarium + Pi + CC Switch**: provider tools\n- **Octarium + Pi + Magpie**: task models\n\nafter paragraph";
    let (h, cx) = setup(cx, source, 700.);
    production(&h, cx);
    for appearance in [
        crate::theme::AppearancePreference::Light,
        crate::theme::AppearancePreference::Dark,
    ] {
        cx.update(|window, cx| {
            crate::theme::apply_theme(crate::theme::ThemePreset::Teal, appearance, window, cx)
        });
        draw(cx);
        let rows: Vec<_> = glyphs(cx)
            .into_iter()
            .filter(|bounds| bounds.size.width > px(50.))
            .collect();
        assert_eq!(
            rows.len(),
            4,
            "fixture must expose two paragraphs and two list text rows: {rows:?}"
        );
        cx.update(|window, cx| {
            window.drag(
                rows[0].origin + point(px(0.), rows[0].size.height / 2.),
                rows[3].origin + point(rows[3].size.width, rows[3].size.height / 2.),
                cx,
            )
        });
        draw(cx);
        assert_list_selected(&rows[1..3], cx);
        cx.simulate_keystrokes("cmd-c");
        assert_eq!(
            cx.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text())),
            Some(source.into())
        );
        cx.update(|window, cx| window.click_at("probe", point(px(2.), px(2.)), cx));
        draw(cx);
        assert_list_highlight(&rows[1..3], false, cx);
    }
}

#[gpui_kit::test]
fn screenshot_wrapped_list_text_highlights_in_chunked_document_select_all(cx: &mut TestAppContext) {
    let source = format!(
        "也确认了两个管理器注册的 URL scheme。目前只证明已安装、入口存在。\n\n下一步最值得做的是两条独立试验：\n\n- **Octarium + Pi + CC Switch**：验证 provider 添加、明确选择、工具交互、中断和历史重开。\n- **Octarium + Pi + Magpie**：验证同样的任务，再补网关中断、路由确认和模型变更。\n\n一次只跑一条，保留回退方案。\n\n{}",
        "later paragraph\n\n".repeat(48)
    );
    let (h, cx) = setup(cx, &source, 400.);
    production(&h, cx);
    let lists = cx.update(|window, _| {
        [
            window.find("session-markdown-list-item-0").bounds(),
            window.find("session-markdown-list-item-1").bounds(),
        ]
    });
    let runs: Vec<_> = glyphs(cx)
        .into_iter()
        .filter(|bounds| {
            lists.iter().any(|list| list.contains(&bounds.center())) && bounds.size.width > px(12.)
        })
        .collect();
    assert!(
        runs.len() >= 4,
        "narrow list must wrap across actual text lines"
    );
    assert_eq!(copy_production_at(point(px(10.), px(10.)), cx), source);
    assert_list_selected(&runs, cx);
}

#[gpui_kit::test]
fn inherited_selection_covers_nested_and_inline_code_list_text(cx: &mut TestAppContext) {
    let source = "before paragraph\n\n- **outer** `code` text\n  - nested **inner** text\n- second list line\n\nafter paragraph";
    let (h, cx) = setup(cx, source, 400.);
    production(&h, cx);
    let lists = cx.update(|window, _| {
        [
            window.find("session-markdown-list-item-0").bounds(),
            window.find("session-markdown-list-item-1").bounds(),
        ]
    });
    let all = glyphs(cx);
    let runs: Vec<_> = all
        .iter()
        .filter(|bounds| {
            lists.iter().any(|list| list.contains(&bounds.center())) && bounds.size.width > px(12.)
        })
        .copied()
        .collect();
    assert!(
        runs.len() >= 4,
        "ordinary, nested and inline code text must be observed"
    );
    let first = all[0];
    let last = *all.last().unwrap();
    cx.update(|window, cx| {
        window.drag(
            first.origin + point(px(0.), first.size.height / 2.),
            last.origin + point(last.size.width, last.size.height / 2.),
            cx,
        )
    });
    draw(cx);
    assert_list_selected(&runs, cx);
    assert_eq!(copy_production_at(first.center(), cx), source);
    assert_list_selected(&runs, cx);
}

#[gpui_kit::test]
fn unordered_list_text_highlights_for_document_select_all(cx: &mut TestAppContext) {
    let source = "before paragraph\n\n- **Octarium + Pi + CC Switch**: provider tools\n- **Octarium + Pi + Magpie**: task models\n\nafter paragraph";
    let (h, cx) = setup(cx, source, 700.);
    production(&h, cx);
    let rows: Vec<_> = glyphs(cx)
        .into_iter()
        .filter(|bounds| bounds.size.width > px(50.))
        .collect();
    assert_eq!(rows.len(), 4);
    assert_eq!(copy_production_at(rows[0].center(), cx), source);
    assert_list_selected(&rows[1..3], cx);
    // Replacing the body with the same visual byte count must retire the
    // previous selection; a new rendered revision may need a new highlight.
    replace(&h, &source.replace("CC Switch", "AA Switch"), cx);
    draw(cx);
    assert_list_highlight(&rows[1..3], false, cx);
    assert_eq!(
        copy_production_at(rows[0].center(), cx),
        source.replace("CC Switch", "AA Switch")
    );
    assert_list_selected(&rows[1..3], cx);
}
