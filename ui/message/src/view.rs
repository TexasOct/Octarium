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
    markdown::FileOpenHost,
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

/// Reading-local derived state shared by every keyed row. Create once outside
/// the row `each`: reply ownership is projected once, not searched per action.
#[derive(Clone, Copy)]
pub struct Reading {
    current: Memo<Vec<TranscriptRow>>,
    replies: Memo<HashMap<RowId, reply::Reply>>,
}

impl Reading {
    pub fn new(current: Memo<Vec<TranscriptRow>>) -> Self {
        Self {
            current,
            replies: computed(move || current.with(|rows| reply::project(rows))),
        }
    }

    pub fn message_row(
        self,
        row: ReadSignal<TranscriptRow>,
        disclosures: Disclosures,
        style_kind: RowStyle,
        copy: ViewCopy,
    ) -> AnyElement {
        row_in_context(
            row,
            disclosures,
            self.current,
            self.replies,
            style_kind,
            copy,
            computed(|| false),
        )
    }
}

/// NSH each keeps this owner while the source row's content signal changes.
/// `current` is the live row tree the row belongs to; actions revalidate
/// against it before acting. For a list, create one [`Reading`] outside `each`
/// and call [`Reading::message_row`]; this single-row convenience creates its
/// own reply projection and does not share derived work across calls.
pub fn message_row(
    row: ReadSignal<TranscriptRow>,
    disclosures: Disclosures,
    current: Memo<Vec<TranscriptRow>>,
    style_kind: RowStyle,
    copy: ViewCopy,
) -> AnyElement {
    Reading::new(current).message_row(row, disclosures, style_kind, copy)
}

/// Group ancestry is independent of the session/auxiliary reading style. Keep
/// it reactive through recursion without replacing keyed child owners on open.
fn row_in_context(
    row: ReadSignal<TranscriptRow>,
    disclosures: Disclosures,
    current: Memo<Vec<TranscriptRow>>,
    replies: Memo<HashMap<RowId, reply::Reply>>,
    style_kind: RowStyle,
    copy: ViewCopy,
    grouped: Memo<bool>,
) -> AnyElement {
    when(
        move || row.with(|row| row.presentation == RowPresentation::User),
        move || user_message(row, current, style_kind, copy),
    )
    .otherwise(move || {
        standard_message(
            row,
            disclosures,
            current,
            replies,
            style_kind,
            copy,
            grouped,
        )
    })
    .into_element()
}

fn standard_message(
    row: ReadSignal<TranscriptRow>,
    disclosures: Disclosures,
    current: Memo<Vec<TranscriptRow>>,
    replies: Memo<HashMap<RowId, reply::Reply>>,
    style_kind: RowStyle,
    copy: ViewCopy,
    grouped: Memo<bool>,
) -> AnyElement {
    let id = row.get_untracked().id;
    let open =
        computed(move || disclosures.with(|states| states.get(&id).copied().unwrap_or(false)));
    let disclosable = computed(move || row.with(header::can_disclose));
    let compact = computed(move || {
        row.with(|row| {
            !row.group
                && (row.compact_info
                    || (grouped.get()
                        && header::can_disclose(row)
                        && matches!(
                            row.activity_visual,
                            ActivityVisual::Tool | ActivityVisual::Thinking | ActivityVisual::Code
                        )))
        })
    });
    let alert = computed(move || row.with(|row| row.alert));
    let child_grouped = computed(move || grouped.get() || row.with(|row| row.group));
    let sections = each(
        move || {
            row.with(|row| {
                row.sections
                    .iter()
                    .filter(|s| !compact.get() || has_section_content(s))
                    .cloned()
                    .collect::<Vec<_>>()
            })
        },
        |section| section.key,
        move |section, _| {
            let position = computed(move || {
                row.with(|row| {
                    row.sections
                        .iter()
                        .filter(|s| has_section_content(s))
                        .position(|s| s.key == section.with(|s| s.key))
                        .unwrap_or(0)
                })
            });
            let divider = computed(move || compact.get() && position.get() > 0);
            view()
                .flex_col()
                .w_full()
                .min_w(px(0.0))
                .style_when(
                    move || compact.get(),
                    |s| {
                        s.px(px(space::SM))
                            .py(px(space::XS))
                            .rounded(px(style::shape::CODE))
                    },
                )
                .style_when(
                    move || compact.get() && position.get() % 2 == 1,
                    |s| s.bg(style::color(ColorRole::Chrome)),
                )
                .style_when(
                    move || divider.get(),
                    |s| {
                        s.border_t(px(dimension::BORDER))
                            .border_color(style::color(ColorRole::SoftBorder))
                    },
                )
                .child(section_body(
                    section, row, current, style_kind, copy, false, compact,
                ))
        },
    );
    // A cold, collapsed group must not construct every descendant just to hide
    // it. Once visited, keep those owners across collapse (selection, local
    // scroll and independent child disclosure are not reconstructible here).
    let visited = std::cell::Cell::new(false);
    let is_group = row.with(|row| row.group);
    let children_rows = computed(move || row.with(|row| row.children.clone()));
    let mount_children = computed(move || {
        if !is_group || open.get() {
            visited.set(true);
        }
        visited.get()
    });
    view()
        .flex_col()
        .min_w(px(0.0))
        .w_full()
        .modern_type(typography::BODY)
        .text_color(style::color(ColorRole::Body))
        .gap(px(space::XS))
        // One surface owns header AND payload. Collapsed items and the group
        // chain stay transparent; no clipping that would cut the focus ring.
        .style_when(
            move || compact.get() && (!disclosable.get() || open.get()),
            |s| {
                s.modern_inset()
                    .rounded(px(style::shape::CODE))
                    .border(px(dimension::BORDER))
                    .border_color(style::color(ColorRole::SoftBorder))
                    .gap(px(0.0))
            },
        )
        // A folded notice or failure keeps a visible frame in its own tone.
        // The header icon carries the same tone, so severity survives collapse.
        .style_when(
            move || alert.get().is_some(),
            |s| {
                s.modern_inset()
                    .rounded(px(style::shape::CODE))
                    .border(px(dimension::BORDER))
                    .border_color(move || {
                        style::color(
                            alert
                                .get()
                                .map_or(ColorRole::SoftBorder, |level| level.color()),
                        )
                    })
                    .gap(px(space::XS))
            },
        )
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
                    replies,
                    copy,
                    true,
                    style_kind == RowStyle::Session,
                )),
        )
        // Hide, don't dispose: independently opened child rows keep their owners.
        // Only an aggregated group is a window. A single row's body (tool
        // output, notice, reply) flows with the transcript; turning prose into
        // a nested scroll area would trap reading inside the message.
        .child({
            let body = view()
                .flex_col()
                .min_w(px(0.0))
                .w_full()
                .gap(px(space::XS))
                .style_when(
                    move || compact.get(),
                    |s| {
                        s.modern_type(typography::TOOL_COMMAND)
                            .gap(px(0.0))
                            .bg(style::color(ColorRole::Pane))
                    },
                )
                .child(
                    text(move || row.with(|row| row.summary.clone()))
                        .modern_type(typography::BODY)
                        .text_color(style::color(ColorRole::Body))
                        .style_when(
                            move || compact.get(),
                            |s| {
                                s.modern_type(typography::TOOL_COMMAND)
                                    .px(px(space::SM))
                                    .py(px(space::XS))
                            },
                        )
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
                        .style_when(move || compact.get(), |s| s.gap(px(0.0)))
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
                        .child(when(
                            move || mount_children.get(),
                            move || {
                                if is_group {
                                    virtual_list(
                                        move || children_rows.with(Vec::len),
                                        move |position| {
                                            let bound = computed(move || {
                                                children_rows.with(|rows| {
                                                    rows.get(position.index()).cloned()
                                                })
                                            });
                                            each(
                                                move || bound.get().into_iter().collect::<Vec<_>>(),
                                                |child| child.id,
                                                move |child, _| {
                                                    row_in_context(
                                                        child,
                                                        disclosures,
                                                        current,
                                                        replies,
                                                        style_kind,
                                                        copy,
                                                        child_grouped,
                                                    )
                                                },
                                            )
                                        },
                                    )
                                    .keys(move || {
                                        children_rows.with(|rows| {
                                            rows.iter().map(|child| child.id).collect::<Vec<_>>()
                                        })
                                    })
                                    .viewport(ListViewport::Parent)
                                    .estimated_item_size(px(dimension::TOOL_ROW_MIN))
                                    .row_gap(px(space::XS))
                                    .w_full()
                                    .min_w(px(0.0))
                                    .into_element()
                                } else {
                                    each(
                                        move || children_rows.get(),
                                        |child| child.id,
                                        move |child, _| {
                                            row_in_context(
                                                child,
                                                disclosures,
                                                current,
                                                replies,
                                                style_kind,
                                                copy,
                                                child_grouped,
                                            )
                                        },
                                    )
                                    .into_element()
                                }
                            },
                        )),
                );
            let empty = move || {
                compact.get()
                    && row.with(|row| {
                        !row.sections.iter().any(has_section_content) && row.summary.is_empty()
                    })
            };
            if row.with(|row| row.group) {
                scroll()
                    .scrollbar(true)
                    .w_full()
                    .min_w(px(0.0))
                    .max_h(px(dimension::TOOL_GROUP_MAX))
                    .style_when(
                        move || compact.get(),
                        |s| {
                            s.bg(style::color(ColorRole::Pane))
                                .rounded_b(px(style::shape::CODE))
                                .border_t(px(dimension::BORDER))
                                .border_color(style::color(ColorRole::SoftBorder))
                        },
                    )
                    .style_when(move || disclosable.get() && !open.get(), |s| s.hidden())
                    .style_when(empty, |s| s.hidden())
                    .child(body)
                    .into_element()
            } else {
                body.style_when(
                    move || compact.get(),
                    |s| {
                        s.bg(style::color(ColorRole::Pane))
                            .rounded_b(px(style::shape::CODE))
                            .border_t(px(dimension::BORDER))
                            .border_color(style::color(ColorRole::SoftBorder))
                    },
                )
                .style_when(move || disclosable.get() && !open.get(), |s| s.hidden())
                .style_when(empty, |s| s.hidden())
                .into_element()
            }
        })
        .child(reply::copy_action(
            row,
            current,
            replies,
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
                        // Source joining/allocation is demand work, not a cost
                        // for every mounted (or collapsed) Copy affordance.
                        let raw = sources
                            .iter()
                            .map(|(_, text)| text.as_ref())
                            .collect::<Vec<_>>()
                            .join("\n\n");
                        TextDocument::new(format!("user-source-{id:?}"), raw.into()).copy_source();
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
                .rounded_tl(px(16.0))
                .rounded_tr(px(16.0))
                .rounded_bl(px(16.0))
                .rounded_br(px(5.0))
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
                .opacity(0.0)
                .group_hover_named("user-message", |s| s.opacity(1.0))
                .group_focus_within_named("user-message", |s| s.opacity(1.0))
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
    row: ReadSignal<TranscriptRow>,
    current: Memo<Vec<TranscriptRow>>,
    style_kind: RowStyle,
    copy: ViewCopy,
    user: bool,
    compact: Memo<bool>,
) -> AnyElement {
    let key = section.get_untracked().key;
    let document_key = format!("section-{key:?}");
    let document = section_document(section);
    let kind = computed(move || section.with(|section| section.kind.clone()));
    let file_host = use_context::<FileOpenHost>();
    let prose =
        computed(move || section.with(|section| section.presentation == SectionPresentation::Body));
    let reading = reading_without_copy_actions(
        format!("reading-{key:?}"),
        document,
        kind,
        compact,
        file_host,
        prose,
    );
    let images = media::image(section, false, copy);
    view()
        .flex_col()
        .w_full()
        .min_w(px(0.0))
        .gap(px(space::XS))
        .relative()
        .style_when(
            move || compact.get(),
            |s| s.modern_type(typography::TOOL_COMMAND).gap(px(space::XXS)),
        )
        // Technical source actions own a natural bottom row, never a column
        // taken from the body. Assistant prose uses the one work/reply footer.
        // Rich code owns its own single inset. ANSI/terminal payloads use
        // native plain text, so their section supplies that same frame once.
        .style_when(
            move || {
                !compact.get()
                    && section.with(|section| {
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
            move || {
                !compact.get()
                    && section.with(|section| section.presentation == SectionPresentation::Inset)
            },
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
                    || (style_kind == RowStyle::Child
                        && !row.with(|row| {
                            matches!(
                                row.activity_visual,
                                ActivityVisual::Notice | ActivityVisual::DiagnosticReport
                            )
                        }))
                    || row.with(|row| row.presentation == RowPresentation::Assistant)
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
                let document_key = document_key.clone();
                style::icon_action("copy")
                    .style_when(
                        move || compact.get(),
                        |s| {
                            s.w(px(dimension::USER_MESSAGE_METADATA_HEIGHT))
                                .h(px(dimension::USER_MESSAGE_METADATA_HEIGHT))
                        },
                    )
                    .accessibility_label(move || {
                        Some(
                            copy.with(|i18n| {
                                // Presentation follows the already-keyed owning
                                // item, not a whole-transcript search per section.
                                // Activation below still validates live source.
                                let notice =
                                    row.with(|row| row.activity_visual == ActivityVisual::Notice);
                                if notice {
                                    i18n.borrow_mut().tr(
                                        MessageId::SessionSupervisorCopySection,
                                        &[(
                                            "section",
                                            octarium_i18n::message::UiValue::Text(
                                                section.with(|s| s.label.clone()),
                                            ),
                                        )],
                                    )
                                } else {
                                    i18n.borrow_mut().tr(MessageId::SubagentsCopy, &[])
                                }
                            })
                            .into(),
                        )
                    })
                    .on_press(move || {
                        if current.with_untracked(|rows| copy_source_is_current(rows, key, &raw)) {
                            TextDocument::new(document_key.clone(), raw.clone().into())
                                .copy_source();
                        }
                    })
            },
        ))
        .into_element()
}

/// Only source/context changes invalidate lazy ANSI/Markdown preparation.
/// Labels, tool state, image occurrences and layout kinds remain reactive in
/// their own branches without replacing the immutable text request. NSH 0.5.1
/// computed equality is the boundary; this is owner-local, not a global cache.
fn section_document(section: ReadSignal<Section>) -> Memo<TextDocument> {
    let key = section.get_untracked().key;
    let display_key = format!("section-{key:?}");
    let source = computed(move || {
        section.with(|section| section.formatted.as_ref().unwrap_or(&section.text).clone())
    });
    let context = computed(move || section.with(|section| section.markdown_context.clone()));
    let context_key = format!("{display_key}-context");
    let context = computed(move || {
        context.with(|context| {
            context
                .as_ref()
                .map(|source| TextDocument::new(context_key.clone(), source.clone().into()))
        })
    });
    let retained = std::cell::RefCell::new(None::<TextDocument>);
    computed(move || {
        let source = source.get().into();
        context.with(|context| {
            if let Some(context) = context {
                *retained.borrow_mut() = None;
                TextDocument::new_fragment(display_key.clone(), source, context)
            } else {
                let previous = retained.borrow().clone();
                let document =
                    TextDocument::new_streaming(display_key.clone(), source, previous.as_ref());
                *retained.borrow_mut() = Some(document.clone());
                document
            }
        })
    })
}

fn has_section_content(section: &Section) -> bool {
    !section.text.is_empty() || section.image.is_some()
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
    compact: Memo<bool>,
    file_host: Option<FileOpenHost>,
    prose: Memo<bool>,
) -> AnyElement {
    let has_file_host = file_host.is_some();
    let plain = computed(move || {
        document.with(TextDocument::has_terminal_controls)
            || match kind.get() {
                ReadingKind::Terminal => true,
                ReadingKind::Plain => {
                    !has_file_host
                        || !prose.get()
                        || !document.with(|doc| {
                            doc.source().split_whitespace().any(|token| {
                                octarium_ui_text::markdown::file_token(token).is_some()
                            })
                        })
                }
                _ => false,
            }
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

        let file_host = file_host.clone();
        // Code participants never parse their source as Markdown, even for
        // the initial builder value. The live property below owns the document.
        octarium_ui_text::markdown::prepare("".into())
            .render(&rich_key, file_host.clone())
            .document(move || {
                Some(document.with(|document| match kind.get() {
                    ReadingKind::Code(language) => Document::new(vec![Block::CodeBlock(
                        CodeBlock::new(language, document.source().to_string()),
                    )]),
                    ReadingKind::Plain => reading::plain_file_links(document.source()),
                    _ => {
                        let mut projected = document.prepared_markdown().document().clone();
                        if has_file_host {
                            reading::link_files(&mut projected);
                        }
                        reading::project(projected)
                    }
                }))
            })
            // Overrides PreparedMarkdown::render's default built-in Copy too,
            // including fenced blocks nested in Markdown lists/quotes.
            .code_block_actions(Vec::new())
            .render_custom(move |node: &nsh_base::text_view::CustomNode| {
                reading::render_custom_in_context(node, compact, file_host.clone())
            })
            .styles(move || reading::styles_in_context(compact.get()))
    })
    .into_element()
}
