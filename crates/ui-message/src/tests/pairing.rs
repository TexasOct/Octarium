use std::{cell::RefCell, collections::HashMap, rc::Rc};

use gpui_kit::{AppContext as _, Context, IntoElement, Render, TestAppContext, Window, div, px};

use crate::{
    groups::ActivityGroups,
    information::{FrameStamp, RowGeometry},
    presentation::{DisplayKey, Presentation},
    scroller::TranscriptScrollerState,
    stream_owner::TranscriptState,
};

struct EmptyView;
impl Render for EmptyView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

#[gpui_kit::test]
fn same_width_typography_change_retires_old_pairing_and_section_probes(cx: &mut TestAppContext) {
    octarium_test_support::app::init_sessions_app(cx);
    let mut transcript = TranscriptState::new(
        cx.new(|cx| TranscriptScrollerState::new(0, cx)),
        Rc::new(RefCell::new(Presentation::default())),
        Rc::new(RefCell::new(ActivityGroups::default())),
    );
    let (_, cx) = cx.add_window_view(|_, _| EmptyView);
    cx.update(|window, cx| transcript.note_layout_metrics(window, cx));
    let mount = transcript.mount_revision;
    transcript.geometry.borrow_mut().insert(
        DisplayKey(1),
        RowGeometry {
            stamp: FrameStamp {
                revision: 0,
                navigation: 0,
                mount,
            },
            expanded: true,
            bounds: gpui_kit::Bounds::new(
                gpui_kit::point(px(0.), px(0.)),
                gpui_kit::size(px(400.), px(100.)),
            ),
            sections: HashMap::new(),
        },
    );
    cx.update(|window, cx| {
        window.set_rem_size(px(19.));
        transcript.note_layout_metrics(window, cx);
    });
    assert_eq!(transcript.mount_revision, mount + 1);
    assert!(
        transcript.geometry.borrow().is_empty(),
        "old same-width bounds cannot be unioned with new typography"
    );
    cx.update(|window, cx| transcript.note_layout_metrics(window, cx));
    assert_eq!(
        transcript.mount_revision,
        mount + 1,
        "stable typography must not invalidate every frame"
    );
}
