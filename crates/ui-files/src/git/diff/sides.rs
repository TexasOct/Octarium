//! One vertical viewport owns both columns, so placeholder and real rows
//! cannot desynchronize. Horizontal movement shares one offset; gutters stay put.
use std::{ops::Range, path::PathBuf, sync::Arc};

use gpui_kit::{
    AnyElement, AppContext as _, Context, Entity, HighlightStyle, InteractiveElement as _,
    IntoElement, ParentElement as _, SharedString, Styled as _, StyledText, Subscription,
    TestSupportExt as _, Window, component::StyledExt as _, div, rems, uniform_list,
};
use octarium_api::git::GitCommitFile;
use octarium_component::{clipboard::CopyButton, controls::icon_action};
use octarium_i18n::message::MessageId;
use octarium_ui_syntax::{ForegroundHighlights, ReadonlySyntax};
use octarium_ui_theme::{MaterialTokens, typography};

use super::{
    CommitDiffWindow,
    alignment::{Aligned, Cell, Kind},
};

/// Two whole-source parsers belong to this captured comparison, never its
/// virtual rows. Observations repaint both native and docked owners on completion.
pub(super) struct SideSyntax {
    before: Entity<ReadonlySyntax>,
    after: Entity<ReadonlySyntax>,
    before_path: PathBuf,
    after_path: PathBuf,
    before_colors: ForegroundHighlights,
    after_colors: ForegroundHighlights,
    _subscriptions: [Subscription; 2],
}
impl SideSyntax {
    pub(super) fn new(file: &GitCommitFile, cx: &mut Context<CommitDiffWindow>) -> Self {
        let before = cx.new(|_| ReadonlySyntax::default());
        let after = cx.new(|_| ReadonlySyntax::default());
        let subscriptions = [
            cx.observe(&before, |_, _, cx| cx.notify()),
            cx.observe(&after, |_, _, cx| cx.notify()),
        ];
        // Lexical language hints only, not native paths or Files authority.
        let path = |path: &octarium_api::git::GitPath| {
            PathBuf::from(String::from_utf8_lossy(path.as_bytes()).as_ref())
        };
        Self {
            before,
            after,
            before_path: path(file.original_path.as_ref().unwrap_or(&file.path)),
            after_path: path(&file.path),
            before_colors: Arc::from([]),
            after_colors: Arc::from([]),
            _subscriptions: subscriptions,
        }
    }
    #[cfg(test)]
    pub(super) fn test_owners(&self) -> [gpui_kit::WeakEntity<ReadonlySyntax>; 2] {
        [self.before.downgrade(), self.after.downgrade()]
    }
    pub(super) fn colors(&self) -> (ForegroundHighlights, ForegroundHighlights) {
        (self.before_colors.clone(), self.after_colors.clone())
    }
    pub(super) fn refresh(
        &mut self,
        aligned: &Aligned,
        dark: bool,
        cx: &mut Context<CommitDiffWindow>,
    ) {
        self.before_colors = self.before.update(cx, |syntax, cx| {
            syntax.highlight_file(aligned.before.clone(), &self.before_path, dark, cx)
        });
        self.after_colors = self.after.update(cx, |syntax, cx| {
            syntax.highlight_file(aligned.after.clone(), &self.after_path, dark, cx)
        });
    }
}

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
        let (before_colors, after_colors) = self
            .syntax
            .as_ref()
            .map(SideSyntax::colors)
            .unwrap_or_else(|| (Arc::from([]), Arc::from([])));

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
                                            &before_colors,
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
                                            &after_colors,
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
    colors: &[(Range<usize>, HighlightStyle)],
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
                        .child({
                            let (text, highlights) = line_text(source, cell, colors);
                            StyledText::new(text).with_highlights(highlights)
                        }),
                ),
        )
}
/// Intersect sorted whole-source byte spans with this original line, then
/// project onto the existing display-only tab expansion. Copy still uses source.
pub(super) fn line_text(
    source: &str,
    cell: Option<&Cell>,
    colors: &[(Range<usize>, HighlightStyle)],
) -> (SharedString, Vec<(Range<usize>, HighlightStyle)>) {
    let Some(cell) = cell else {
        return (SharedString::default(), Vec::new());
    };
    let line = source[cell.range.clone()].trim_end_matches(['\r', '\n']);
    let tabs: Vec<usize> = line.match_indices('\t').map(|(ix, _)| ix).collect();
    let display_offset = |offset| offset + 3 * tabs.partition_point(|tab| *tab < offset);
    let start = cell.range.start;
    let end = start + line.len();
    let first = colors.partition_point(|(range, _)| range.end <= start);
    let highlights = colors[first..]
        .iter()
        .take_while(|(range, _)| range.start < end)
        .filter_map(|(range, style)| {
            let left = range.start.max(start);
            let right = range.end.min(end);
            (left < right).then(|| {
                (
                    display_offset(left - start)..display_offset(right - start),
                    *style,
                )
            })
        })
        .collect();
    (line.replace('\t', "    ").into(), highlights)
}
use gpui_kit::prelude::FluentBuilder as _;
