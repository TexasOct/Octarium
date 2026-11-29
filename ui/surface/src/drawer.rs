//! Retained drawer chrome and segment selection.
use std::{cell::RefCell, rc::Rc};

use nsh_core::prelude::*;
use octarium_i18n::{I18n, message::MessageId};
use octarium_ui_theme::style::{self, ColorRole, dimension, shape};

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
    /// Bottom-sheet chrome for a compact, full-width overlay.
    pub full: Memo<bool>,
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
            full,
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
            .border_l(move || {
                px(if open.get() && !full.get() {
                    dimension::BORDER
                } else {
                    0.0
                })
            })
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
                },
            )
            .style_when(
                move || overlay.get() && full.get(),
                |s| {
                    crate::window::bottom_sheet(s)
                        .translate_y(move || relative(if open.get() { 0.0 } else { 1.0 }))
                },
            )
            .style_when(
                move || overlay.get() && !full.get(),
                |s| {
                    s.rounded_l(px(shape::PANE))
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
                    .child(when(move || overlay.get() && has_close && !full.get(), {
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
                            .flex_1()
                            .min_w(px(0.0))
                            .items_center()
                            .gap(px(dimension::SEGMENTED_GROUP_GAP))
                            // Every page is a segment: the header has room, and a
                            // hidden page behind an overflow is how a drawer
                            // action gets lost.
                            .children(
                                segments
                                    .into_iter()
                                    .chain(std::iter::once(overflow.clone()))
                                    .map(|option| segment(option, blocked, copy)),
                            ),
                    ),
            )
            .child(handle)
    }
}

fn segment(option: OptionItem, blocked: Memo<bool>, copy: Locale) -> AnyElement {
    let tr = move || copy.with(|i18n| i18n.borrow_mut().tr(option.title, &[]));
    style::equal_segment(option.icon)
        .selected(move || option.shown.get())
        .disabled(move || blocked.get())
        .accessibility_label(move || Some(tr().into()))
        .on_press(move || (option.select)())
        .child(text(tr).min_w(px(0.0)).truncate())
        .into_element()
}
