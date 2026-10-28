use gpui_kit::{
    Context, Entity, IntoElement, ParentElement as _, Render, Styled as _, TestAppContext,
    VisualTestContext, Window, div, px, test::TestWindowExt as _,
};

use super::file_tab_title;

struct Harness {
    name: &'static str,
    dirty: bool,
}

impl Render for Harness {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full().p_2().child(file_tab_title(
            self.name,
            self.dirty,
            cx.entity_id(),
            window,
            cx,
        ))
    }
}

fn harness<'a>(
    cx: &'a mut TestAppContext,
    name: &'static str,
    dirty: bool,
) -> (Entity<Harness>, &'a mut VisualTestContext) {
    cx.update(gpui_kit::init);
    cx.add_window_view(|_, _| Harness { name, dirty })
}

/// A file tab carries the resolved Atom Material artwork itself, at the compact
/// dock glyph size, whatever the file type or display density.
#[gpui_kit::test]
fn file_tab_renders_the_resolved_file_icon_before_its_label(cx: &mut TestAppContext) {
    let (harness, cx) = harness(cx, "main.rs", false);
    let id = harness.entity_id();
    let rem = cx.update(|window, cx| {
        window.render_frame(cx);
        let icon = window.find(("files-tab-icon", id)).bounds();
        let label = window.find(("files-tab-label", id)).bounds();
        let expected = px(f32::from(window.rem_size()) * 0.875);
        assert!(icon.size.width > px(0.), "file tab lost its icon");
        assert!(
            (icon.size.width - expected).abs() <= px(1.),
            "{icon:?} {expected:?}"
        );
        assert!((icon.size.height - expected).abs() <= px(1.), "{icon:?}");
        assert!(icon.right() <= label.left(), "icon must precede the label");
        assert!(label.size.width > px(0.), "label lane collapsed");
        let epsilon = px(1.) / window.scale_factor();
        assert!((icon.center().y - label.center().y).abs() <= epsilon);
        window.rem_size()
    });
    // Zoom scales the tab glyph with the label rather than keeping a fixed pixel size.
    cx.update(|window, cx| {
        window.set_rem_size(rem * 1.5);
        window.render_frame(cx);
        let icon = window.find(("files-tab-icon", id)).bounds();
        let label = window.find(("files-tab-label", id)).bounds();
        assert!(icon.size.width > rem * 0.875, "icon did not follow zoom");
        assert!((icon.center().y - label.center().y).abs() <= px(1.));
    });
}

/// The dirty marker belongs to the label, not to the icon identity.
#[gpui_kit::test]
fn dirty_file_tab_keeps_the_same_icon_lane(cx: &mut TestAppContext) {
    let (clean, cx) = harness(cx, "notes.md", false);
    let clean_id = clean.entity_id();
    let clean = cx.update(|window, cx| {
        window.render_frame(cx);
        (
            window.find(("files-tab-icon", clean_id)).bounds(),
            window.find(("files-tab-label", clean_id)).bounds(),
        )
    });
    let (dirty, cx) = harness(cx, "notes.md", true);
    let dirty_id = dirty.entity_id();
    cx.update(|window, cx| {
        window.render_frame(cx);
        let icon = window.find(("files-tab-icon", dirty_id)).bounds();
        let label = window.find(("files-tab-label", dirty_id)).bounds();
        assert_eq!(icon.size, clean.0.size);
        assert_eq!(icon.left(), clean.0.left());
        assert!(label.left() >= icon.right());
    });
}
