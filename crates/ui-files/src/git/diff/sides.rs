//! One vertical viewport owns both columns, so placeholder and real rows
//! cannot desynchronize. Horizontal movement shares one offset; gutters stay put.
use gpui_kit::{
    AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _, Styled as _,
    TestSupportExt as _, Window, component::StyledExt as _, div, rems, uniform_list,
};
use minipi_component::{clipboard::CopyButton, controls::icon_action};
use minipi_i18n::message::MessageId;
use minipi_ui_theme::{MaterialTokens, typography};

use super::{
    CommitDiffWindow,
    alignment::{Aligned, Cell, Kind},
};

impl CommitDiffWindow {
    pub(super) fn render_sides(
        &self,
        aligned: &Aligned,
        _window: &Window,
        cx: &Context<Self>,
    ) -> AnyElement {
        let tokens = MaterialTokens::current(cx);
        let source = aligned.clone();
        let rows = source.rows.clone();
        let font = source.font.clone();
        let row_height = typography::FILE_TREE_LABEL.line_height;
        let width_rem = source.width_rem;

        let measured = self.side_width.clone();
        let max_offset = (width_rem - measured.get()).max(0.);
        let offset = self.horizontal_offset.min(max_offset);
        let weak = cx.weak_entity();
        let before = self.text(MessageId::GitBefore);
        let after = self.text(MessageId::GitAfter);
        div()
            .id("commit-diff-sides")
            .test_support()
            .v_flex()
            .size_full()
            .min_w_0()
            .min_h_0()
            .child(
                div()
                    .h_flex()
                    .items_stretch()
                    .flex_shrink_0()
                    .border_b_1()
                    .border_color(tokens.outline_variant)
                    .child(
                        div()
                            .h_flex()
                            .flex_1()
                            .min_w_0()
                            .px_2()
                            .py_1()
                            .gap_2()
                            .border_r_1()
                            .border_color(tokens.outline_variant)
                            .child(div().flex_1().min_w_0().text_xs().child(before))
                            .child(CopyButton::new(
                                "commit-copy-before",
                                Some(aligned.before.clone()),
                                self.text(MessageId::GitCopyBefore),
                            )),
                    )
                    .child(
                        div()
                            .h_flex()
                            .flex_1()
                            .min_w_0()
                            .px_2()
                            .py_1()
                            .gap_2()
                            .child(div().flex_1().min_w_0().text_xs().child(after))
                            .child(CopyButton::new(
                                "commit-copy-after",
                                Some(aligned.after.clone()),
                                self.text(MessageId::GitCopyAfter),
                            )),
                    ),
            )
            .child(
                div().relative().flex_1().min_h_0().min_w_0().child(
                    uniform_list(
                        "commit-diff-aligned-rows",
                        rows.len(),
                        move |range, _, _| {
                            range
                                .map(|ix| {
                                    let row = &rows[ix];
                                    div()
                                        .id(format!("aligned-row-{ix}"))
                                        .test_support()
                                        .h(row_height)
                                        .w_full()
                                        .min_w_0()
                                        .h_flex()
                                        .items_stretch()
                                        .font_family(font.clone())
                                        .text_size(typography::FILE_TREE_LABEL.size)
                                        .line_height(row_height)
                                        .child(cell(
                                            row.before.as_ref(),
                                            &source.before,
                                            true,
                                            &tokens,
                                            offset,
                                            width_rem,
                                            weak.clone(),
                                            measured.clone(),
                                        ))
                                        .child(cell(
                                            row.after.as_ref(),
                                            &source.after,
                                            false,
                                            &tokens,
                                            offset,
                                            width_rem,
                                            weak.clone(),
                                            measured.clone(),
                                        ))
                                })
                                .collect()
                        },
                    )
                    .track_scroll(&self.diff_scroll)
                    .w_full()
                    .h_full()
                    .min_h_0(),
                ),
            )
            .child(
                div()
                    .h_flex()
                    .gap_2()
                    .px_2()
                    .py_1()
                    .flex_shrink_0()
                    .border_t_1()
                    .border_color(tokens.outline_variant)
                    .child(
                        icon_action(
                            "diff-horizontal-left",
                            gpui_kit::assets::IconName::ChevronLeft,
                            self.text(MessageId::GitScrollLeft),
                        )
                        .on_click(cx.listener(|view, _, _, cx| {
                            view.horizontal_offset = (view.horizontal_offset - 12.).max(0.);
                            cx.notify();
                        })),
                    )
                    .child(
                        div()
                            .flex_1()
                            .text_xs()
                            .text_color(tokens.on_surface_variant)
                            .child(self.text(MessageId::GitScrollTogether)),
                    )
                    .child(
                        icon_action(
                            "diff-horizontal-right",
                            gpui_kit::assets::IconName::ChevronRight,
                            self.text(MessageId::GitScrollRight),
                        )
                        .on_click(cx.listener(move |view, _, _, cx| {
                            view.horizontal_offset = (view.horizontal_offset + 12.).min(max_offset);
                            cx.notify();
                        })),
                    ),
            )
            .into_any_element()
    }
}
#[allow(clippy::too_many_arguments)]
fn cell(
    cell: Option<&Cell>,
    source: &str,
    before: bool,
    tokens: &MaterialTokens,
    offset: f32,
    width_rem: f32,
    owner: gpui_kit::WeakEntity<CommitDiffWindow>,
    measured: std::rc::Rc<std::cell::Cell<f32>>,
) -> impl IntoElement {
    let background = match cell.map(|cell| cell.kind) {
        Some(Kind::Removed) => tokens.error_container,
        Some(Kind::Added) => tokens.surface.blend(tokens.success.alpha(0.12)),
        None => tokens.surface_container,
        _ => tokens.surface,
    };
    let color = match cell.map(|cell| cell.kind) {
        Some(Kind::Removed) => tokens.error,
        Some(Kind::Added) => tokens.success,
        _ => tokens.on_surface,
    };
    let side = if before { "before" } else { "after" };
    div()
        .id(format!("diff-{side}-{}", cell.map_or(0, |c| c.line)))
        .test_support()
        .h_flex()
        .flex_1()
        .min_w_0()
        .h_full()
        .bg(background)
        .when(before, |cell| {
            cell.border_r_1().border_color(tokens.outline_variant)
        })
        .child(
            div()
                .w(rems(3.5))
                .flex_shrink_0()
                .text_right()
                .pr_2()
                .text_color(tokens.on_surface_variant)
                .child(cell.map(|cell| cell.line.to_string()).unwrap_or_default()),
        )
        .child(div().w_4().flex_shrink_0().text_color(color).child(
            match cell.map(|cell| cell.kind) {
                Some(Kind::Removed) => "−",
                Some(Kind::Added) => "+",
                _ => "",
            },
        ))
        .child(
            div()
                .relative()
                .flex_1()
                .min_w_0()
                .h_full()
                .overflow_hidden()
                .child({
                    let sample = measured.clone();
                    gpui_kit::canvas(
                        move |bounds, window, _| {
                            if before {
                                sample.set(bounds.size.width / window.rem_size());
                            }
                        },
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .size_full()
                })
                .on_scroll(move |event, window, cx| {
                    let delta = event.delta.pixel_delta(window.line_height());
                    if delta.x.abs() > gpui_kit::px(0.) && delta.x.abs() >= delta.y.abs() {
                        let amount = delta.x / window.rem_size();
                        let _ = owner.update(cx, |view, cx| {
                            view.horizontal_offset = (view.horizontal_offset - amount)
                                .clamp(0., (width_rem - measured.get()).max(0.));
                            cx.notify();
                        });
                        cx.stop_propagation();
                    }
                })
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left(rems(-offset))
                        .w(rems(width_rem))
                        .whitespace_nowrap()
                        .text_color(color)
                        .child(
                            cell.map(|cell| {
                                source[cell.range.clone()]
                                    .trim_end_matches(['\r', '\n'])
                                    .replace('\t', "    ")
                            })
                            .unwrap_or_default(),
                        ),
                ),
        )
}
use gpui_kit::prelude::FluentBuilder as _;
