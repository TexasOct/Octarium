use super::{InputState, TextareaState, input, textarea};
use crate::test_support::init_themed_app;
use gpui_kit::component::{Root, StyledExt as _};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, Styled as _, TestAppContext, TestSupportExt as _, VisualTestContext, Window, div,
};
use std::{cell::RefCell, rc::Rc};

struct Fields {
    name: Entity<InputState>,
    notes: Entity<TextareaState>,
    readonly: bool,
}

impl Render for Fields {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .v_flex()
            .p_4()
            .gap_2()
            .child(
                input(&self.name)
                    .id("shared-name")
                    .aria_label("Name")
                    .readonly(self.readonly),
            )
            .child(
                div().id("shared-notes").test_support().child(
                    textarea(&self.notes)
                        .aria_label("Notes")
                        .readonly(self.readonly),
                ),
            )
    }
}

fn draw(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
}

#[gpui_kit::test]
fn shared_fields_keep_independent_retained_drafts_and_readonly_behavior(cx: &mut TestAppContext) {
    init_themed_app(cx);
    let retained = Rc::new(RefCell::new(None));
    let (_, cx) = cx.add_window_view({
        let retained = retained.clone();
        move |window, cx| {
            let view = cx.new(|cx| Fields {
                name: cx.new(|cx| InputState::new(window, cx)),
                notes: cx.new(|cx| TextareaState::new(window, cx)),
                readonly: false,
            });
            *retained.borrow_mut() = Some(view.clone());
            Root::new(view, window, cx)
        }
    });
    let fields = retained.borrow_mut().take().unwrap();
    draw(cx);
    cx.update(|window, cx| {
        window.click("shared-name", cx);
        window.input("Ada 中文", cx);
        window.click("shared-notes", cx);
        window.input("Notes", cx);
        assert_eq!(fields.read(cx).name.read(cx).value().as_ref(), "Ada 中文");
        assert_eq!(fields.read(cx).notes.read(cx).value().as_ref(), "Notes");
        fields.update(cx, |fields, cx| {
            fields.readonly = true;
            cx.notify();
        });
    });
    draw(cx);
    cx.update(|window, cx| {
        window.click("shared-name", cx);
        window.input("blocked", cx);
        window.click("shared-notes", cx);
        window.input("blocked", cx);
        assert_eq!(fields.read(cx).name.read(cx).value().as_ref(), "Ada 中文");
        assert_eq!(fields.read(cx).notes.read(cx).value().as_ref(), "Notes");
    });
}
