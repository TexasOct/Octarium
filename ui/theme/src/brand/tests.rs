use std::collections::HashMap;

use nsh_core::{
    ApproxTextEngine, Color, Core, MountItem, Points, Size,
    canvas::{CanvasOp, Paint},
    element::Root,
};

use super::*;

#[component]
fn MarksFixture() -> impl IntoElement {
    marks()
}

fn marks() -> impl IntoElement {
    view().flex_col().children(
        [Color(0x202020ff), Color(0xf0f0f0ff)]
            .into_iter()
            .flat_map(|ink| {
                [
                    TerminalAgentKind::ClaudeCode,
                    TerminalAgentKind::Codex,
                    TerminalAgentKind::OpenCode,
                    TerminalAgentKind::Pi,
                ]
                .into_iter()
                .map(move |kind| {
                    agent_icon(kind)
                        .text_color(ink)
                        .label(format!("{kind:?}-{ink:?}"))
                })
            }),
    )
}

#[component]
fn ContainedMarksFixture() -> impl IntoElement {
    scroll()
        .w(px(120.0))
        .h(px(200.0))
        .on_scroll(|_: &ScrollEvent| {})
        .label("Brand list")
        .child(marks())
}

#[test]
fn intrinsic_brand_sizes_do_not_create_a_scroll_range() {
    let mut core = Core::new(ApproxTextEngine, Size::new(Points(400.0), Points(400.0)));
    core.mount_root(&Root::new::<ContainedMarksFixture>(|| ()));
    let mut scroll = None;
    for _ in 0..8 {
        core.run_component_tasks();
        if let Some(batch) = core.commit() {
            for item in batch.items {
                if let MountItem::ViewProps { id, props } = item
                    && props.accessibility.label.as_deref() == Some("Brand list")
                {
                    scroll = Some(id);
                }
            }
        }
    }
    let (_, content, viewport, _) = core.scroll_listener(scroll.unwrap()).unwrap();
    assert!(
        content.width.0 <= viewport.width.0,
        "{content:?}, {viewport:?}"
    );
    assert!(
        content.height.0 <= viewport.height.0,
        "{content:?}, {viewport:?}"
    );
}

#[test]
fn official_marks_render_vectors_and_preserve_brand_or_inherited_colors() {
    let mut core = Core::new(ApproxTextEngine, Size::new(Points(400.0), Points(400.0)));
    core.mount_root(&Root::new::<MarksFixture>(|| ()));
    let mut labels = HashMap::new();
    let mut drawings = HashMap::new();
    for _ in 0..8 {
        core.run_component_tasks();
        if let Some(batch) = core.commit() {
            for item in batch.items {
                match item {
                    MountItem::ViewProps { id, props } => {
                        if let Some(label) = props.accessibility.label {
                            labels.insert(label.to_string(), id);
                        }
                    }
                    MountItem::Canvas { id, drawing } => {
                        drawings.insert(id, drawing);
                    }
                    _ => {}
                }
            }
        }
    }
    assert_eq!(labels.len(), 8);
    for ink in [Color(0x202020ff), Color(0xf0f0f0ff)] {
        for (kind, colors) in [
            (TerminalAgentKind::ClaudeCode, vec![Color(0xd97757ff)]),
            (TerminalAgentKind::Codex, vec![ink]),
            (TerminalAgentKind::OpenCode, vec![ink, ink]),
            (
                TerminalAgentKind::Pi,
                vec![Color(0xf09082ff), Color(0x4d9abfff), Color(0xf1be58ff)],
            ),
        ] {
            let id = labels[&format!("{kind:?}-{ink:?}")];
            let ops = &drawings[&id].ops;
            let fills: Vec<_> = ops
                .iter()
                .filter_map(|op| match op {
                    CanvasOp::FillStyle(Paint::Color(color)) => Some(*color),
                    _ => None,
                })
                .collect();
            assert_eq!(fills, colors, "{kind:?} retains its official fills");
            assert_eq!(
                ops.iter()
                    .filter(|op| matches!(op, CanvasOp::Fill(..)))
                    .count(),
                colors.len(),
                "{kind:?} renders real paths rather than a placeholder"
            );
            let bounds = core.measure(id).expect("brand icon bounds");
            assert_eq!(bounds.frame.size.width.0, dimension::ICON);
            assert_eq!(bounds.frame.size.height.0, dimension::ICON);
        }
    }
}

#[test]
fn agent_brand_recognizes_registered_native_and_acp_keys_only() {
    assert_eq!(agent_brand("pi"), Some(TerminalAgentKind::Pi));
    assert_eq!(agent_brand("codex"), Some(TerminalAgentKind::Codex));
    assert_eq!(agent_brand("codex-acp"), Some(TerminalAgentKind::Codex));
    assert_eq!(agent_brand("claude"), Some(TerminalAgentKind::ClaudeCode));
    assert_eq!(
        agent_brand("claude-code"),
        Some(TerminalAgentKind::ClaudeCode)
    );
    assert_eq!(
        agent_brand("claude-acp"),
        Some(TerminalAgentKind::ClaudeCode)
    );
    assert_eq!(agent_brand("opencode"), Some(TerminalAgentKind::OpenCode));
    assert_eq!(
        agent_brand("opencode-acp"),
        Some(TerminalAgentKind::OpenCode)
    );
    assert_eq!(agent_brand("fixture"), None);
    assert_eq!(agent_brand("Codex"), Some(TerminalAgentKind::Codex));
}
