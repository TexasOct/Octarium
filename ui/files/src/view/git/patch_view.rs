//! Virtualized unified diff. The opt-in belongs to an immutable file comparison.
use nsh_core::prelude::*;
use octarium_api::git::{GitDiffContent, GitPath};
use octarium_i18n::message::MessageId;
use octarium_ui_theme::style::{self, ColorRole, ModernStyled, space};

use super::{FilesModel, GitCopy, presentation, read_button, tr};
use crate::git::patch::{self, Kind, Patch, Row};

pub(super) fn patch_view<M: FilesModel>(model: Signal<M>, copy: GitCopy) -> impl IntoElement {
    let allowed = signal(None::<(String, Option<String>, GitPath)>);
    let input = computed(move || model.with(|m| m.git().diff.clone()));
    let key = computed(move || {
        input.with(|diff| {
            diff.as_ref()
                .map(|d| (d.oid.clone(), d.base.clone(), d.file.path.clone()))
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
    view()
        .flex_col()
        .min_w(px(0.0))
        .gap(px(space::XS))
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
                move || parsed.with(|p| p.as_ref().map_or(0, |p: &Patch| p.rows.len())),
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
