use std::{cell::RefCell, rc::Rc};

use gpui_kit::{
    AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _,
    TestAppContext, VisualTestContext, Window, component::Root, div, px, test::TestWindowExt as _,
};

use super::TranscriptScrollerState;

#[gpui_kit::test]
fn remeasure_many_notifies_once_for_all_valid_rows(cx: &mut TestAppContext) {
    let scroller = cx.new(|cx| TranscriptScrollerState::new(3, cx));
    for indexes in [vec![0, 2], vec![0, 3, usize::MAX, 1], vec![1, 1, 2]] {
        scroller.update(cx, |state, cx| {
            let before = state.remeasure_notifications;
            assert!(state.remeasure_many(&indexes, cx));
            assert_eq!(
                state.remeasure_notifications - before,
                1,
                "one batch must issue one notify, even for repeated or mixed indexes"
            );
            assert_eq!(state.item_count(), 3);
        });
    }
}

#[gpui_kit::test]
fn remeasure_many_ignores_empty_and_out_of_range_indexes(cx: &mut TestAppContext) {
    for count in [0, 3] {
        let scroller = cx.new(|cx| TranscriptScrollerState::new(count, cx));
        for indexes in [vec![], vec![count, usize::MAX]] {
            scroller.update(cx, |state, cx| {
                let before = state.remeasure_notifications;
                assert!(!state.remeasure_many(&indexes, cx));
                assert_eq!(state.remeasure_notifications, before);
            });
        }
    }
    // Keep the existing range API's accepted empty-range semantics unchanged.
    let scroller = cx.new(|cx| TranscriptScrollerState::new(0, cx));
    scroller.update(cx, |state, cx| {
        assert!(state.remeasure_items(0..0, cx));
        assert_eq!(state.remeasure_notifications, 1);
    });
}

struct HeightHost {
    scroller: Entity<TranscriptScrollerState>,
    heights: Rc<RefCell<Vec<f32>>>,
}

impl Render for HeightHost {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let heights = self.heights.clone();
        div().w(px(400.)).h(px(300.)).child(super::render(
            self.scroller.clone(),
            "Jump latest".into(),
            move |index, _, _| div().h(px(heights.borrow()[index])).into_any_element(),
            window,
            cx,
        ))
    }
}

fn draw(cx: &mut VisualTestContext) {
    for _ in 0..4 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
}

#[gpui_kit::test]
fn remeasure_many_invalidates_every_target_without_resetting_the_list(cx: &mut TestAppContext) {
    octarium_test_support::app::init_sessions_app(cx);
    let scroller = cx.new(|cx| TranscriptScrollerState::new(3, cx));
    let heights = Rc::new(RefCell::new(vec![20., 30., 40.]));
    let retained = scroller.clone();
    let content = heights.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let host = cx.new(|_| HeightHost {
            scroller: retained,
            heights: content,
        });
        Root::new(host, window, cx)
    });
    draw(cx);
    let before = scroller.read_with(cx, |state, _| {
        (0..3)
            .map(|index| state.bounds_for_item(index).unwrap().size.height)
            .collect::<Vec<_>>()
    });
    let navigation = scroller.read_with(cx, |state, _| state.navigation());
    heights.borrow_mut()[0] += 10.;
    heights.borrow_mut()[2] += 25.;
    scroller.update(cx, |state, cx| {
        let notifications = state.remeasure_notifications;
        assert!(state.remeasure_many(&[0, 2, usize::MAX], cx));
        assert_eq!(state.remeasure_notifications - notifications, 1);
    });
    draw(cx);
    scroller.read_with(cx, |state, _| {
        let after = (0..3)
            .map(|index| state.bounds_for_item(index).unwrap().size.height)
            .collect::<Vec<_>>();
        assert_eq!(after[0], before[0] + px(10.));
        assert_eq!(
            after[1], before[1],
            "untouched rows keep their measured height"
        );
        assert_eq!(after[2], before[2] + px(25.));
        assert_eq!(state.item_count(), 3);
        assert_eq!(state.navigation(), navigation);
        assert!(state.is_following_tail());
    });
}
