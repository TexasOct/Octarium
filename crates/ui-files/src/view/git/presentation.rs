//! Read-only presentation: no repository commands or mutable path targets.
use status::{Group, Row};

use super::*;

pub(super) fn state<M: FilesModel>(model: &M, copy: GitCopy) -> String {
    let git = model.git();
    let id = if git.scope.is_none() {
        MessageId::ShellSelectWorkspacePrompt
    } else if git.loading {
        MessageId::GitLoading
    } else if git.error.is_some() {
        if git.snapshot.is_some() {
            MessageId::GitStale
        } else if git.error.as_deref().is_some_and(|error| {
            error.starts_with("NotFound: no supported Git worktree at workspace root: ")
        }) {
            // The reader erases typed errors. Discovery failure can also mean
            // an unsupported Git version; do not claim a definite non-repository.
            MessageId::GitDiscoveryFailed
        } else {
            MessageId::GitUnavailable
        }
    } else if git
        .snapshot
        .as_ref()
        .is_some_and(|s| s.value.status.is_clean())
    {
        MessageId::GitClean
    } else if git.snapshot.is_none() {
        MessageId::GitUnavailable
    } else {
        return String::new();
    };
    tr(copy, id)
}

pub(super) fn status<M: FilesModel>(model: Signal<M>, copy: GitCopy) -> impl IntoElement {
    view()
        .flex_col()
        .gap(px(space::SM))
        .min_w(px(0.0))
        .child(
            view()
                .flex_row()
                .gap(px(space::XS))
                .items_center()
                .child(style::icon("git-branch"))
                .child(
                    text(move || {
                        model.with(|m| {
                            m.git().snapshot.as_ref().map_or_else(String::new, |s| {
                                s.value.status.head.branch.clone().unwrap_or_else(|| {
                                    tr(
                                        copy,
                                        if s.value.status.head.oid.is_some() {
                                            MessageId::GitDetached
                                        } else {
                                            MessageId::GitUnborn
                                        },
                                    )
                                })
                            })
                        })
                    })
                    .modern_type(style::typography::HEADING)
                    .flex_1()
                    .min_w(px(0.0))
                    .truncate(),
                )
                .child(
                    text(move || {
                        model.with(|m| {
                            m.git()
                                .snapshot
                                .as_ref()
                                .and_then(|s| s.value.status.head.oid.as_ref())
                                .map(|oid| oid.chars().take(8).collect::<String>())
                                .unwrap_or_default()
                        })
                    })
                    .modern_secondary()
                    .font_family("monospace"),
                ),
        )
        .child(text(move || tr(copy, MessageId::GitDiskOnly)).modern_secondary())
        .child(text(move || tr(copy, MessageId::GitStatusScope)).modern_secondary())
        .children(Group::ALL.map(|group| {
            let paths = computed(move || {
                model.with(|m| {
                    m.git()
                        .snapshot
                        .as_ref()
                        .map(|s| status::rows(&s.value.status.paths, group))
                        .unwrap_or_default()
                })
            });
            view()
                .flex_col()
                .min_w(px(0.0))
                .style_when(move || paths.with(Vec::is_empty), |s| s.hidden())
                .child(
                    text(move || {
                        let n = paths.with(Vec::len);
                        if n == 0 {
                            String::new()
                        } else {
                            count(copy, group.title(), n)
                        }
                    })
                    .modern_secondary(),
                )
                .child(each(
                    move || paths.with(|rows| rows.iter().take(200).cloned().collect::<Vec<_>>()),
                    |row| row.path.as_bytes().to_vec(),
                    move |row, _| path_row(row, copy),
                ))
                .child(
                    text(move || {
                        if paths.with(Vec::len) > 200 {
                            tr(copy, MessageId::GitStatusLimit)
                        } else {
                            String::new()
                        }
                    })
                    .modern_secondary(),
                )
        }))
}

fn path_row(row: ReadSignal<Row>, copy: GitCopy) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .min_w(px(0.0))
        .p(px(dimension::FILE_ROW_INSET))
        .gap(px(dimension::FILE_ROW_GAP))
        .modern_type(style::typography::FILE_ROW)
        .role(AccessibilityRole::Text)
        .label(move || {
            let row = row.get();
            format!(
                "{} · {}",
                tr(copy, status::change_label(row.change)),
                String::from_utf8_lossy(row.path.as_bytes())
            )
        })
        .child(
            text(move || status::symbol(row.get().change))
                .modern_type(style::typography::FILE_ROW)
                .text_color(move || {
                    style::color(match row.get().change {
                        octarium_api::git::GitChange::Added
                        | octarium_api::git::GitChange::Untracked => style::ColorRole::Success,
                        octarium_api::git::GitChange::Unmerged
                        | octarium_api::git::GitChange::Deleted => style::ColorRole::Danger,
                        _ => style::ColorRole::Warning,
                    })
                })
                .font_family("monospace")
                .w(px(dimension::ICON))
                .flex_none(),
        )
        .child(
            view()
                .flex_row()
                .flex_1()
                .min_w(px(0.0))
                .child(
                    text(move || status::path_parts(&row.get().path).0)
                        .modern_secondary()
                        .min_w(px(0.0))
                        .truncate(),
                )
                .child(
                    text(move || status::path_parts(&row.get().path).1)
                        .modern_type(style::typography::FILE_ROW)
                        .min_w(px(0.0))
                        .truncate(),
                ),
        )
}

pub(super) fn diff_text(content: &GitDiffContent, copy: GitCopy) -> String {
    match content {
        GitDiffContent::Text(patch) | GitDiffContent::Sides { patch, .. } => patch.clone(),
        GitDiffContent::Binary {
            before_bytes,
            after_bytes,
        } => format!(
            "{}\n{before_bytes} → {after_bytes}",
            tr(copy, MessageId::GitDiffBinary)
        ),
        GitDiffContent::TooLarge {
            actual_bytes,
            limit,
        } => copy.with(|i18n| {
            i18n.borrow_mut().tr(
                MessageId::GitDiffLimit,
                &[
                    ("count", UiValue::Unsigned(*actual_bytes)),
                    ("window", UiValue::Unsigned(*limit)),
                ],
            )
        }),
        GitDiffContent::UnsupportedEncoding => tr(copy, MessageId::GitDiffEncoding),
        GitDiffContent::Submodule => tr(copy, MessageId::GitDiffSubmodule),
        GitDiffContent::MetadataOnly => tr(copy, MessageId::GitDiffMetadata),
    }
}
