//! Mounted reading-column counterpart of Text's private root/frame width controls.
use super::{activate, message, summary};
use crate::resource::SessionResource;
use crate::theme::MaterialTokens;
use gpui_kit::component::StyledExt as _;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AppContext as _, Bounds, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, Render, Styled as _, TestAppContext, TestSupportExt as _,
    VisualTestContext, Window, div, point, px, rgb, size,
};
use std::{cell::RefCell, rc::Rc};

const MARKER: u32 = 0x20f0b0;

fn mixed_cjk_code() -> String {
    "前面在聊 6.5840 的 Lab 3。`go test -run 3A ./raft1/` 约 13.8s，`-race` 下 `TestManyElections3A` 会报数据竞争，见 raft.go:362-366 与 `votedFor`。".repeat(3)
}

fn run_quads(
    window: &Window,
    region: Bounds<Pixels>,
    roles: &[gpui_kit::Background],
) -> Vec<Bounds<Pixels>> {
    let scale = window.scale_factor();
    let top = region.top().as_f32() * scale;
    let bottom = region.bottom().as_f32() * scale;
    window
        .painted_quads()
        .into_iter()
        .filter(|quad| {
            roles.contains(&quad.background)
                && quad.bounds.top().as_f32() >= top
                && quad.bounds.top().as_f32() < bottom
        })
        .map(|quad| {
            let logical = |value: f32| px(value / scale);
            Bounds {
                origin: point(
                    logical(quad.bounds.left().as_f32()),
                    logical(quad.bounds.top().as_f32()),
                ),
                size: size(
                    logical(quad.bounds.size.width.as_f32()),
                    logical(quad.bounds.size.height.as_f32()),
                ),
            }
        })
        .collect()
}

fn draw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    for _ in 0..4 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
}

struct PanelHost {
    resource: Entity<SessionResource>,
    panel: Option<Entity<super::SessionPanel>>,
    pane_width: f32,
}

impl Render for PanelHost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().h_flex().child(
            div()
                .id("text-layout-pane")
                .test_support()
                .w(px(self.pane_width))
                .h_full()
                .min_w_0()
                .text_bg(rgb(MARKER))
                .children(self.panel.clone()),
        )
    }
}

fn setup_panel(cx: &mut TestAppContext) -> (Entity<PanelHost>, &mut VisualTestContext) {
    crate::test_support::app::init_sessions_app(cx);
    let captured = Rc::new(RefCell::new(None));
    let capture = captured.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let host = cx.new(|cx| PanelHost {
            resource: cx.new(|_| SessionResource::new(summary("Text layout probe"))),
            panel: None,
            pane_width: 1200.,
        });
        *capture.borrow_mut() = Some(host.clone());
        gpui_kit::component::Root::new(host, window, cx)
    });
    let host = captured.borrow_mut().take().expect("panel host mounted");
    let panel = host.update_in(cx, |host, window, cx| {
        let session_id = host.resource.read(cx).session_id().clone();
        let panel =
            cx.new(|cx| super::SessionPanel::new(session_id, host.resource.clone(), window, cx));
        host.panel = Some(panel.clone());
        cx.notify();
        panel
    });
    activate(&panel, true, cx);
    cx.simulate_resize(size(px(2400.), px(2400.)));
    (host, cx)
}

fn set_pane(host: &Entity<PanelHost>, width: f32, cx: &mut VisualTestContext) {
    host.update(cx, |host, cx| {
        host.pane_width = width;
        cx.notify();
    });
    draw(cx);
}

#[gpui_kit::test]
fn panel_prose_text_roots_use_the_reading_column_text_width(cx: &mut TestAppContext) {
    let (host, cx) = setup_panel(cx);
    let resource = host.read_with(cx, |host, _| host.resource.clone());
    let mut source = crate::resource::fixture::PresentationSource::new(
        resource.read_with(cx, |r, _| r.summary().clone()),
    );
    let body = mixed_cjk_code();
    source.resource.conversation_mut().timeline = vec![message(&body)];
    source.publish(&resource, cx);
    let panel = host.read_with(cx, |host, _| host.panel.clone().unwrap());
    let mut document: Option<minipi_text_ui::TextDocument> = None;
    for pane_width in [1200., 912., 640., 470., 360.] {
        set_pane(&host, pane_width, cx);
        draw(cx);
        let prepared = panel.read_with(cx, |panel, _| {
            let projection = panel.transcript.presentation.borrow();
            let (index, _) = projection.source_location(0, 0).unwrap();
            let super::super::presentation::DisplayBody::Prose { blocks, .. } =
                &projection.rows[index].body
            else {
                panic!("prose")
            };
            blocks[0]
                .document
                .prepared()
                .expect("actual mounted provider render request")
        });
        assert_eq!(prepared.source().as_ref(), body);
        if let Some(original) = &document {
            assert!(original.same_document(&prepared));
            assert_eq!(original.key(), prepared.key());
        }
        document = Some(prepared);
        let tokens = cx.update(|_, cx| MaterialTokens::current(cx));
        cx.update(|window, _| {
            let pane = window.find("text-layout-pane").bounds();
            let prose = window.find("session-message-prose").bounds();
            let expected = super::super::layout::ReadingColumn::for_pane(pane.size.width);
            // Provider layout_controls pins nonempty roots and exact root==frame
            // at these five widths. Sessions owns the canonical column constraint.
            let inner = prose.size.width;
            assert!(inner > Pixels::ZERO && prose.size.height > Pixels::ZERO);
            assert!(
                inner <= expected.text_width() + px(1.),
                "pane {pane_width}: text measured {inner:?} past column text width {:?}",
                expected.text_width()
            );
            let quads = run_quads(
                window,
                prose,
                &[
                    gpui_kit::Background::from(rgb(MARKER)),
                    gpui_kit::Background::from(tokens.surface_container_low),
                ],
            );
            assert!(
                !quads.is_empty(),
                "pane {pane_width}: actual text/code runs paint"
            );
            assert!(quads.iter().all(|quad| quad.left() >= prose.left() - px(1.)
                && quad.right() <= prose.right() + px(1.)));
        });
        let prose = cx.update(|window, _| window.find("session-message-prose").bounds());
        cx.simulate_click(prose.origin + point(px(12.), px(10.)), Default::default());
        draw(cx);
        cx.simulate_keystrokes("cmd-a");
        draw(cx);
        cx.simulate_keystrokes("cmd-c");
        assert_eq!(
            cx.update(|_, cx| cx.read_from_clipboard().unwrap().text().unwrap()),
            body
        );
    }
}
