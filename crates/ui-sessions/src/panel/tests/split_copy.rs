//! Real sibling panel mounts, deliberately without test-owned ID namespaces.
use gpui_kit::{component::Root, point, px, size};

use super::*;

struct Split(Vec<Entity<SessionPanel>>);
impl Render for Split {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().h_flex().children(
            self.0
                .iter()
                .map(|panel| div().w_1_2().h_full().child(panel.clone())),
        )
    }
}

#[gpui_kit::test]
fn split_panels_do_not_share_same_row_markdown_selection_or_copy(cx: &mut TestAppContext) {
    crate::test_support::app::init_sessions_app(cx);
    let mut panels = Vec::new();
    let (_, cx) = cx.add_window_view(|window, cx| {
        for text in ["# alpha", "# bravo"] {
            let mut summary = summary(text);
            summary.id = SessionId::new(text);
            let resource = cx.new(|_| SessionResource::new(summary));
            let mut source = crate::resource::fixture::PresentationSource::new(
                resource.read(cx).summary().clone(),
            );
            source.resource.conversation_mut().timeline = vec![message(&format!(
                "{text}\n\n```text\ncode\n```\n\nlast\n\n- list selection"
            ))];
            source.publish(&resource, cx);
            panels.push(cx.new(|cx| {
                SessionPanel::new(resource.read(cx).session_id().clone(), resource, window, cx)
            }));
        }
        Root::new(cx.new(|_| Split(panels.clone())), window, cx)
    });
    cx.simulate_resize(size(px(1000.), px(700.)));
    for panel in &panels {
        activate(panel, true, cx);
    }
    for _ in 0..6 {
        render_frame(cx);
        cx.run_until_parked();
    }
    // Crossing independent rich/code participants used to expand the selection
    // by window Y coordinates into the neighboring pane's same rows.
    for (left, right) in [(40., 105.), (540., 605.)] {
        cx.update(|window, cx| {
            window.drag(point(px(left), px(18.)), point(px(right), px(185.)), cx)
        });
        for _ in 0..3 {
            render_frame(cx);
            cx.run_until_parked();
        }
        cx.update(|window, cx| {
            let color = crate::theme::MaterialTokens::current(cx)
                .primary
                .alpha(0.22);
            let scale = window.scale_factor();
            let selected: Vec<_> = window
                .painted_quads()
                .into_iter()
                .filter(|q| q.background.as_solid() == Some(color))
                .collect();
            let text = gpui_kit::base::TextSelection::selected_text(window, cx);
            assert!(text.contains(if left < 500. { "alpha" } else { "bravo" }));
            assert!(!text.contains(if left < 500. { "bravo" } else { "alpha" }));
            assert!(!selected.is_empty(), "drag must paint selection");
            for quad in selected {
                let x = quad.bounds.left().as_f32() / scale;
                assert_eq!(
                    x < 500.,
                    left < 500.,
                    "selection leaked into sibling: {quad:?}"
                );
            }
        });
    }
    for (x, expected) in [(38., "# alpha"), (538., "# bravo"), (38., "# alpha")] {
        cx.simulate_click(point(px(x), px(18.)), gpui_kit::Modifiers::default());
        cx.simulate_keystrokes("cmd-a");
        for _ in 0..4 {
            render_frame(cx);
            cx.run_until_parked();
        }
        cx.update(|window, cx| {
            let color = crate::theme::MaterialTokens::current(cx)
                .primary
                .alpha(0.22);
            let scale = window.scale_factor();
            for quad in window
                .painted_quads()
                .into_iter()
                .filter(|quad| quad.background.as_solid() == Some(color))
            {
                assert_eq!(
                    quad.bounds.left().as_f32() / scale < 500.,
                    x < 500.,
                    "list highlight must clear in previous pane"
                );
            }
        });
        cx.simulate_keystrokes("cmd-c");
        assert_eq!(
            cx.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text())),
            Some(format!(
                "{expected}\n\n```text\ncode\n```\n\nlast\n\n- list selection"
            ))
        );
    }
}
