//! The retained navigator's workspace rows and view controls.
use std::{cell::RefCell, rc::Rc};

use nsh_core::prelude::*;
use octarium_i18n::{I18n, message::MessageId};
use octarium_ui_theme::{
    occlusion::TooltipContent,
    style::{self, ColorRole, ModernStyled, dimension, space, typography, weight},
};

use super::{
    binding::{Mode, Row},
    summary::Activity,
};

#[cfg(test)]
mod tests;

type Copy = ReadSignal<Rc<RefCell<I18n>>>;

fn tr(copy: Copy, id: MessageId) -> String {
    copy.with(|i18n| i18n.borrow_mut().tr(id, &[]))
}

pub(super) fn hint(value: impl Fn() -> String + 'static) -> TooltipContent {
    TooltipContent(text(value).modern_secondary().into_element())
}

pub(super) fn view_switcher(mode: Signal<Mode>, copy: Copy) -> impl IntoElement {
    let option = move |value, icon, label| {
        view().tooltip(hint(move || tr(copy, label))).child(
            style::icon_action(icon)
                .w(px(27.0))
                .h(px(26.0))
                .selected(move || mode.get() == value)
                .accessibility_label(move || Some(tr(copy, label).into()))
                .on_press(move || mode.set(value)),
        )
    };
    view()
        .flex_row()
        .flex_none()
        .items_center()
        .rounded(px(7.0))
        .bg(style::color(ColorRole::Inset))
        .child(option(
            Mode::Projects,
            "folder",
            MessageId::NavigatorViewProjects,
        ))
        .child(option(
            Mode::Activity,
            "list",
            MessageId::NavigatorViewActivity,
        ))
}

pub(super) fn section_heading(row: ReadSignal<Row>, copy: Copy) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap(px(dimension::SIDEBAR_ROW_GAP))
        .pt(px(14.0))
        .pb(px(5.0))
        .pl(px(dimension::SIDEBAR_ROW_INSET_X + dimension::SELECTED_MARK))
        .text_color(style::color(ColorRole::Quiet))
        .child(dynamic(move || {
            let (icon, tone) = match activity(row) {
                Activity::Attention => ("triangle-alert", ColorRole::Warning),
                Activity::Active => ("circle-gauge", ColorRole::Success),
                Activity::Quiet => ("circle-check", ColorRole::Quiet),
                Activity::Unobserved => ("circle-minus", ColorRole::Quiet),
            };
            view()
                .w(px(dimension::ICON))
                .items_center()
                .justify_center()
                .child(
                    style::icon(icon)
                        .w(px(13.0))
                        .h(px(13.0))
                        .text_color(style::color(tone)),
                )
        }))
        .child(text(move || tr(copy, activity(row).message())).modern_secondary())
}

fn activity(row: ReadSignal<Row>) -> Activity {
    row.with(|row| {
        row.summary
            .as_ref()
            .map_or(Activity::Unobserved, |summary| summary.activity)
    })
}

pub(super) fn new_workspace(copy: Copy) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .w_full()
        .min_w(px(0.0))
        .gap(px(dimension::SIDEBAR_ROW_GAP))
        .child(
            style::icon("plus")
                .flex_none()
                .text_color(style::color(ColorRole::Accent)),
        )
        .child(
            text(move || tr(copy, MessageId::WorkspaceDraftOpen))
                .flex_1()
                .min_w(px(0.0))
                .truncate(),
        )
        .child(
            style::icon("chevron-right")
                .flex_none()
                .text_color(style::color(ColorRole::Quiet)),
        )
}

pub(super) fn row_content(row: ReadSignal<Row>, project: bool, copy: Copy) -> impl IntoElement {
    view()
        .flex_col()
        .w_full()
        .min_w(px(0.0))
        .gap(px(space::XXS))
        .child(
            view()
                .flex_row()
                .w_full()
                .min_w(px(0.0))
                .items_center()
                .gap(px(dimension::SIDEBAR_ROW_GAP))
                .child(if project {
                    dynamic(move || {
                        let icon = if row.with(|row| row.expanded) {
                            "folder-open"
                        } else {
                            "folder"
                        };
                        style::icon(icon)
                            .flex_none()
                            .text_color(style::color(ColorRole::Accent))
                    })
                    .into_element()
                } else {
                    status(row, copy).into_element()
                })
                .child(
                    view()
                        .flex_1()
                        .min_w(px(0.0))
                        .overflow_hidden()
                        .tooltip(hint(move || row.with(|row| row.title.clone())))
                        .child(
                            text(move || row.with(|row| row.title.clone()))
                                .w_full()
                                .truncate(),
                        ),
                )
                .child(when(
                    move || project,
                    move || {
                        dynamic(move || {
                            style::icon(if row.with(|row| row.expanded) {
                                "chevron-down"
                            } else {
                                "chevron-right"
                            })
                            .text_color(style::color(ColorRole::Quiet))
                        })
                    },
                )),
        )
        .child(when(move || !project, move || metadata(row, copy)))
}

fn status(row: ReadSignal<Row>, copy: Copy) -> impl IntoElement {
    view()
        .flex_none()
        .w(px(dimension::ICON))
        .h(px(dimension::ICON))
        .items_center()
        .justify_center()
        .accessible(true)
        .label(move || -> SharedString { tr(copy, activity(row).message()).into() })
        .tooltip(hint(move || tr(copy, activity(row).message())))
        .child(dynamic(move || match activity(row) {
            Activity::Attention => style::icon("triangle-alert")
                .w(px(13.0))
                .h(px(13.0))
                .text_color(style::color(ColorRole::Warning))
                .into_element(),
            Activity::Active => dot(8.0, ColorRole::Success, true),
            Activity::Quiet => dot(6.0, ColorRole::Quiet, true),
            Activity::Unobserved => dot(6.0, ColorRole::Quiet, false),
        }))
}

fn dot(size: f32, color: ColorRole, filled: bool) -> AnyElement {
    view()
        .flex_none()
        .w(px(size))
        .h(px(size))
        .rounded(px(size / 2.0))
        .border(px(1.0))
        .border_color(style::color(color))
        .style_when(
            move || filled,
            move |style| style.bg(octarium_ui_theme::style::color(color)),
        )
        .into_element()
}

fn metadata(row: ReadSignal<Row>, copy: Copy) -> impl IntoElement {
    let daemon = move || {
        row.with(|r| {
            r.summary
                .as_ref()
                .map(|s| s.daemon.clone())
                .unwrap_or_default()
        })
    };
    let project = move || row.with(|r| r.summary.as_ref().and_then(|s| s.project.clone()));
    let branch = move || {
        row.with(|r| {
            r.summary.as_ref().and_then(|s| s.git.as_ref()).map(|git| {
                git.branch
                    .clone()
                    .unwrap_or_else(|| tr(copy, MessageId::NavigatorDetachedHead))
            })
        })
    };
    let tree = move |full| {
        row.with(|r| {
            r.summary.as_ref().and_then(|s| s.git.as_ref()).map(|git| {
                let path = &git.worktree;
                if full {
                    path.to_string_lossy().into_owned()
                } else {
                    path.file_name()
                        .unwrap_or(path.as_os_str())
                        .to_string_lossy()
                        .into_owned()
                }
            })
        })
    };
    // Pack by caption width rather than reserving columns. Only shrink the
    // labels when the row runs out of room; each keeps its own tooltip.
    view()
        .flex_row()
        .min_w(px(0.0))
        .w_full()
        .pl(px(dimension::ICON + dimension::SIDEBAR_ROW_GAP))
        .gap(px(space::SM))
        .font_weight(weight::REGULAR)
        .child(value(
            "git-branch",
            move || branch().unwrap_or_else(|| "–".into()),
            move || branch().unwrap_or_else(|| tr(copy, MessageId::NavigatorBranchUnobserved)),
        ))
        .child(when(
            move || project().is_some(),
            move || {
                value(
                    "folder",
                    move || project().unwrap_or_default(),
                    move || project().unwrap_or_default(),
                )
            },
        ))
        .child(value("server", daemon, daemon))
        .child(value(
            "worktree",
            move || tree(false).unwrap_or_else(|| "–".into()),
            move || tree(true).unwrap_or_else(|| tr(copy, MessageId::NavigatorWorktreeUnobserved)),
        ))
}

fn value(
    icon: &str,
    short: impl Fn() -> String + 'static,
    full: impl Fn() -> String + 'static,
) -> impl IntoElement {
    const ICON: f32 = 11.0;
    view()
        .flex_auto()
        .flex_grow(0.0)
        .min_w(px(ICON + space::XS))
        .flex_row()
        .items_center()
        .gap(px(space::XS))
        .overflow_hidden()
        .text_color(style::color(ColorRole::Quiet))
        .tooltip(hint(full))
        .child(style::icon(icon).flex_none().w(px(ICON)).h(px(ICON)))
        .child(
            view().flex_auto().min_w(px(0.0)).overflow_hidden().child(
                text(short)
                    .w_full()
                    .modern_type(typography::WORKSPACE_METADATA)
                    .truncate(),
            ),
        )
}
