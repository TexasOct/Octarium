//! Repository-wide read-only history and refs. Rows virtualize without
//! converting them into fake files or parsing human-facing Git output.
use gpui_kit::{
    AnyElement, App, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, component::StyledExt as _,
    div, prelude::FluentBuilder as _, uniform_list,
};
use octarium_component::clipboard::CopyButton;
use octarium_i18n::message::MessageId;
use octarium_ui_theme::{
    MaterialTokens,
    fonts::{self, FontTarget},
    typography,
};

use super::GitPane;

fn short_oid(oid: &str) -> String {
    oid.chars().take(8).collect()
}

/// Git's timestamp is the committer time, not author time. UTC formatting is
/// deterministic and never probes the OS timezone from a row renderer.
pub(super) fn commit_date(seconds: i64) -> Option<String> {
    jiff::Timestamp::from_second(seconds)
        .ok()
        .map(|time| time.strftime("%Y-%m-%d %H:%M UTC").to_string())
}

impl GitPane {
    pub(super) fn render_log(&self, cx: &gpui_kit::Context<Self>) -> AnyElement {
        let tokens = MaterialTokens::current(cx);
        let Some(observation) = self.observation.clone() else {
            return div().into_any_element();
        };
        let primary = typography::INTERFACE_PRIMARY;
        let secondary = typography::INTERFACE_SECONDARY;
        let mono = fonts::family(FontTarget::File, cx);
        let copy_name = self.text(MessageId::GitCopyCommit);
        let view_name = self.text(MessageId::GitViewCommit);
        let pane = cx.weak_entity();
        let empty = self.text(MessageId::GitEmptyLog);
        div()
            .id("git-log-content")
            .test_support()
            .v_flex()
            .size_full()
            .min_h_0()
            .min_w_0()
            .child(
                div()
                    .id("git-log-summary")
                    .test_support()
                    .px_3()
                    .py_2()
                    .text_size(secondary.size)
                    .line_height(secondary.line_height)
                    .text_color(tokens.on_surface_variant)
                    .child(self.count(MessageId::GitLogSummary, observation.value.log.len())),
            )
            .child(if observation.value.log.is_empty() {
                div()
                    .p_3()
                    .text_size(primary.size)
                    .line_height(primary.line_height)
                    .text_color(tokens.on_surface_variant)
                    .child(empty)
                    .into_any_element()
            } else {
                let count = observation.value.log.len();
                uniform_list("git-log-list", count, move |range, _, _| {
                    range
                        .map(|ix| {
                            let commit = &observation.value.log[ix];
                            let target=commit.clone();
                            let owner=pane.clone();
                            let head =
                                observation.value.status.head.oid.as_ref() == Some(&commit.oid);
                            div()
                                .id(format!("git-log-{}", commit.oid))
                                .test_support()
                                .h(gpui_kit::rems(5.5))
                                .w_full()
                                .px_3()
                                .py_2()
                                .min_w_0()
                                .v_flex()
                                .gap_1()
                                .border_b_1()
                                .border_color(tokens.outline_variant)
                                .hover(|style| style.bg(tokens.hover))
                                .child(
                                    div()
                                        .h_flex()
                                        .gap_2()
                                        .min_w_0()
                                        .child(
                                            div()
                                                .id(format!("git-subject-{}", commit.oid))
                                                .test_support()
                                                .aria_label(commit.subject.clone())
                                                .tooltip({
                                                    let subject = commit.subject.clone();
                                                    move |window, cx| {
                                                        octarium_component::overlay::tooltip(
                                                            subject.clone(),
                                                        )
                                                        .build(window, cx)
                                                    }
                                                })
                                                .flex_1()
                                                .min_w_0()
                                                .truncate()
                                                .text_size(primary.size)
                                                .line_height(primary.line_height)
                                                .font_medium()
                                                .text_color(tokens.on_surface)
                                                .child(commit.subject.clone()),
                                        )
                                        .when(head, |row| {
                                            row.child(
                                                div()
                                                    .flex_shrink_0()
                                                    .text_size(secondary.size)
                                                    .line_height(secondary.line_height)
                                                    .text_color(tokens.on_surface_variant)
                                                    .child("HEAD"),
                                            )
                                        }),
                                )
                                .child(
                                    div()
                                        .h_flex()
                                        .gap_2()
                                        .min_w_0()
                                        .child(
                                            div()
                                                .flex_shrink_0()
                                                .font_family(mono.clone())
                                                .text_size(secondary.size)
                                                .line_height(secondary.line_height)
                                                .text_color(tokens.on_surface_variant)
                                                .child(short_oid(&commit.oid)),
                                        )
                                        .child(
                                            div()
                                                .id(format!("git-author-{}", commit.oid))
                                                .test_support()
                                                .aria_label(commit.author.clone())
                                                .tooltip({
                                                    let author = commit.author.clone();
                                                    move |window, cx| {
                                                        octarium_component::overlay::tooltip(
                                                            author.clone(),
                                                        )
                                                        .build(window, cx)
                                                    }
                                                })
                                                .flex_1()
                                                .min_w_0()
                                                .truncate()
                                                .text_size(secondary.size)
                                                .line_height(secondary.line_height)
                                                .text_color(tokens.on_surface_variant)
                                                .child(commit.author.clone()),
                                        )
                                        .child(
                                            octarium_component::controls::icon_action(format!("git-view-{}",commit.oid),gpui_kit::assets::IconName::FileText,view_name.clone())
                                                .flex_shrink_0()
                                                .on_click(move|_,window,cx| {let _=owner.update(cx,|pane,cx|{
                                                    if let Err(error)=pane.open_commit_diff(target.clone(),window,cx) {
                                                        pane.error=Some(octarium_api::BackendError::new(octarium_api::ErrorCode::ReadFailed,error));cx.notify();
                                                    }
                                                });}),
                                        )
                                        .child(
                                            CopyButton::new(
                                                format!("git-copy-{}", commit.oid),
                                                Some(commit.oid.clone().into()),
                                                copy_name.clone(),
                                            )
                                            .size(gpui_kit::rems(1.25))
                                            .icon_size(gpui_kit::rems(0.875)),
                                        ),
                                )
                                .child(
                                    div()
                                        .id(format!("git-date-{}", commit.oid))
                                        .test_support()
                                        .min_w_0()
                                        .truncate()
                                        .text_size(secondary.size)
                                        .line_height(secondary.line_height)
                                        .text_color(tokens.on_surface_variant)
                                        .child(
                                            commit_date(commit.committed_at).unwrap_or_default(),
                                        ),
                                )
                        })
                        .collect()
                })
                .track_scroll(&self.log_scroll)
                .w_full()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .into_any_element()
            })
            .into_any_element()
    }

    pub(super) fn render_branches(&self, cx: &App) -> AnyElement {
        let tokens = MaterialTokens::current(cx);
        let Some(observation) = self.observation.clone() else {
            return div().into_any_element();
        };
        if observation.value.branches.is_empty() {
            return div()
                .p_3()
                .text_size(typography::INTERFACE_PRIMARY.size)
                .line_height(typography::INTERFACE_PRIMARY.line_height)
                .text_color(tokens.on_surface_variant)
                .child(self.text(MessageId::GitNoBranches))
                .into_any_element();
        }
        let local = self.text(MessageId::GitLocalBranch);
        let remote = self.text(MessageId::GitRemoteBranch);
        let current = self.text(MessageId::GitCurrentBranch);
        let copy_name = self.text(MessageId::GitCopyBranch);
        let primary = typography::INTERFACE_PRIMARY;
        let secondary = typography::INTERFACE_SECONDARY;
        let mono = fonts::family(FontTarget::File, cx);
        // Only source indices are sorted; the shared snapshot stays immutable.
        let mut order = (0..observation.value.branches.len()).collect::<Vec<_>>();
        order.sort_by_key(|ix| {
            (
                observation.value.branches[*ix].remote,
                !observation.value.branches[*ix].current,
                *ix,
            )
        });
        uniform_list("git-branch-list", order.len(), move |range, _, _| {
            range
                .map(|row_ix| {
                    let ix = order[row_ix];
                    let branch = &observation.value.branches[ix];
                    let name = branch
                        .reference
                        .strip_prefix(if branch.remote {
                            "refs/remotes/"
                        } else {
                            "refs/heads/"
                        })
                        .unwrap_or(&branch.reference);
                    div()
                        .id(format!("git-ref-{}", branch.reference))
                        .test_support()
                        .v_flex()
                        .h(gpui_kit::rems(3.5))
                        .w_full()
                        .px_3()
                        .py_2()
                        .min_w_0()
                        .gap_1()
                        .border_b_1()
                        .border_color(tokens.outline_variant)
                        .hover(|style| style.bg(tokens.hover))
                        .child(
                            div()
                                .h_flex()
                                .gap_2()
                                .min_w_0()
                                .child(
                                    div()
                                        .id(format!("git-ref-name-{}", branch.reference))
                                        .test_support()
                                        .aria_label(branch.reference.clone())
                                        .tooltip({
                                            let reference = branch.reference.clone();
                                            move |window, cx| {
                                                octarium_component::overlay::tooltip(
                                                    reference.clone(),
                                                )
                                                .build(window, cx)
                                            }
                                        })
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .font_medium()
                                        .text_size(primary.size)
                                        .line_height(primary.line_height)
                                        .text_color(tokens.on_surface)
                                        .child(name.to_owned()),
                                )
                                .child(
                                    div()
                                        .id(format!("git-ref-kind-{}", branch.reference))
                                        .test_support()
                                        .flex_shrink_0()
                                        .text_size(secondary.size)
                                        .line_height(secondary.line_height)
                                        .text_color(tokens.on_surface_variant)
                                        .child(if branch.remote {
                                            remote.clone()
                                        } else {
                                            local.clone()
                                        }),
                                )
                                .child(
                                    CopyButton::new(
                                        format!("git-copy-ref-{}", branch.reference),
                                        Some(branch.reference.clone().into()),
                                        copy_name.clone(),
                                    )
                                    .size(gpui_kit::rems(1.25))
                                    .icon_size(gpui_kit::rems(0.875)),
                                ),
                        )
                        .child(
                            div()
                                .h_flex()
                                .gap_2()
                                .min_w_0()
                                .text_size(secondary.size)
                                .line_height(secondary.line_height)
                                .text_color(tokens.on_surface_variant)
                                .child(
                                    div()
                                        .font_family(mono.clone())
                                        .flex_shrink_0()
                                        .child(short_oid(&branch.oid)),
                                )
                                .when(branch.current, |row| {
                                    row.child(
                                        div()
                                            .id(format!("git-ref-current-{}", branch.reference))
                                            .test_support()
                                            .aria_label(current.clone())
                                            .flex_shrink_0()
                                            .tooltip({
                                                let current = current.clone();
                                                move |window, cx| {
                                                    octarium_component::overlay::tooltip(
                                                        current.clone(),
                                                    )
                                                    .build(window, cx)
                                                }
                                            })
                                            .child("HEAD"),
                                    )
                                })
                                .child(
                                    div()
                                        .id(format!("git-upstream-{}", branch.reference))
                                        .test_support()
                                        .aria_label(branch.upstream.clone().unwrap_or_default())
                                        .when_some(branch.upstream.clone(), |label, upstream| {
                                            label.tooltip(move |window, cx| {
                                                octarium_component::overlay::tooltip(
                                                    upstream.clone(),
                                                )
                                                .build(window, cx)
                                            })
                                        })
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .child(
                                            branch
                                                .upstream
                                                .as_ref()
                                                .map(|upstream| {
                                                    upstream
                                                        .strip_prefix("refs/remotes/")
                                                        .unwrap_or(upstream)
                                                        .to_owned()
                                                })
                                                .unwrap_or_default(),
                                        ),
                                ),
                        )
                })
                .collect()
        })
        .track_scroll(&self.branch_scroll)
        .size_full()
        .min_w_0()
        .min_h_0()
        .into_any_element()
    }
}
