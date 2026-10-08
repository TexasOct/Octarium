//! Adversarial public layout probes across retained constraint changes.
use super::Payload;
use gpui_kit::base::TextSelectionHandle;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AppContext as _, AvailableSpace, Bounds, Context, Element as _, IntoElement,
    ParentElement as _, Render, SharedString, StyledText, TestAppContext, Window, canvas, div,
    size,
};
use std::{cell::Cell, rc::Rc};

struct Probe(Rc<Cell<bool>>);
impl Render for Probe {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let completed = self.0.clone();
        div().child(canvas(
            move |_, window, cx| {
                if completed.replace(true) {
                    return;
                }
                let source: SharedString = "office ffi 中文 😀 wrapped words ".repeat(40).into();
                let mut handle = TextSelectionHandle::new(source.clone(), cx);
                let mut payload = Payload::new(
                    "constraint-probe".into(),
                    handle.clone(),
                    source.clone(),
                    window.text_style(),
                    window,
                );
                // A cached definite width followed by an intrinsic question
                // must still expose complete current geometry. Revisit both
                // keys to exercise verified-width and measurement caching.
                for width in [Some(93.625), None, Some(243.375), Some(93.625), None] {
                    let available = size(
                        width.map_or(AvailableSpace::MaxContent, |w| {
                            AvailableSpace::Definite(gpui_kit::px(w))
                        }),
                        AvailableSpace::MaxContent,
                    );
                    let layout = payload.request_layout(None, None, window, cx);
                    window.compute_layout(layout, available, cx);
                    let bounds = window.layout_bounds(layout);
                    let mut stock = StyledText::new(source.clone());
                    let (stock_layout, ()) = stock.request_layout(None, None, window, cx);
                    window.compute_layout(stock_layout, available, cx);
                    let expected = window.layout_bounds(stock_layout);
                    assert_eq!(bounds.size, expected.size, "outer extent for {width:?}");
                    let frame = payload.prepaint(None, None, bounds, &mut handle, window, cx);
                    assert!(
                        !frame.fallback,
                        "supported geometry must match for {width:?}"
                    );
                    stock.prepaint(
                        None,
                        None,
                        Bounds::new(bounds.origin, expected.size),
                        &mut (),
                        window,
                        cx,
                    );
                    assert_eq!(
                        payload.styled.layout().line_height(),
                        stock.layout().line_height()
                    );
                    for byte in [0, source.len() / 2, source.len()] {
                        if source.is_char_boundary(byte) {
                            assert_eq!(
                                payload.styled.layout().position_for_index(byte),
                                stock.layout().position_for_index(byte),
                                "current complete selection geometry for {width:?} byte {byte}"
                            );
                        }
                    }
                }
            },
            |_, (), _, _| {},
        ))
    }
}

#[gpui_kit::test]
fn definite_intrinsic_and_revisited_constraints_keep_complete_current_geometry(
    cx: &mut TestAppContext,
) {
    crate::ui::test_support::app::init_themed_app(cx);
    let completed = Rc::new(Cell::new(false));
    let observed = completed.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        gpui_kit::component::Root::new(cx.new(|_| Probe(completed)), window, cx)
    });
    cx.update(|window, cx| window.render_frame(cx));
    assert!(observed.get(), "public probes ran during actual prepaint");
}
