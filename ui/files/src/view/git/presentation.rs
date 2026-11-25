//! Read-only presentation: no repository commands or mutable path targets.
use status::Group;

use super::*;

fn overview_status(view: &GitView) -> Option<&octarium_api::git::GitStatus> {
    view.overview
        .as_ref()
        .and_then(|overview| overview.status())
}

pub(super) fn status<M: FilesModel>(model: Signal<M>, copy: GitCopy) -> impl IntoElement {
    // One fold set for the whole pane: a directory the reader collapsed stays
    // collapsed in every group it appears in.
    let folded = signal(std::collections::BTreeSet::<String>::new());
    view()
        .flex_col()
        .gap(px(space::SM))
        .min_w(px(0.0))
        .child(text(move || tr(copy, MessageId::GitDiskOnly)).modern_secondary())
        .children(Group::ALL.map(|group| {
            let paths = computed(move || {
                model.with(|m| {
                    overview_status(m.git())
                        .map(|status| status::rows(&status.paths, group))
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
                .child(
                    // The tree is the only part of a pane that may grow wider
                    // than the drawer; every other line stays inside it.
                    style::quiet_scroll_x()
                        .min_w(px(0.0))
                        // A horizontal scroller lays its children out in a row:
                        // the rows must live in one column inside it.
                        .child(view().flex_col().min_w(px(0.0)).child(each(
                    move || {
                        let rows = paths.with(|rows| rows.clone());
                        changes::rows_of(
                            rows.into_iter().map(|row| {
                                (
                                    String::from_utf8_lossy(row.path.as_bytes()).into_owned(),
                                    row.change,
                                )
                            }),
                            &folded.get(),
                        )
                        .into_iter()
                        .take(200)
                        .collect::<Vec<_>>()
                    },
                    move |row| (group, row.key.clone()),
                    move |row, _| status_row(row, folded, copy),
                        ))),
                )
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

/// A changed path is drawn like a file-tree row: guides for depth, a folder that
/// folds, and the status symbol on the file itself.
fn status_row(
    row: ReadSignal<changes::ChangeRow>,
    folded: Signal<std::collections::BTreeSet<String>>,
    copy: GitCopy,
) -> impl IntoElement {
    let depth = row.get_untracked().depth;
    view()
        .flex_row()
        .items_center()
        .min_w(px(0.0))
        .h(px(dimension::FILE_TREE_ROW_HEIGHT))
        .child(dynamic(move || style::files_tree_guides(depth)))
        .child(when(move || row.get().directory, {
            let folded = folded;
            move || {
                let name = row.get().name.clone();
                let expanded = row.get().expanded;
                style::files_tree_row()
                    .flex_1()
                    .role(AccessibilityRole::Button)
                    .accessibility_state(move || nsh_core::AccessibilityState {
                        expanded: Some(row.get().expanded),
                        ..nsh_core::AccessibilityState::default()
                    })
                    .child(
                        nsh_core::element::svg(move || {
                            icons::source(&TreeProjectionKind::Directory, &name, expanded, false)
                        })
                        .size(px(dimension::FILE_TREE_ICON))
                        .flex_none(),
                    )
                    .child(
                        text(move || row.get().name.clone())
                            .flex_none()
                            .whitespace_nowrap(),
                    )
                    .on_press(move || {
                        let key = row.get_untracked().key;
                        let mut next = folded.get_untracked();
                        if !next.remove(&key) {
                            next.insert(key);
                        }
                        folded.set(next);
                    })
            }
        }))
        .child(when(move || !row.get().directory, {
            move || {
                let change = row.get().change;
                style::files_tree_row()
                    .flex_1()
                    .role(AccessibilityRole::Text)
                    .label(move || {
                        let row = row.get();
                        format!(
                            "{} · {}",
                            tr(copy, status::change_label(row.change.unwrap_or_default())),
                            row.key
                        )
                    })
                    .child(
                        text(move || {
                            row.get().change.map_or_else(String::new, |change| {
                                status::symbol(change).to_owned()
                            })
                        })
                        .modern_type(style::typography::FILE_ROW)
                        .text_color(move || {
                            style::color(match change {
                                Some(octarium_api::git::GitChange::Added)
                                | Some(octarium_api::git::GitChange::Untracked) => {
                                    style::ColorRole::Success
                                }
                                Some(octarium_api::git::GitChange::Unmerged)
                                | Some(octarium_api::git::GitChange::Deleted) => {
                                    style::ColorRole::Danger
                                }
                                _ => style::ColorRole::Warning,
                            })
                        })
                        .font_family("monospace")
                        .w(px(dimension::ICON))
                        .flex_none(),
                    )
                    .child(
                        text(move || row.get().name.clone())
                            .flex_none()
                            .whitespace_nowrap(),
                    )
            }
        }))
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
