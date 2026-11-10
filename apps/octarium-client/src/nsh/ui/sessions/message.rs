//! Keyed native reading rows over the original transcript projection.
//! Group order/children come from Presentation/ActivityGroups, never UI matching.

use std::collections::HashMap;

use nsh_base::button;
use nsh_core::prelude::*;
use octarium_ui_text::{
    TextDocument, image,
    native::{self, ReadingKind},
};

use super::super::shell::style::{self, ColorRole, ModernStyled, space, typography};
use crate::nsh::controller::session::transcript::{
    RowId, RowPresentation, Section, SectionKey, SectionPresentation, TextKind, TranscriptRow,
};

/// State belongs to source RowIds, not mounted branches or mutable summaries.
pub(crate) type Disclosures = Signal<HashMap<RowId, bool>>;

/// NSH each keeps this owner while the source row's content signal changes.
pub(crate) fn message_row(
    row: ReadSignal<TranscriptRow>,
    disclosures: Disclosures,
    current: Memo<Vec<TranscriptRow>>,
) -> AnyElement {
    let id = row.get_untracked().id;
    let open =
        computed(move || disclosures.with(|states| states.get(&id).copied().unwrap_or(false)));
    let disclosable =
        computed(move || row.with(|row| row.group || row.disclosure || row.expandable));
    let sections = each(
        move || row.with(|row| row.sections.clone()),
        |section| section.key,
        move |section, _| section_body(section, current),
    );
    let children = each(
        move || row.with(|row| row.children.clone()),
        |child| child.id,
        move |child, _| message_row(child, disclosures, current),
    );
    view()
        .flex_col()
        .min_w(px(0.0))
        .w_full()
        .gap(px(space::XS))
        .style_when(
            move || row.with(|row| row.presentation == RowPresentation::User),
            |s| {
                s.max_w(nsh_core::geometry::relative(0.84))
                    .ml(auto())
                    .p(px(space::SM))
                    .bg(style::color(ColorRole::UserMessage))
                    .rounded(px(style::shape::MESSAGE))
            },
        )
        .style_when(
            move || row.with(|row| row.presentation == RowPresentation::Inset && !row.group),
            |s| {
                s.p(px(space::SM))
                    .bg(style::color(ColorRole::Inset))
                    .rounded(px(style::shape::INPUT))
            },
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(space::XS))
                .style_when(
                    move || row.with(|row| row.title.is_empty() && row.status.is_empty()),
                    |s| s.hidden(),
                )
                .child(
                    command()
                        .disabled(move || !disclosable.get())
                        .accessibility_label(move || {
                            Some(row.with(|row| row.accessibility_label.clone()).into())
                        })
                        .on_press(move || {
                            if disclosable.get_untracked()
                                && current.with_untracked(|rows| find_row(rows, id).is_some())
                            {
                                disclosures.update(|states| {
                                    let value = states.entry(id).or_insert(false);
                                    *value = !*value;
                                });
                            }
                        })
                        .child(text(move || {
                            let title = row.with(|row| row.title.clone());
                            if disclosable.get() {
                                format!("{} {title}", if open.get() { "▾" } else { "▸" })
                            } else {
                                title
                            }
                        })),
                )
                .child(
                    text(move || row.with(|row| row.status.clone()))
                        .modern_secondary()
                        .text_color(move || {
                            style::color(if row.with(|row| row.error) {
                                ColorRole::Danger
                            } else {
                                ColorRole::Muted
                            })
                        }),
                ),
        )
        // Hide, don't dispose: independently opened child rows keep their owners.
        .child(
            view()
                .flex_col()
                .min_w(px(0.0))
                .w_full()
                .gap(px(space::XS))
                .style_when(move || disclosable.get() && !open.get(), |s| s.hidden())
                .child(
                    text(move || row.with(|row| row.summary.clone()))
                        .modern_type(typography::BODY)
                        .text_color(style::color(ColorRole::Body))
                        .style_when(
                            move || {
                                row.with(|row| row.summary.is_empty() || !row.sections.is_empty())
                            },
                            |s| s.hidden(),
                        ),
                )
                .child(sections)
                .child(children),
        )
        .into_element()
}

fn section_body(section: ReadSignal<Section>, current: Memo<Vec<TranscriptRow>>) -> AnyElement {
    let key = section.get_untracked().key;
    let document_key = format!("section-{key:?}");
    let display_key = document_key.clone();
    let document = computed(move || {
        section.with(|section| {
            let source = section
                .formatted
                .as_ref()
                .unwrap_or(&section.text)
                .to_string();
            if let Some(context) = &section.markdown_context {
                let context =
                    TextDocument::new(format!("{display_key}-context"), context.to_string().into());
                TextDocument::new_fragment(display_key.clone(), source.into(), &context)
            } else {
                TextDocument::new(display_key.clone(), source.into())
            }
        })
    });
    let kind = computed(move || {
        section.with(|section| match section.kind {
            TextKind::Markdown => ReadingKind::Markdown,
            TextKind::Code => ReadingKind::Code(section.language.clone()),
            TextKind::Terminal => ReadingKind::Terminal,
            TextKind::Plain => ReadingKind::Plain,
        })
    });
    let reading = reading_without_copy_actions(format!("reading-{key:?}"), document, kind);
    let images = each(
        move || {
            section.with(|section| {
                section
                    .image
                    .as_ref()
                    .map(|_| section.clone())
                    .into_iter()
                    .collect::<Vec<Section>>()
            })
        },
        |section| {
            // A mounted image owns one immutable payload. A replacement gets a
            // fresh owner; unchanged shared bytes retain the native admission.
            (
                section.key,
                section.image.as_ref().map(|image| {
                    (
                        image.shared_bytes().as_ptr() as usize,
                        image.format().mime_type(),
                    )
                }),
                section.label.clone(),
            )
        },
        move |payload, _| {
            let payload = payload.get_untracked();
            let image = payload.image.as_ref().expect("image branch has payload");
            image::mount(
                format!(
                    "image-{:?}-{:p}",
                    payload.key,
                    image.shared_bytes().as_ptr()
                ),
                image::ImageRequest::new(
                    image.shared_bytes(),
                    image.format().mime_type(),
                    payload.label,
                ),
            )
        },
    );
    view()
        .flex_col()
        .w_full()
        .min_w(px(0.0))
        .gap(px(space::XS))
        .style_when(
            move || {
                section.with(|section| {
                    matches!(
                        section.presentation,
                        SectionPresentation::Code | SectionPresentation::Inset
                    )
                })
            },
            |s| {
                s.p(px(space::XS))
                    .bg(style::color(ColorRole::Inset))
                    .rounded(px(style::shape::CODE))
            },
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(space::XS))
                .child(
                    text(move || section.with(|section| section.label.clone()))
                        .modern_secondary()
                        .flex_1()
                        .min_w(px(0.0)),
                )
                .child(each(
                    move || section.with(|section| vec![(section.key, section.text.clone())]),
                    // Arc<str> compares raw values, not allocation identity.
                    |source| source.clone(),
                    move |source, _| {
                        // Only the action owner changes on raw replacement. Its
                        // callback never reads the section's mutable item signal.
                        let (key, raw) = source.get_untracked();
                        let original =
                            TextDocument::new(document_key.clone(), raw.to_string().into());
                        command()
                            .on_press(move || {
                                if current.with_untracked(|rows| {
                                    find_section(rows, key).is_some_and(|live| live.text == raw)
                                }) {
                                    original.copy_source();
                                }
                            })
                            .child(text("Copy source"))
                    },
                )),
        )
        .child(reading)
        .child(images)
        .into_element()
}

/// Keep native document updates and existing safe link routing, but never
/// advertise NSH's built-in Copy/check action for a void clipboard submission.
fn reading_without_copy_actions(
    key: String,
    document: Memo<TextDocument>,
    kind: Memo<ReadingKind>,
) -> AnyElement {
    let plain = computed(move || {
        matches!(kind.get(), ReadingKind::Plain | ReadingKind::Terminal)
            || document
                .with(|document| octarium_ui_text::ansi::project(document.source()).is_some())
    });
    let rich_key = key.clone();
    when(plain, move || {
        // This branch can only select the adapter's plain/ANSI path, which
        // contains no rich code actions, even for ANSI in Markdown/code input.
        native::reading(
            key.clone(),
            move || document.get(),
            || ReadingKind::Terminal,
            None,
        )
    })
    .otherwise(move || {
        use nsh_base::text_view::{Block, CodeBlock, Document};

        document
            .get_untracked()
            .prepared_markdown()
            .render(&rich_key, None)
            .document(move || {
                Some(document.with(|document| match kind.get() {
                    ReadingKind::Code(language) => Document::new(vec![Block::CodeBlock(
                        CodeBlock::new(language, document.source().to_string()),
                    )]),
                    _ => document.prepared_markdown().document().clone(),
                }))
            })
            // Overrides PreparedMarkdown::render's default built-in Copy too,
            // including fenced blocks nested in Markdown lists/quotes.
            .code_block_actions(Vec::new())
    })
    .into_element()
}

pub(crate) fn find_row(rows: &[TranscriptRow], id: RowId) -> Option<&TranscriptRow> {
    rows.iter().find_map(|row| {
        if row.id == id {
            Some(row)
        } else {
            find_row(&row.children, id)
        }
    })
}

fn find_section(rows: &[TranscriptRow], key: SectionKey) -> Option<&Section> {
    find_row(rows, key.0)?
        .sections
        .iter()
        .find(|section| section.key == key)
}

fn command() -> nsh_base::ButtonElement {
    button()
        .min_h(px(style::dimension::CONTROL))
        .px(px(space::XS))
        .rounded(px(style::shape::CONTROL))
        .text_color(style::color(ColorRole::Muted))
        .modern_type(typography::SECONDARY)
        .hover(|s| s.bg(style::color(ColorRole::Inset)))
        .active(|s| s.opacity(0.7))
        .focus(|s| s.bg(style::color(ColorRole::Raised)))
        .disabled_style(|s| s.opacity(0.6))
}
