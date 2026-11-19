use std::cell::Cell;

use super::*;

#[test]
fn probe_exclusively_receives_scroll_and_content_layout_events() {
    let scroll = ScrollEvent::default();
    let bounds = Bounds::<Points>::default();
    let observed_scroll = Rc::new(Cell::new(None));
    let observed_bounds = Rc::new(Cell::new(None));
    let probe = TranscriptProbe {
        scroll: Rc::new({
            let seen = observed_scroll.clone();
            move |event| seen.set(Some(*event))
        }),
        content_layout: Rc::new({
            let seen = observed_bounds.clone();
            move |event| seen.set(Some(*event))
        }),
        mount_row: Rc::new(|| {}),
    };
    dispatch_scroll(Some(probe.scroll.as_ref()), &scroll, || {
        panic!("product must not change follow state with a probe")
    });
    dispatch_scroll(Some(probe.content_layout.as_ref()), &bounds, || {
        panic!("product must not scroll to end with a probe")
    });

    assert_eq!(observed_scroll.get(), Some(scroll));
    assert_eq!(observed_bounds.get(), Some(bounds));

    let product_calls = Cell::new(0);
    dispatch_scroll(None, &scroll, || product_calls.set(product_calls.get() + 1));
    dispatch_scroll(None, &bounds, || product_calls.set(product_calls.get() + 1));
    assert_eq!(product_calls.get(), 2);
}
