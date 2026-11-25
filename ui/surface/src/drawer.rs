//! Retained drawer chrome, segment selection, and overflow interaction.
use std::{cell::RefCell, rc::Rc};

use nsh_core::prelude::*;
use octarium_i18n::{I18n, message::MessageId};
use octarium_ui_theme::style::{self, ColorRole, dimension, shape};

use crate::menu;

pub mod resize;

type Locale = ReadSignal<Rc<RefCell<I18n>>>;

#[derive(Clone)]
pub struct OptionItem {
    pub icon: &'static str,
    pub title: MessageId,
    pub shown: Memo<bool>,
    pub select: Rc<dyn Fn()>,
}

pub struct Drawer {
    pub open: Memo<bool>,
    pub overlay: Memo<bool>,
    pub width: Memo<f32>,
    pub blocked: Memo<bool>,
    pub segments: Vec<OptionItem>,
    pub overflow: OptionItem,
    pub on_close: Option<Rc<dyn Fn()>>,
    pub copy: Locale,
}

impl Drawer {
    /// Append retained feature bodies to the returned frame.
    pub fn view(self, handle: impl IntoElement) -> View {
        let Self {
            open,
            overlay,
            width,
            blocked,
            segments,
            overflow,
            on_close,
            copy,
        } = self;
        let has_close = on_close.is_some();
        view()
            .element_ref(&octarium_ui_theme::occlusion::region(move || {
                overlay.get() && open.get()
            }))
            .relative()
            .flex_col()
            .flex_none()
            .w(move || {
                px(if open.get() || overlay.get() {
                    width.get()
                } else {
                    0.0
                })
            })
            .h(move || {
                if overlay.get() {
                    nsh_core::geometry::Length::Auto
                } else {
                    relative(1.0).into()
                }
            })
            .min_h(px(0.0))
            .bg(style::color(ColorRole::Pane))
            .border_l(move || px(if open.get() { dimension::BORDER } else { 0.0 }))
            .border_color(style::color(ColorRole::SoftBorder))
            .overflow_hidden()
            .opacity(move || if open.get() { 1.0_f32 } else { 0.0_f32 })
            .pointer_events(move || {
                if open.get() {
                    PointerEvents::Auto
                } else {
                    PointerEvents::None
                }
            })
            .style_when(
                move || overlay.get(),
                |s| {
                    s.absolute()
                        .top(px(0.0))
                        .bottom(px(0.0))
                        .right(px(0.0))
                        .z_index(2)
                        .bg(style::color(ColorRole::Inset))
                        .border_color(style::color(ColorRole::InputBorder))
                        .rounded_l(px(shape::PANE))
                        .shadow_md()
                        .translate_x(move || px(if open.get() { 0.0 } else { width.get() }))
                },
            )
            .style_when(
                move || overlay.get() && !reduce_motion(),
                |s| s.transition().duration(180.0).ease_out(),
            )
            .child(
                view()
                    .flex_row()
                    .flex_none()
                    .items_center()
                    .h(px(dimension::PANE_HEADER))
                    .px(px(dimension::INSPECTOR_HEADER_INSET_X))
                    .gap(px(dimension::SEGMENTED_GROUP_GAP))
                    .border_b(px(dimension::BORDER))
                    .border_color(style::color(ColorRole::SoftBorder))
                    .child(when(move || overlay.get() && has_close, {
                        let on_close = on_close.clone();
                        move || {
                            let close = on_close.clone();
                            style::icon_action("chevron-left")
                                .disabled(move || blocked.get())
                                .accessibility_label(move || {
                                    Some(
                                        copy.with(|i18n| {
                                            i18n.borrow_mut().tr(MessageId::ShellHideInspector, &[])
                                        })
                                        .into(),
                                    )
                                })
                                .on_press(move || {
                                    if let Some(close) = &close {
                                        close();
                                    }
                                })
                        }
                    }))
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .gap(px(dimension::SEGMENTED_GROUP_GAP))
                            .children(
                                segments
                                    .into_iter()
                                    .map(|option| segment(option, blocked, copy)),
                            ),
                    )
                    .child(view().flex_1().min_w(px(0.0)))
                    .child(menu::panel_menu(
                        "ellipsis",
                        move || {
                            copy.with(|i18n| {
                                i18n.borrow_mut().tr(MessageId::WorkspacePanelOptions, &[])
                            })
                        },
                        move || blocked.get(),
                        || false,
                        move || overflow.shown.get(),
                        move || {
                            let option = overflow.clone();
                            let label = copy.with(|i18n| i18n.borrow_mut().tr(option.title, &[]));
                            vec![
                                menu::choice(option.icon, label, option.shown.get_untracked())
                                    .on_select(move || (option.select)())
                                    .into_element(),
                            ]
                        },
                    )),
            )
            .child(handle)
    }
}

fn segment(option: OptionItem, blocked: Memo<bool>, copy: Locale) -> AnyElement {
    let tr = move || copy.with(|i18n| i18n.borrow_mut().tr(option.title, &[]));
    style::segmented_option(option.icon)
        .selected(move || option.shown.get())
        .disabled(move || blocked.get())
        .accessibility_label(move || Some(tr().into()))
        .on_press(move || (option.select)())
        .child(text(tr))
        .into_element()
}
