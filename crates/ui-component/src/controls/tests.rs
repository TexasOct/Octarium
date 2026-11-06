use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use gpui_kit::{
    AppContext as _, ClickEvent, Context, ElementId, FocusHandle, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, Role, SharedString, TestAppContext, VisualTestContext,
    Window,
    assets::IconName,
    component::{
        Disableable as _, Icon, Root, Selectable as _, Sizable as _, button::ButtonVariants as _,
    },
    div,
    test::TestWindowExt as _,
};

use super::icon_action;
use crate::test_support::init_themed_app;

struct Harness {
    focus: FocusHandle,
    id: ElementId,
    label: SharedString,
    disabled: bool,
    clicks: Rc<Cell<usize>>,
    keyboard_clicks: Rc<Cell<usize>>,
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let clicks = self.clicks.clone();
        let keyboard_clicks = self.keyboard_clicks.clone();
        div()
            .id("fixture-focus")
            .track_focus(&self.focus)
            .tab_group()
            .child(
                icon_action(self.id.clone(), IconName::Copy, self.label.clone())
                    .disabled(self.disabled)
                    .on_click(move |event, _, _| {
                        clicks.set(clicks.get() + 1);
                        if matches!(event, ClickEvent::Keyboard(_)) {
                            keyboard_clicks.set(keyboard_clicks.get() + 1);
                        }
                    }),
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
fn icon_action_announces_localized_name_and_activates_by_pointer_enter_and_space(
    cx: &mut TestAppContext,
) {
    init_themed_app(cx);
    let id: ElementId = format!("copy-action-{}", 17).into();
    let clicks = Rc::new(Cell::new(0));
    let keyboard_clicks = Rc::new(Cell::new(0));
    let retained_focus = Rc::new(RefCell::new(None));
    let (_, cx) = cx.add_window_view({
        let id = id.clone();
        let clicks = clicks.clone();
        let keyboard_clicks = keyboard_clicks.clone();
        let retained_focus = retained_focus.clone();
        move |window, cx| {
            let view = cx.new(|cx| Harness {
                focus: cx.focus_handle(),
                id,
                label: "复制任务".into(),
                disabled: false,
                clicks,
                keyboard_clicks,
            });
            *retained_focus.borrow_mut() = Some(view.read(cx).focus.clone());
            Root::new(view, window, cx)
        }
    });
    draw(cx);
    let focus = retained_focus.borrow_mut().take().expect("fixture focus");
    cx.update(|window, cx| focus.focus(window, cx));
    draw(cx);
    cx.update(|window, cx| {
        let action = window.find(id.clone());
        assert_eq!(action.label(), Some("复制任务"));
        assert_eq!(action.role(), Some(Role::Button));
        window.click(id.clone(), cx);
    });
    assert_eq!(clicks.get(), 1);
    assert_eq!(keyboard_clicks.get(), 0);
    cx.update(|window, cx| {
        window.press("tab", cx);
        assert_eq!(window.find(id.clone()).focused(), Some(true));
        window.press("enter", cx);
    });
    assert_eq!(clicks.get(), 2);
    assert_eq!(keyboard_clicks.get(), 1);
    cx.update(|window, cx| window.press("space", cx));
    assert_eq!(clicks.get(), 3);
    assert_eq!(keyboard_clicks.get(), 2);
}

#[gpui_kit::test]
fn disabled_icon_action_rejects_pointer_and_keyboard_activation(cx: &mut TestAppContext) {
    init_themed_app(cx);
    let clicks = Rc::new(Cell::new(0));
    let keyboard_clicks = Rc::new(Cell::new(0));
    let retained_focus = Rc::new(RefCell::new(None));
    let (_, cx) = cx.add_window_view({
        let clicks = clicks.clone();
        let keyboard_clicks = keyboard_clicks.clone();
        let retained_focus = retained_focus.clone();
        move |window, cx| {
            let view = cx.new(|cx| Harness {
                focus: cx.focus_handle(),
                id: "disabled-copy".into(),
                label: "Copy task".into(),
                disabled: true,
                clicks,
                keyboard_clicks,
            });
            *retained_focus.borrow_mut() = Some(view.read(cx).focus.clone());
            Root::new(view, window, cx)
        }
    });
    draw(cx);
    let focus = retained_focus.borrow_mut().take().expect("fixture focus");
    cx.update(|window, cx| focus.focus(window, cx));
    draw(cx);
    cx.update(|window, cx| {
        assert_eq!(window.find("disabled-copy").label(), Some("Copy task"));
        window.click("disabled-copy", cx);
        window.press("tab", cx);
        assert_ne!(window.find("disabled-copy").focused(), Some(true));
        window.press("enter", cx);
        window.press("space", cx);
    });
    assert_eq!(clicks.get(), 0);
    assert_eq!(keyboard_clicks.get(), 0);
}

#[gpui_kit::test]
fn quiet_shared_surfaces_use_semantic_shapes_and_no_controllable_shadow(cx: &mut TestAppContext) {
    use gpui_kit::Styled as _;
    use octarium_ui_theme::{MaterialTokens, shape};
    init_themed_app(cx);
    cx.update(|cx| {
        let mut control = super::content_button("quiet-control");
        assert_eq!(
            control.style().corner_radii.top_left,
            Some(shape::CONTROL.into())
        );
        let mut dialog = crate::dialog::surface(div(), cx);
        assert_eq!(
            dialog.style().corner_radii.top_left,
            Some(shape::DIALOG.into())
        );
        assert_eq!(
            dialog.style().background,
            Some(MaterialTokens::current(cx).surface.into())
        );
        assert!(dialog.style().box_shadow.as_ref().unwrap().is_empty());
        let mut tooltip = crate::overlay::tooltip("Help");
        assert_eq!(
            tooltip.style().corner_radii.top_left,
            Some(shape::OVERLAY.into())
        );
        assert!(tooltip.style().box_shadow.as_ref().unwrap().is_empty());
        let mut popover = crate::overlay::framed_popover("quiet-popover", cx);
        assert!(popover.style().box_shadow.as_ref().unwrap().is_empty());
        let mut hover = crate::overlay::hover_card("quiet-hover");
        assert!(hover.style().box_shadow.is_none(), "keep Kit's ring/shadow");
    });
}

#[gpui_kit::test]
fn framed_popover_has_themed_hairline_without_shadow_and_raw_stays_unframed(
    cx: &mut TestAppContext,
) {
    use gpui_kit::{Styled as _, component::ActiveTheme as _, px};
    use octarium_ui_theme::{AppearancePreference, ThemePreset};
    init_themed_app(cx);
    let cx = cx.add_empty_window();
    for appearance in [AppearancePreference::Light, AppearancePreference::Dark] {
        cx.update(|window, cx| {
            octarium_ui_theme::apply_theme(ThemePreset::default(), appearance, window, cx);
            let mut popup = crate::overlay::framed_popover("framed", cx);
            let style = popup.style();
            for width in [
                style.border_widths.top,
                style.border_widths.right,
                style.border_widths.bottom,
                style.border_widths.left,
            ] {
                assert_eq!(width, Some(px(1.).into()));
            }
            assert_eq!(style.border_color, Some(cx.theme().border));
            assert!(
                style
                    .box_shadow
                    .as_ref()
                    .expect("explicit shadow override")
                    .is_empty()
            );
            let mut raw = crate::overlay::popover("raw").appearance(false);
            assert_eq!(raw.style().border_widths, Default::default());
            assert_eq!(raw.style().border_color, None);
            assert_eq!(raw.style().background, None);
            assert!(raw.style().box_shadow.is_none());
        });
    }
}

#[gpui_kit::test]
fn icon_action_keeps_caller_selection_and_accessible_name(cx: &mut TestAppContext) {
    struct OverrideHarness;
    impl Render for OverrideHarness {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let button = icon_action("override-action", Icon::new(IconName::Save), "Save file")
                .small()
                .outline()
                .primary()
                .selected(true);
            assert!(button.is_selected());
            button
        }
    }
    init_themed_app(cx);
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|_| OverrideHarness);
        Root::new(view, window, cx)
    });
    draw(cx);
    cx.update(|window, _| {
        let action = window.find("override-action");
        assert_eq!(action.label(), Some("Save file"));
        assert_eq!(action.role(), Some(Role::Button));
    });
}
