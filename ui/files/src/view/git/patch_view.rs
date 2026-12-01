//! Virtualized unified diff. The opt-in belongs to an immutable file comparison.
use nsh_core::prelude::*;
use octarium_api::git::{GitCommitFile, GitCommitTarget, GitDiffContent};
use octarium_i18n::message::MessageId;
use octarium_ui_theme::style::{self, ColorRole, ModernStyled, space};

use super::{FilesModel, GitCopy, Submit, presentation, read_button, tiled::icon_action, tr};
use crate::git::{
    patch::{self, Kind, Patch, Row},
    reader::{GitAction, GitIntent},
};

pub(super) fn patch_view<M: FilesModel>(
    model: Signal<M>,
    copy: GitCopy,
    maximized: Option<Signal<bool>>,
    submit: Submit,
    show_files: Signal<bool>,
    preview: bool,
) -> impl IntoElement {
    let wrap = signal(false);
    let layout = signal(None::<bool>);
    let split = computed(move || {
        layout.get().unwrap_or_else(|| {
            // An attached preview stays unified by default, even in a maximized tile.
            !preview && maximized.is_some_and(|m| m.get())
        })
    });
    let native = computed(move || split.get() || wrap.get());
    let ignore = computed(move || model.with(|m| m.git().diff_ignores_whitespace));
    let allowed = signal(
        None::<(
            crate::git::reader::GitScope,
            GitCommitTarget,
            GitCommitFile,
            bool,
        )>,
    );
    let input = computed(move || model.with(|m| m.git().diff.clone()));
    let key = computed(move || {
        input.with(|diff| {
            model.with(|m| {
                Some((
                    m.git().scope.clone()?,
                    m.git().target.clone()?,
                    diff.as_ref()?.file.clone(),
                    ignore.get(),
                ))
            })
        })
    });
    let expanded = computed(move || key.get().is_some() && allowed.get() == key.get());
    let parsed = computed(move || {
        input.with(|diff| {
            let text = match &diff.as_ref()?.content {
                GitDiffContent::Text(text) => text,
                GitDiffContent::Sides { patch, .. } => patch,
                _ => return None,
            };
            Some(patch::parse_hunks(text, expanded.get()))
        })
    });
    let show_native = computed(move || {
        native.get()
            && !expanded.get()
            && parsed.with(|p| p.as_ref().is_some_and(|p| !p.limited && !p.rows.is_empty()))
    });
    let toolbar = view()
        .flex_row()
        .items_center()
        .gap(px(space::XS))
        .child(when(
            move || maximized.is_some(),
            move || {
                icon_action("panel-left", copy, MessageId::GitToggleFileList)
                    .selected(move || show_files.get())
                    .on_press(move || show_files.update(|v| *v = !*v))
            },
        ))
        .child(
            text(move || {
                input.with(|d| {
                    d.as_ref()
                        .map(|d| String::from_utf8_lossy(d.file.path.as_bytes()).into_owned())
                        .unwrap_or_default()
                })
            })
            .truncate()
            .flex_1()
            .modern_secondary(),
        )
        .child(
            icon_action("copy", copy, MessageId::GitDiffCopyPath).on_press(move || {
                if let Some(diff) = input.get_untracked() {
                    let _ = nsh_core::element::set_clipboard(
                        String::from_utf8_lossy(diff.file.path.as_bytes()).into_owned(),
                    );
                }
            }),
        )
        .child(
            icon_action("code", copy, MessageId::GitDiffIgnoreWhitespace)
                .selected(move || ignore.get())
                .disabled(move || model.with(|m| m.git().loading || m.git().diff.is_none()))
                .on_press(move || {
                    let request = model.with_untracked(|m| {
                        let git = m.git();
                        Some((
                            git.scope.clone()?,
                            git.generation,
                            git.target.clone()?,
                            git.diff.as_ref()?.file.clone(),
                        ))
                    });
                    if let Some((scope, generation, target, file)) = request {
                        let next = !ignore.get_untracked();
                        let _ = submit(GitIntent {
                            scope,
                            generation,
                            action: GitAction::Diff(target, file, next),
                        });
                    }
                }),
        )
        .child(
            icon_action("list", copy, MessageId::GitDiffWrap)
                .selected(move || wrap.get())
                .on_press(move || wrap.update(|v| *v = !*v)),
        )
        .child(
            icon_action("columns-2", copy, MessageId::GitDiffSplit)
                .selected(move || split.get())
                .on_press(move || layout.set(Some(!split.get_untracked()))),
        );
    view()
        .flex_col()
        .min_w(px(0.0))
        .gap(px(space::XS))
        .child(toolbar)
        .child(when(
            move || native.get() && expanded.get(),
            move || text(move || tr(copy, MessageId::GitDiffUnifiedFallback)).modern_secondary(),
        ))
        .child(when(
            move || show_native.get(),
            move || {
                use nsh_base::DiffLayout;
                nsh_base::diff_view()
                    .patch(move || {
                        input.with(|d| match &d.as_ref()?.content {
                            GitDiffContent::Text(patch) | GitDiffContent::Sides { patch, .. } => {
                                Some(patch.clone().into())
                            }
                            _ => None,
                        })
                    })
                    .layout(move || {
                        if split.get() {
                            DiffLayout::Split
                        } else {
                            DiffLayout::Unified
                        }
                    })
                    .language(move || {
                        input.with(|diff| {
                            Some(
                                String::from_utf8_lossy(diff.as_ref()?.file.path.as_bytes())
                                    .into_owned()
                                    .into(),
                            )
                        })
                    })
                    .soft_wrap(move || wrap.get())
                    .h(px(if preview { 200.0 } else { 420.0 }))
                    .w_full()
            },
        ))
        .child(when(
            move || parsed.with(|p| p.as_ref().is_some_and(|p| !p.limited && p.rows.is_empty())),
            move || {
                text(move || {
                    let empty_patch = input.with(|d| {
                        d.as_ref().is_some_and(|d| match &d.content {
                            GitDiffContent::Text(patch) | GitDiffContent::Sides { patch, .. } => {
                                patch.is_empty()
                            }
                            _ => false,
                        })
                    });
                    tr(
                        copy,
                        if ignore.get() && empty_patch {
                            MessageId::GitNoCommitChanges
                        } else {
                            MessageId::GitDiffMetadata
                        },
                    )
                })
                .modern_secondary()
            },
        ))
        .child(when(
            move || parsed.with(|p| p.as_ref().is_some_and(|p| p.limited)),
            move || {
                view()
                    .flex_col()
                    .child(
                        text(move || tr(copy, MessageId::GitTilePatchLimited)).modern_secondary(),
                    )
                    .child(when(
                        move || !expanded.get(),
                        move || {
                            read_button()
                                .on_press(move || allowed.set(key.get_untracked()))
                                .child(
                                    text(move || tr(copy, MessageId::GitTilePatchReveal))
                                        .modern_secondary(),
                                )
                        },
                    ))
            },
        ))
        .child(when(
            move || parsed.with(Option::is_none),
            move || {
                text(move || {
                    input.with(|d| {
                        d.as_ref()
                            .map_or_else(String::new, |d| presentation::diff_text(&d.content, copy))
                    })
                })
                .modern_secondary()
            },
        ))
        .child(
            virtual_list(
                move || {
                    parsed.with(|p| {
                        p.as_ref().map_or(
                            0,
                            |p: &Patch| {
                                if show_native.get() { 0 } else { p.rows.len() }
                            },
                        )
                    })
                },
                move |position| {
                    let bound = computed(move || {
                        parsed.with(|p| p.as_ref()?.rows.get(position.index()).cloned())
                    });
                    view()
                        .min_w(px(0.0))
                        .child(dynamic(move || bound.get().map(|row| patch_row(&row))))
                },
            )
            .viewport(ListViewport::Parent)
            .estimated_item_size(px(22.0))
            .w_full(),
        )
}

fn patch_row(row: &Row) -> impl IntoElement + use<> {
    let ink = match row.kind {
        Kind::Add => ColorRole::GitAdded,
        Kind::Delete => ColorRole::GitDeleted,
        Kind::Header => ColorRole::Accent,
        Kind::Context | Kind::Note => ColorRole::Text,
    };
    let background = match row.kind {
        Kind::Add | Kind::Delete => style::tint(ink, 0.10),
        Kind::Header => style::tint(ink, 0.12),
        _ => style::tint(ink, 0.0),
    };
    let label = |line: Option<u64>| {
        text(line.map(|line| line.to_string()).unwrap_or_default())
            .modern_type(style::typography::CODE)
            .font_family("monospace")
            .tabular_nums()
            .text_color(style::color(ColorRole::Muted))
            .w(px(40.0))
            .flex_none()
    };
    let mut contents = view().flex_row().flex_1().min_w(px(0.0)).overflow_hidden();
    let prefix = match row.kind {
        Kind::Add => "+",
        Kind::Delete => "-",
        Kind::Context => " ",
        _ => "",
    };
    let piece = |value: &str, changed: bool| {
        let word = text(value.replace('\t', "    "))
            .modern_type(style::typography::CODE)
            .font_family("monospace")
            .text_color(style::color(ink))
            .flex_none();
        view()
            .flex_none()
            .bg(style::tint(ink, if changed { 0.22 } else { 0.0 }))
            .child(word)
    };
    if !prefix.is_empty() {
        contents = contents.child(piece(prefix, false));
    }
    let mut position = 0;
    for span in &row.inline {
        if position < span.start {
            contents = contents.child(piece(&row.text[position..span.start], false));
        }
        contents = contents.child(piece(&row.text[span.clone()], true));
        position = span.end;
    }
    if position < row.text.len() {
        contents = contents.child(piece(&row.text[position..], false));
    }
    view()
        .flex_row()
        .items_center()
        .overflow_hidden()
        .w_full()
        .h(px(22.0))
        .bg(background)
        .child(label(row.old))
        .child(label(row.new))
        .child(contents)
}
