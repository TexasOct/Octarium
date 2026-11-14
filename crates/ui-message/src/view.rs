//! The one NSH message-row renderer, for parent sessions and child readings.
//!
//! Keyed native reading rows over [`crate::rows`]. Group order and children
//! come from Presentation/ActivityGroups, never UI matching. The view owns
//! disclosure, focus and native geometry only.

use std::collections::HashMap;

use nsh_core::prelude::*;
use octarium_i18n::{I18n, message::MessageId};
use octarium_ui_text::{
    TextDocument, image,
    native::{self, ReadingKind},
};
use octarium_ui_theme::style::{self, ColorRole, ModernStyled, dimension, space, typography};

mod header;
mod media;
mod reading;
mod reply;

use crate::rows::{
    ActivityVisual, RowId, RowPresentation, Section, SectionPresentation, TranscriptRow,
    find_section,
};

/// State belongs to source RowIds, not mounted branches or mutable summaries.
pub type Disclosures = Signal<HashMap<RowId, bool>>;

/// Reactive application locale, shared with the client rather than a second catalog.
pub type ViewCopy = ReadSignal<std::rc::Rc<std::cell::RefCell<I18n>>>;

/// Where a row is read. Both use the same tree, keys and revalidation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowStyle {
    /// The parent session's reading column: user rows align right with one
    /// message-level Copy; technical sections keep their raw source actions.
    Session,
    /// A child conversation inside the auxiliary pane: full-width rows. User
    /// metadata follows the shared policy; other rows have no section copy.
    Child,
}

/// NSH each keeps this owner while the source row's content signal changes.
/// `current` is the live row tree the row belongs to; actions revalidate
/// against it before acting.
pub fn message_row(
    row: ReadSignal<TranscriptRow>,
    disclosures: Disclosures,
    current: Memo<Vec<TranscriptRow>>,
    style_kind: RowStyle,
    copy: ViewCopy,
) -> AnyElement {
    when(
        move || row.with(|row| row.presentation == RowPresentation::User),
        move || user_message(row, current, style_kind, copy),
    )
    .otherwise(move || standard_message(row, disclosures, current, style_kind, copy))
    .into_element()
}

fn standard_message(
    row: ReadSignal<TranscriptRow>,
    disclosures: Disclosures,
    current: Memo<Vec<TranscriptRow>>,
    style_kind: RowStyle,
    copy: ViewCopy,
) -> AnyElement {
    let id = row.get_untracked().id;
    let open =
        computed(move || disclosures.with(|states| states.get(&id).copied().unwrap_or(false)));
    let disclosable = computed(move || row.with(header::can_disclose));
    let sections = each(
        move || row.with(|row| row.sections.clone()),
        |section| section.key,
        move |section, _| section_body(section, current, style_kind, copy, false),
    );
    let children = each(
        move || row.with(|row| row.children.clone()),
        |child| child.id,
        move |child, _| message_row(child, disclosures, current, style_kind, copy),
    );
    view()
        .flex_col()
        .min_w(px(0.0))
        .w_full()
        .modern_type(typography::BODY)
        .text_color(style::color(ColorRole::Body))
        .gap(px(space::XS))
        .child(
            view()
                .flex_row()
                .items_center()
                .min_w(px(0.0))
                .gap(px(space::XS))
                .child(header::header(
                    row,
                    disclosures,
                    current,
                    open,
                    disclosable,
                    copy,
                ))
                .child(reply::copy_action(
                    row,
                    current,
                    copy,
                    true,
                    style_kind == RowStyle::Session,
                )),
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
                .child(
                    view()
                        .flex_col()
                        .min_w(px(0.0))
                        .w_full()
                        .style_when(
                            move || row.with(|row| row.activity_visual == ActivityVisual::Thinking),
                            |s| s.text_color(style::color(ColorRole::Muted)),
                        )
                        .child(sections),
                )
                .child(
                    view()
                        .flex_col()
                        .min_w(px(0.0))
                        .w_full()
                        .gap(px(space::XS))
                        .style_when(
                            move || row.with(|row| row.group),
                            |s| {
                                s.pl(px(dimension::ACTIVITY_ICON + dimension::TOOL_ROW_GAP))
                                    .pb(px(space::SM))
                            },
                        )
                        .child(children),
                ),
        )
        .child(reply::copy_action(
            row,
            current,
            copy,
            false,
            style_kind == RowStyle::Session,
        ))
        .into_element()
}

/// User prose has no header/empty child wrapper and no in-bubble action inset.
/// The full-width group owns hover across both the bubble and reserved metadata.
fn user_message(
    row: ReadSignal<TranscriptRow>,
    current: Memo<Vec<TranscriptRow>>,
    style_kind: RowStyle,
    copy: ViewCopy,
) -> AnyElement {
    let sections = media::sections(row, current, style_kind, copy);
    let actions = each(
        move || {
            row.with(|row| {
                let sources = user_copy_sources(row);
                (!sources.is_empty())
                    .then_some((row.id, sources))
                    .into_iter()
                    .collect::<Vec<_>>()
            })
        },
        |source| source.clone(),
        move |source, _| {
            let (id, sources) = source.get_untracked();
            let raw = sources
                .iter()
                .map(|(_, text)| text.as_ref())
                .collect::<Vec<_>>()
                .join("\n\n");
            let original = TextDocument::new(format!("user-source-{id:?}"), raw.into());
            style::icon_action("copy")
                .w(px(dimension::USER_MESSAGE_METADATA_HEIGHT))
                .h(px(dimension::USER_MESSAGE_METADATA_HEIGHT))
                .opacity(0.0)
                .group_hover_named("user-message", |s| s.opacity(1.0))
                .group_focus_within_named("user-message", |s| s.opacity(1.0))
                .accessibility_label(move || {
                    Some(
                        copy.with(|i18n| i18n.borrow_mut().tr(MessageId::SubagentsCopy, &[]))
                            .into(),
                    )
                })
                .on_press(move || {
                    if current.with_untracked(|rows| {
                        crate::rows::find_row(rows, id).is_some_and(|row| {
                            row.presentation == RowPresentation::User
                                && user_copy_sources(row) == sources
                        })
                    }) {
                        original.copy_source();
                    }
                })
        },
    );
    view()
        .group_named("user-message")
        .flex_col()
        .w_full()
        .min_w(px(0.0))
        .gap(px(dimension::USER_MESSAGE_METADATA_GAP))
        .modern_type(typography::BODY)
        .child(
            view()
                .flex_col()
                .min_w(px(0.0))
                .w_full()
                .px(px(dimension::USER_MESSAGE_INSET_X))
                .py(px(dimension::USER_MESSAGE_INSET_Y))
                .bg(style::color(ColorRole::UserMessage))
                .border(px(dimension::BORDER))
                .border_color(style::color(ColorRole::UserMessageBorder))
                .text_color(style::color(ColorRole::Text))
                .rounded(px(style::shape::MESSAGE))
                .style_when(
                    move || style_kind == RowStyle::Session,
                    |s| {
                        s.w(auto())
                            .max_w(nsh_core::geometry::relative(
                                dimension::USER_MESSAGE_FRACTION,
                            ))
                            .ml(auto())
                    },
                )
                .child(sections),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_end()
                .w_full()
                .h(px(dimension::USER_MESSAGE_METADATA_HEIGHT))
                .flex_shrink(0.0)
                .gap(px(space::XS))
                .child(
                    text(move || {
                        row.with(|row| {
                            row.sent_at
                                .and_then(|sent_at| {
                                    sent_at.local_hhmm(&octarium_i18n::format::SystemTimeZone)
                                })
                                .unwrap_or_default()
                        })
                    })
                    .modern_secondary()
                    .text_color(style::color(ColorRole::Muted)),
                )
                .child(actions),
        )
        .into_element()
}

// Capture every exact source occurrence in order, including image source text.
// One message action replaces per-section duplicate buttons, not source facts.
fn user_copy_sources(row: &TranscriptRow) -> Vec<(crate::rows::SectionKey, std::sync::Arc<str>)> {
    row.sections
        .iter()
        .map(|section| (section.key, section.text.clone()))
        .collect()
}

fn section_body(
    section: ReadSignal<Section>,
    current: Memo<Vec<TranscriptRow>>,
    style_kind: RowStyle,
    copy: ViewCopy,
    user: bool,
) -> AnyElement {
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
    let kind = computed(move || section.with(|section| section.kind.clone()));
    let reading = reading_without_copy_actions(format!("reading-{key:?}"), document, kind);
    let images = media::image(section, false, copy);
    view()
        .flex_col()
        .w_full()
        .min_w(px(0.0))
        .gap(px(space::XS))
        .relative()
        // Technical source actions own a natural bottom row, never a column
        // taken from the body. Assistant prose uses the one work/reply footer.
        // Rich code owns its own single inset. ANSI/terminal payloads use
        // native plain text, so their section supplies that same frame once.
        .style_when(
            move || {
                section.with(|section| {
                    native_payload_frame(
                        &section.kind,
                        octarium_ui_text::ansi::project(&section.text).is_some(),
                    )
                })
            },
            |s| {
                s.modern_inset()
                    .p(px(space::LG))
                    .rounded(px(style::shape::CODE))
                    .border(px(dimension::BORDER))
                    .border_color(style::color(ColorRole::SoftBorder))
            },
        )
        .style_when(
            move || section.with(|section| section.presentation == SectionPresentation::Inset),
            |s| s.pl(px(space::SM)),
        )
        .child(
            text(move || section.with(|section| section.label.clone()))
                .modern_secondary()
                .min_w(px(0.0))
                .style_when(
                    move || section.with(|section| section.label.is_empty()),
                    |s| s.hidden(),
                ),
        )
        .child(reading)
        .child(images)
        .child(each(
            move || {
                if user
                    || style_kind == RowStyle::Child
                    || current.with(|rows| {
                        crate::rows::find_row(rows, key.0)
                            .is_some_and(|row| row.presentation == RowPresentation::Assistant)
                    })
                {
                    return Vec::new();
                }
                section.with(|section| vec![(section.key, section.text.clone())])
            },
            // Arc<str> compares raw values, not allocation identity.
            |source| source.clone(),
            move |source, _| {
                // Only the action owner changes on raw replacement. Its
                // callback never reads the section's mutable item signal.
                let (key, raw) = source.get_untracked();
                let original = TextDocument::new(document_key.clone(), raw.to_string().into());
                style::icon_action("copy")
                    .accessibility_label(move || {
                        Some(
                            copy.with(|i18n| i18n.borrow_mut().tr(MessageId::SubagentsCopy, &[]))
                                .into(),
                        )
                    })
                    .on_press(move || {
                        if current.with_untracked(|rows| copy_source_is_current(rows, key, &raw)) {
                            original.copy_source();
                        }
                    })
            },
        ))
        .into_element()
}

fn copy_source_is_current(rows: &[TranscriptRow], key: crate::rows::SectionKey, raw: &str) -> bool {
    find_section(rows, key).is_some_and(|live| live.text.as_ref() == raw)
}

fn native_payload_frame(kind: &ReadingKind, ansi: bool) -> bool {
    matches!(kind, ReadingKind::Terminal) || (matches!(kind, ReadingKind::Code(_)) && ansi)
}

#[cfg(test)]
mod tests;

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
                    _ => reading::project(document.prepared_markdown().document().clone()),
                }))
            })
            // Overrides PreparedMarkdown::render's default built-in Copy too,
            // including fenced blocks nested in Markdown lists/quotes.
            .code_block_actions(Vec::new())
            .render_custom(reading::render_custom)
            .styles(reading::modern_styles())
    })
    .into_element()
}
