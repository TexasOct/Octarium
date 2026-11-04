//! Markdown prose and retained selectable output in transcript rows.
use super::*;

#[gpui_kit::test]
fn expanded_long_plain_read_output_reuses_retained_selectable_text_through_wheels(
    cx: &mut TestAppContext,
) {
    let body = (0..2000)
        .map(|i| format!("line {i}\t  trailing  \n"))
        .collect::<String>();
    let (mut presentation_source, r, p, cx) = setup_source(cx, 0);
    activate(&p, true, cx);
    install_source(
        &mut presentation_source,
        &r,
        long_read_fixture(&body, "notes.txt"),
        cx,
    );
    wheel_to_top(&p, cx);
    draw(&p, cx);
    click(&p, 2, 0, cx);
    draw(&p, cx);
    let document = prepared_output(&p, 2, cx);
    p.update(cx, |panel, _| {
        panel.transcript.rendered_rows.borrow_mut().clear()
    });
    for _ in 0..30 {
        wheel(&p, 48., cx);
    }
    // Cache construction/reuse/paint assertions execute in Text retained_controls
    // and viewport_controls; this half proves the mounted consumer actually renders.
    assert!(document.same_document(&prepared_output(&p, 2, cx)));
    assert_eq!(document.source().as_ref(), body);
    assert!(!p.read_with(cx, |panel, _| {
        panel.transcript.rendered_rows.borrow().is_empty()
    }));
}

#[gpui_kit::test]
fn expanded_long_skill_read_output_reuses_retained_markdown_state_through_wheels(
    cx: &mut TestAppContext,
) {
    let body = include_str!("../../../../tests/fixtures/humanizer-skill.md");
    assert_eq!(
        body.len(),
        28_728,
        "fixture must stay the complete humanizer Skill"
    );
    let (mut presentation_source, r, p, cx) = setup_source(cx, 0);
    activate(&p, true, cx);
    install_source(
        &mut presentation_source,
        &r,
        long_read_fixture(body, "SKILL.md"),
        cx,
    );
    wheel_to_top(&p, cx);
    draw(&p, cx);
    click(&p, 2, 0, cx);
    draw(&p, cx);
    let document = prepared_output(&p, 2, cx);
    let document_id = format!("{}-payload-1-0-document", key(&p, 2, 0, cx));
    let navigation = p.read_with(cx, |p, cx| p.transcript.scroller.read(cx).navigation());
    for _ in 0..20 {
        wheel(&p, 48., cx);
    }
    // Private replacement/comparison/work invariants remain Text-owned.
    assert!(document.same_document(&prepared_output(&p, 2, cx)));
    assert_eq!(document.key(), document_id);
    assert_eq!(document.source().as_ref(), body);
    assert_eq!(
        p.read_with(cx, |p, cx| p.transcript.scroller.read(cx).navigation()),
        navigation + 20
    );
    let copy_skill = |cx: &mut VisualTestContext| {
        let viewport = p.read_with(cx, |p, cx| p.transcript.scroller.read(cx).viewport_bounds());
        let text_point = cx.update(|window, _| {
            gpui_kit::base::test_support::snapshots(window)
                .into_iter()
                .filter(|element| element.visible())
                .filter(|element| {
                    matches!(element.path().last(), Some(gpui_kit::ElementId::Name(id))
                        if id.starts_with(&document_id)
                            && (id.contains("-markdown-") || id.contains("-chunk-")))
                })
                .find_map(|element| {
                    let bounds = element.bounds().intersect(&viewport);
                    (bounds.size.width > gpui_kit::px(0.) && bounds.size.height > gpui_kit::px(0.))
                        .then(|| {
                            bounds.origin
                                + gpui_kit::point(
                                    gpui_kit::px(12.).min(bounds.size.width / 2.),
                                    gpui_kit::px(10.).min(bounds.size.height / 2.),
                                )
                        })
                })
                .expect("the Skill has a visible Markdown chunk to focus")
        });
        cx.simulate_click(text_point, gpui_kit::Modifiers::default());
        draw(&p, cx);
        cx.simulate_keystrokes("cmd-a");
        draw(&p, cx);
        cx.simulate_keystrokes("cmd-c");
        cx.update(|_, cx| {
            cx.read_from_clipboard()
                .and_then(|item| item.text())
                .unwrap_or_default()
        })
    };
    assert_eq!(
        copy_skill(cx),
        body,
        "full Skill source Copy after actual wheels"
    );
    let output_key = key(&p, 2, 0, cx);
    let wide_height = cx.update(|window, _| {
        window
            .within(format!("{output_key}-Output"))
            .find("session-detail-expanded-content")
            .bounds()
            .size
            .height
    });
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(400.), gpui_kit::px(900.)));
    draw(&p, cx);
    let narrow_height = cx.update(|window, _| {
        window
            .within(format!("{output_key}-Output"))
            .find("session-detail-expanded-content")
            .bounds()
            .size
            .height
    });
    assert!(
        narrow_height > wide_height,
        "real narrowed Skill must reflow to a taller full section"
    );
    assert_eq!(copy_skill(cx), body, "full source Copy after width reflow");
    assert!(expanded(&p, 2, 0, cx));
    eprintln!(
        "Skill measured reflow: wide_height={} narrow_height={} copied_bytes={}",
        f32::from(wide_height),
        f32::from(narrow_height),
        body.len()
    );
}

#[gpui_kit::test]
fn expanded_skill_measures_remaining_full_document_traversal(cx: &mut TestAppContext) {
    let body = include_str!("../../../../tests/fixtures/humanizer-skill.md");
    let (mut presentation_source, r, p, cx) = setup_source(cx, 0);
    activate(&p, true, cx);
    let mut mounted_measurements = Vec::new();
    for repeats in [1, 3] {
        let source = body.repeat(repeats);
        install_source(
            &mut presentation_source,
            &r,
            long_read_fixture(&source, "SKILL.md"),
            cx,
        );
        p.update(cx, |panel, cx| {
            panel
                .transcript
                .scroller
                .update(cx, |state, cx| state.scroll_to_end(cx))
        });
        draw(&p, cx);
        wheel_to_top(&p, cx);
        draw(&p, cx);
        if !expanded(&p, 2, 0, cx) {
            click(&p, 2, 0, cx);
            draw(&p, cx);
        }
        let document = prepared_output(&p, 2, cx);
        for _ in 0..20 {
            wheel(&p, -24., cx);
        }
        assert!(document.same_document(&prepared_output(&p, 2, cx)));
        assert_eq!(document.source().as_ref(), source);
        // Exact private replacement equality and 1x/3x, twenty-wheel visit
        // inequality execute in Text's production Skill request control (126).
        // Text's private chunk controls preserve the original render-visit bound.
        // Here measure actual mounted visible chunks for both complete sources.
        let visited = cx.update(|window, _| {
            gpui_kit::base::test_support::snapshots(window).into_iter()
                .filter(|element| element.visible())
                .filter(|element| matches!(element.path().last(), Some(gpui_kit::ElementId::Name(id))
                    if id.starts_with(document.key()) && (id.contains("-chunk-") || id.contains("-markdown-"))))
                .count()
        });
        assert!(visited > 0, "actual visible provider chunks must paint");
        mounted_measurements.push(visited);
        eprintln!(
            "mounted Markdown: complete_skill_repetitions={repeats} body_bytes={} wheel_events=20 visible_provider_chunks={visited}",
            source.len()
        );
    }
    assert!(
        mounted_measurements[1] < mounted_measurements[0] * 2,
        "mounted visible chunks must stay bounded as the complete source triples"
    );
}

#[gpui_kit::test]
fn multiple_markdown_code_blocks_copy_independently_through_wheels_and_mutation(
    cx: &mut TestAppContext,
) {
    let (mut presentation_source, r, p, cx) = setup_source(cx, 0);
    let first = "  first 中文\n\twrapped source keeps spaces  ";
    let second = "second 😀\n\n  final tab\t";
    let body = format!("```\n{first}\n```\n\n```\n{second}\n```\n");
    let mut items = long_read_fixture(&body, "blocks.md");
    items.extend((0..80).map(|index| message(&format!("surrounding {index}"))));
    activate(&p, true, cx);
    install_source(&mut presentation_source, &r, items.clone(), cx);
    wheel_to_top(&p, cx);
    draw(&p, cx);
    click(&p, 2, 0, cx);
    draw(&p, cx);
    let copy = |index: usize, cx: &mut VisualTestContext| {
        reveal_child(&p, 2, 0, cx);
        let document = format!("{}-payload-1-0-document", key(&p, 2, 0, cx));
        let leaf =
            cx.update(|window, _| window.find(format!("{document}-markdown-{index}")).bounds());
        p.update(cx, |panel, cx| {
            let projection = panel.transcript.presentation.borrow();
            let row = &projection.rows[projection.source_location(2, 0).unwrap().0];
            let scrolls = panel.transcript.detail_scrolls.borrow();
            let scroll = &scrolls[&row.key];
            let shift = scroll.bounds().center().y - leaf.center().y;
            scroll.set_offset(scroll.offset() + gpui_kit::point(gpui_kit::px(0.), shift));
            cx.notify();
        });
        draw(&p, cx);
        let (bounds, horizontal_inset, vertical_inset) = cx.update(|window, cx| {
            p.read(cx).composer_focus_handle(cx).focus(window, cx);
            // ui-text's private text probe is not compiled in this consumer.
            // Its public code surface uses px_3/py_2: exclude that real rem inset
            // rather than dragging inside decorative padding.
            (
                window.find(format!("{document}-markdown-{index}")).bounds(),
                window.rem_size() * 0.75,
                window.rem_size() * 0.5,
            )
        });
        let start = gpui_kit::point(
            bounds.left() + horizontal_inset + gpui_kit::px(1.),
            bounds.top() + vertical_inset + gpui_kit::px(1.),
        );
        let end = gpui_kit::point(
            bounds.right() - horizontal_inset - gpui_kit::px(1.),
            bounds.bottom() - vertical_inset - gpui_kit::px(1.),
        );
        let visible = p.read_with(cx, |panel, _| {
            let projection = panel.transcript.presentation.borrow();
            panel.transcript.detail_scrolls.borrow()
                [&projection.rows[projection.source_location(2, 0).unwrap().0].key]
                .bounds()
        });
        assert!(
            visible.contains(&start) && visible.contains(&end),
            "copy endpoints must be inside the tool viewport"
        );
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
        draw(&p, cx);
        cx.simulate_keystrokes("cmd-c");
        cx.update(|_, cx| {
            cx.read_from_clipboard()
                .and_then(|item| item.text())
                .unwrap_or_default()
        })
    };
    assert_eq!(copy(0, cx), first);
    assert_eq!(copy(1, cx), second);
    let document = prepared_output(&p, 2, cx);
    for _ in 0..3 {
        wheel(&p, -12., cx);
    }
    assert_eq!(
        cx.update(gpui_kit::base::TextSelection::selected_text),
        second
    );
    assert_eq!(copy(0, cx), first);
    assert_eq!(copy(1, cx), second);
    // Repeated code-leaf construction is asserted by Text's private controls.
    assert!(document.same_document(&prepared_output(&p, 2, cx)));
    let changed = format!("```\nchanged first\n```\n\n```\n{second}\n```\n");
    items[3] = result("long-read", &changed);
    install_source(&mut presentation_source, &r, items, cx);
    p.update(cx, |panel, cx| {
        panel
            .transcript
            .scroller
            .update(cx, |state, cx| state.scroll_to_end(cx))
    });
    draw(&p, cx);
    wheel_to_top(&p, cx);
    draw(&p, cx);
    if !expanded(&p, 2, 0, cx) {
        click(&p, 2, 0, cx);
        draw(&p, cx);
    }
    assert_eq!(copy(0, cx), "changed first");
    assert_eq!(copy(1, cx), second);
}

#[gpui_kit::test]
fn prose_and_plain_output_render_markdown_structure(cx: &mut TestAppContext) {
    let (mut presentation_source, r, p, cx) = setup_source(cx, 0);
    activate(&p, true, cx);
    install_source(
        &mut presentation_source,
        &r,
        vec![
            TimelineItem::Message(NormalizedMessage::new(
                MessageRole::Assistant,
                vec![ContentBlock::Text(
                    "## Result\n\n- first item\n- second item\n\n```rust\nlet value = 1;\n```"
                        .into(),
                )],
                json!({"role":"assistant"}),
            )),
            result(
                "missing",
                "### Output\n\n- rendered item\n\n```\nraw block\n```",
            ),
        ],
        cx,
    );
    draw(&p, cx);
    let output_display = key(&p, 1, 0, cx);
    cx.update(|w, cx| {
        let prose = w.within("session-row-0");
        assert_eq!(
            prose.find("session-message-prose-markdown-0").label(),
            Some("Result")
        );
        assert_eq!(
            prose.find("session-markdown-list-item-0").label(),
            Some("first item")
        );
        assert_eq!(
            prose.find("session-message-prose-markdown-2").label(),
            Some("let value = 1;")
        );

        w.click(format!("{output_display}-header"), cx);
    });
    draw(&p, cx);
    cx.update(|w, _| {
        let output = w.within("session-row-1");
        assert_eq!(
            output.find("session-markdown-list-item-0").label(),
            Some("rendered item")
        );
        assert_eq!(
            output
                .find(format!("{output_display}-payload-0-0-document-markdown-2"))
                .label(),
            Some("raw block")
        );
    });
}

#[gpui_kit::test]
fn wide_markdown_table_stays_inside_the_reading_column(cx: &mut TestAppContext) {
    let (mut presentation_source, r, p, cx) = setup_source(cx, 0);
    activate(&p, true, cx);
    // One cell holds an unbreakable token wider than the column, and the prose
    // around the table must still wrap at the column rather than at the table.
    let long = "/Users/someone/Workspace/a-very-long-project-name/crates/ui/src/ui/sessions/panel/markdown.rs";
    let source = format!(
        "布局说明见下表：\n\n| 目录 | 角色 | 对应实验 |\n|---|---|---|\n| mr/ | MapReduce coordinator / worker / rpc | Lab 1 |\n| main/ | 多个独立入口 {long} | Lab 1 及历史入口 |\n| models1/ | kv.go, KV 语义模型 | Lab 2 |\n\n这一段文字应该按阅读列换行，而不是被上面的表格撑宽，因为表格的轨道宽度不应该参与文档的宽度测量。"
    );
    let table_span = source.find('|').expect("table start");
    install_source(
        &mut presentation_source,
        &r,
        vec![TimelineItem::Message(NormalizedMessage::new(
            MessageRole::Assistant,
            vec![ContentBlock::Text(source)],
            json!({"role":"assistant"}),
        ))],
        cx,
    );
    for width in [1200., 360.] {
        cx.simulate_resize(gpui_kit::size(
            gpui_kit::px(width * 2.),
            gpui_kit::px(1600.),
        ));
        draw(&p, cx);
        cx.update(|w, _| {
            let column = w.find("session-reading-column-0").bounds();
            let markdown = w.find("session-message-prose").bounds();
            // The render area is the bounded row width, not a fit-content one, so
            // the table wraps inside it instead of measuring the document wider.
            let bounded = column.size.width - crate::theme::sizing::STREAM_CONTENT_INSET * 2.;
            assert_eq!(
                markdown.size.width, bounded,
                "window {width}: the Markdown render area must be the bounded row width"
            );
            assert!(
                w.try_find(("table", table_span)).is_none()
                    || w.find(("table", table_span)).bounds().size.width <= bounded,
                "window {width}: the table block measures wider than its render area"
            );
            assert!(
                markdown.size.width <= crate::theme::sizing::SESSION_CONTENT_MAX_WIDTH,
                "window {width}: markdown root measured {:?} wide, column {:?}",
                markdown.size,
                column.size
            );
            assert!(
                markdown.right() <= column.right() + gpui_kit::px(1.),
                "window {width}: markdown right {:?} passes the column right {:?}",
                markdown.right(),
                column.right()
            );
        });
    }
}
