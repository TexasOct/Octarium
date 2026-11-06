use std::{cell::RefCell, rc::Rc};

use gpui_kit::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, Styled as _, TestAppContext, TestSupportExt as _, VisualTestContext, Window,
    component::{Root, StyledExt as _},
    div,
    test::TestWindowExt as _,
};

use super::{InputState, TextareaState, input, textarea};
use crate::test_support::init_themed_app;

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
fn quiet_fields_use_input_shape_without_changing_appearance_override(cx: &mut TestAppContext) {
    init_themed_app(cx);
    let cx = cx.add_empty_window();
    cx.update(|window, cx| {
        let name = cx.new(|cx| InputState::new(window, cx));
        let notes = cx.new(|cx| TextareaState::new(window, cx));
        let radius = Some(octarium_ui_theme::shape::INPUT.into());
        assert_eq!(input(&name).style().corner_radii.top_left, radius);
        assert_eq!(textarea(&notes).style().corner_radii.top_left, radius);
        assert_eq!(
            input(&name).appearance(false).style().corner_radii.top_left,
            radius
        );
    });
}

#[gpui_kit::test]
fn single_line_field_keeps_its_line_box_inside_the_frame_at_ui_zoom(cx: &mut TestAppContext) {
    init_themed_app(cx);
    let retained = Rc::new(RefCell::new(None));
    let (_, cx) = cx.add_window_view({
        let retained = retained.clone();
        move |window, cx| {
            let view = cx.new(|cx| Fields {
                name: cx
                    .new(|cx| InputState::new(window, cx).default_value("统一日志库设计 Ag 中文")),
                notes: cx.new(|cx| TextareaState::new(window, cx)),
                readonly: false,
            });
            *retained.borrow_mut() = Some(view.clone());
            Root::new(view, window, cx)
        }
    });
    let fields = retained.borrow_mut().take().unwrap();
    for rem in [12., 14., 18., 22.] {
        cx.update(|_, cx| {
            gpui_kit::component::Theme::update(cx, |theme| theme.font_size = gpui_kit::px(rem));
        });
        draw(cx);
        cx.update(|window, cx| {
            let frame = window.find("shared-name").bounds();
            let state = fields.read(cx).name.read(cx);
            let line = state.range_to_bounds(&(0.."统一".len())).unwrap();
            // Kit's state wrapper clips to the frame's padded content area,
            // not to `text_bounds()` (which describes the larger line element).
            let mut field = input(&fields.read(cx).name);
            let padding = field.style().padding.top.map_or(gpui_kit::px(8.), |padding| {
                padding.to_pixels(frame.size.height.into(), window.rem_size())
            });
            let inset = padding + gpui_kit::px(1.);
            assert!(
                line.top() >= frame.top() + inset && line.bottom() <= frame.bottom() - inset,
                "rem={rem}: complete line {line:?} must fit inside frame {frame:?} minus inset {inset:?}"
            );
        });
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
