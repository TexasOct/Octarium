//! The one native row DTO and its projection, shared by parent sessions and
//! child conversations.
//!
//! Matching, tool pairing, hidden-source policy and completion handoff stay in
//! [`crate::presentation`]; action chains stay in [`crate::groups`]. This module
//! only turns their rows into immutable records a renderer can key and paint.
use std::{
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use octarium_i18n::message::{MessageId, UiValue};
use octarium_ui_text::native::ReadingKind;

use crate::{
    content::{Content, ContentKind, PreparedImage},
    domain::{ActivityState, session::message::MessageRole},
    groups::ActivityGroups,
    locale::{self, SessionLocale},
    presentation::{DisplayBody, DisplayKey, DisplayRow, InformationKind, SectionKind},
};

static NEXT_NAMESPACE: AtomicU64 = AtomicU64::new(1);

/// A fresh row namespace for one presentation owner. A replaced source never
/// inherits another reading's disclosure through an equal display key.
pub fn next_namespace() -> u64 {
    NEXT_NAMESPACE.fetch_add(1, Ordering::Relaxed)
}

/// One row identity: its presentation owner's namespace plus its display key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RowId(u64, DisplayKey);

impl RowId {
    pub fn namespace(self) -> u64 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SectionPresentation {
    Body,
    Inset,
    Code,
}

/// Owning row, source key, section index and content index.
pub type SectionKey = (RowId, Option<u64>, usize, usize);

#[derive(Clone, Debug)]
pub struct Section {
    /// Exact source identity plus its content occurrence, not label/text identity.
    pub key: SectionKey,
    pub presentation: SectionPresentation,
    pub label: String,
    pub text: Arc<str>,
    pub kind: ReadingKind,
    pub formatted: Option<Arc<str>>,
    pub markdown_context: Option<Arc<str>>,
    pub image: Option<PreparedImage>,
}

impl PartialEq for Section {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
            && self.presentation == other.presentation
            && self.label == other.label
            && self.text == other.text
            && self.kind == other.kind
            && self.formatted == other.formatted
            && self.markdown_context == other.markdown_context
            && match (&self.image, &other.image) {
                // Native request ownership includes allocation identity, not
                // byte equality. Otherwise an each item signal suppresses a
                // same-byte replacement before its immutable image key sees it.
                (Some(a), Some(b)) => {
                    a.format() == b.format() && Arc::ptr_eq(&a.shared_bytes(), &b.shared_bytes())
                }
                (None, None) => true,
                _ => false,
            }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowPresentation {
    User,
    Assistant,
    Inset,
    Notice,
}

/// Typed visual identity, independent of translated labels and outcomes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ActivityVisual {
    #[default]
    Other,
    Tool,
    Thinking,
    Code,
    Group,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TranscriptRow {
    pub id: RowId,
    pub presentation: RowPresentation,
    pub activity_visual: ActivityVisual,
    pub title: String,
    /// Localized diagnostics/counts retained for accessibility, even when a
    /// terminal tool outcome replaces the visible status text.
    pub status: String,
    pub activity_state: Option<ActivityState>,
    /// Localized active group state, separate from its neutral operation count.
    pub activity_status: String,
    /// Result-owned elapsed time, never a locally estimated tool clock.
    pub execution_duration: Option<Duration>,
    pub summary: String,
    pub expandable: bool,
    pub disclosure: bool,
    pub sources: Vec<(u64, u64)>,
    pub accessibility_label: String,
    pub error: bool,
    pub sections: Vec<Section>,
    /// Authoritative send instant, formatted only at the local-time UI boundary.
    pub sent_at: Option<octarium_i18n::format::SentAt>,
    /// Real start of the live work timer; `None` for every other row.
    pub work_started_at: Option<Instant>,
    /// Typed work footer, including settled durations and the live timer.
    /// Views may group readable reply copy here without parsing localized text.
    pub work_footer: bool,
    /// A shared `ActivityGroups` header: its children are the action chain and
    /// its own disclosure stays separate from each child's payload disclosure.
    pub group: bool,
    pub children: Vec<TranscriptRow>,
}

/// Project grouped rows into native records under one namespace.
pub fn project(
    namespace: u64,
    groups: &ActivityGroups,
    locale: &SessionLocale,
    started: Option<Instant>,
) -> Vec<TranscriptRow> {
    groups
        .rows
        .iter()
        .filter(|row| user_visible(row))
        .map(|row| {
            let mut native = native_row(namespace, row, locale, started);
            if let Some(group) = groups.headers.get(&row.key) {
                native.title = group.label(locale);
                native.status = group.operations_label(locale);
                native.summary.clear();
                native.sections.clear();
                native.group = true;
                native.activity_visual = ActivityVisual::Group;
                native.disclosure = true;
                native.expandable = true;
                native.children = group
                    .children
                    .iter()
                    .filter(|child| user_visible(child))
                    .map(|child| native_row(namespace, child, locale, started))
                    .collect();
                // The header body is cloned from the last child. It must not
                // inherit that child's outcome/duration as the whole chain's.
                native.activity_state = group_state(&native.children);
                native.execution_duration = None;
                // Keep typed outcomes/error facts, but the group summary is
                // neutral on settlement. Individual children own diagnostics.
                native.activity_status = native
                    .activity_state
                    .filter(|state| {
                        matches!(
                            state,
                            ActivityState::Running
                                | ActivityState::Queued
                                | ActivityState::WaitingForInput
                        )
                    })
                    .map(|state| locale.text(locale::activity_state(state)))
                    .unwrap_or_default();
                native.accessibility_label = format!("{} · {}", native.title, native.status);
            }
            native
        })
        .collect()
}

// Provider envelopes remain in Presentation for source fidelity, not in the
// user's reading surface. Classify by producer-owned kinds, never JSON keys.
fn user_visible(row: &DisplayRow) -> bool {
    !matches!(&row.body, DisplayBody::Information(info) if info.kind == InformationKind::Raw)
}

fn native_row(
    namespace: u64,
    row: &DisplayRow,
    locale: &SessionLocale,
    started: Option<Instant>,
) -> TranscriptRow {
    let mut native = TranscriptRow {
        id: RowId(namespace, row.key),
        presentation: RowPresentation::Notice,
        activity_visual: ActivityVisual::Other,
        title: String::new(),
        status: String::new(),
        activity_state: None,
        activity_status: String::new(),
        execution_duration: None,
        summary: String::new(),
        expandable: false,
        disclosure: false,
        sources: row
            .sources
            .iter()
            .map(|source| (namespace, source.key.0))
            .collect(),
        accessibility_label: String::new(),
        error: false,
        sections: Vec::new(),
        sent_at: row.sent_at,
        work_started_at: None,
        work_footer: false,
        group: false,
        children: Vec::new(),
    };
    match &row.body {
        DisplayBody::Prose { role, blocks } => {
            native.presentation = if *role == MessageRole::User {
                RowPresentation::User
            } else {
                RowPresentation::Assistant
            };
            native.accessibility_label = locale::role(role)
                .map(|id| locale.text(id))
                .unwrap_or_else(|| match role {
                    MessageRole::Custom(label) | MessageRole::Unknown(label) => label.clone(),
                    _ => String::new(),
                });
            for (index, block) in blocks.iter().enumerate() {
                if let Some(text) = &block.text {
                    native.sections.push(Section {
                        key: (
                            native.id,
                            row.sources.get(index).map(|source| source.key.0),
                            0,
                            index,
                        ),
                        presentation: SectionPresentation::Body,
                        label: String::new(),
                        text: text.clone(),
                        kind: if *role == MessageRole::User {
                            ReadingKind::Plain
                        } else if block.literal_json {
                            ReadingKind::Code(Some("json".into()))
                        } else {
                            ReadingKind::Markdown
                        },
                        formatted: None,
                        markdown_context: block.markdown_context.clone(),
                        image: block.image.clone(),
                    });
                }
            }
        }
        DisplayBody::Information(info) => {
            native.activity_visual = match info.kind {
                InformationKind::Tool | InformationKind::Terminal => ActivityVisual::Tool,
                InformationKind::Thinking => ActivityVisual::Thinking,
                InformationKind::ExecutionCode | InformationKind::CodePreview => {
                    ActivityVisual::Code
                }
                _ => ActivityVisual::Other,
            };
            native.disclosure = info.kind.supports_disclosure();
            native.presentation = if native.disclosure {
                RowPresentation::Inset
            } else {
                RowPresentation::Notice
            };
            native.title = info
                .label
                .clone()
                .filter(|label| !label.is_empty())
                .unwrap_or_else(|| {
                    if native.disclosure || matches!(info.kind, InformationKind::MessageError) {
                        locale::information(info, locale)
                    } else {
                        String::new()
                    }
                });
            native.summary = match (&info.summary.target, info.summary.preview.is_empty()) {
                (Some(target), false) => format!("{target} · {}", info.summary.preview),
                (Some(target), true) => target.clone(),
                (None, _) => info.summary.preview.clone(),
            };
            if !native.disclosure {
                native.summary.clear();
            }
            native.status = match &info.kind {
                InformationKind::Hook { state, live } => {
                    locale.text(locale::hook_state(*state, *live))
                }
                _ => info
                    .state
                    .map(|state| locale.text(locale::activity_state(state)))
                    .unwrap_or_default(),
            };
            native.activity_state = info.state;
            if native.activity_visual == ActivityVisual::Tool {
                native.execution_duration = info.execution_duration.or(match info.timing {
                    Some(
                        crate::domain::session::activity::ActivityTiming::Completed { elapsed }
                        | crate::domain::session::activity::ActivityTiming::Reported { elapsed },
                    ) => Some(elapsed),
                    _ => None,
                });
            } else if let Some(timing) = info.execution_duration {
                native
                    .status
                    .push_str(&format!(" · {}", crate::work_time::duration_text(timing)));
            }
            native.expandable = info.expandable;
            native.error = info.error;
            let mut sections = info
                .sections
                .iter()
                .enumerate()
                .filter(|(_, section)| section.kind != SectionKind::Source)
                .collect::<Vec<_>>();
            if native.disclosure
                && info.state.is_some_and(|state| {
                    matches!(
                        state,
                        crate::domain::ActivityState::Succeeded
                            | crate::domain::ActivityState::Failed
                            | crate::domain::ActivityState::Cancelled
                            | crate::domain::ActivityState::Interrupted
                    )
                })
                && info
                    .sections
                    .iter()
                    .any(|section| section.kind == SectionKind::Output)
            {
                sections.sort_by_key(|(_, section)| match section.kind {
                    SectionKind::Output => 0,
                    SectionKind::Detail | SectionKind::TerminalMetadata => 1,
                    SectionKind::Input => 2,
                    SectionKind::Source => 3,
                });
            }
            for (section_index, section) in sections {
                for (content_index, content) in section.contents.iter().enumerate() {
                    let mut section = native_content(
                        native.id,
                        section
                            .sources
                            .first()
                            .or_else(|| row.sources.first())
                            .map(|s| s.key.0),
                        section_index,
                        content_index,
                        section.kind,
                        content,
                        locale,
                    );
                    if !native.disclosure {
                        section.label.clear();
                    }
                    native.sections.push(section);
                }
            }
            native.expandable &= !native.sections.is_empty();
        }
        DisplayBody::WorkDuration(elapsed) => {
            native.work_footer = true;
            native.title = locale.tr(
                MessageId::SessionWorkedFor,
                &[(
                    "duration",
                    UiValue::Text(crate::work_time::duration_text(*elapsed)),
                )],
            );
        }
        DisplayBody::LiveWorkTimer => {
            native.work_footer = true;
            native.title = locale.text(MessageId::SessionWorking);
            native.work_started_at = started;
        }
        DisplayBody::Placeholder => {
            native.title = locale.text(MessageId::SessionPhaseStreaming);
        }
    }
    native
}

fn native_content(
    owner: RowId,
    source: Option<u64>,
    section: usize,
    index: usize,
    kind: SectionKind,
    content: &Content,
    locale: &SessionLocale,
) -> Section {
    let (text_kind, presentation) = match content.kind {
        ContentKind::Code | ContentKind::Json | ContentKind::IncompleteJson => (
            ReadingKind::Code(content.language().map(str::to_owned)),
            SectionPresentation::Code,
        ),
        ContentKind::Terminal => (ReadingKind::Terminal, SectionPresentation::Code),
        ContentKind::Thinking => (ReadingKind::Plain, SectionPresentation::Inset),
        ContentKind::Text if content.markdown => (ReadingKind::Markdown, SectionPresentation::Body),
        _ => (ReadingKind::Plain, SectionPresentation::Body),
    };
    Section {
        key: (owner, source, section, index),
        presentation,
        label: match kind {
            SectionKind::Input => locale.text(MessageId::SessionInput),
            SectionKind::Output => locale.text(MessageId::SessionOutput),
            SectionKind::Source => locale.text(MessageId::SessionRawRecord),
            SectionKind::Detail | SectionKind::TerminalMetadata => String::new(),
        },
        text: content.text.clone(),
        kind: text_kind,
        formatted: content.formatted().map(Arc::from),
        markdown_context: None,
        image: content.image.clone(),
    }
}

/// A chain runs only when an actual descendant runs, not when the broader
/// grouping summary considers Queued/Waiting active. Never infer success from
/// an absent state; diagnostics survive mixed terminal and unsettled children.
fn group_state(children: &[TranscriptRow]) -> Option<ActivityState> {
    use ActivityState::*;
    for state in [
        Running,
        WaitingForInput,
        Queued,
        Failed,
        Interrupted,
        Cancelled,
    ] {
        if children
            .iter()
            .any(|child| child.activity_state == Some(state))
        {
            return Some(state);
        }
    }
    (!children.is_empty()
        && children
            .iter()
            .all(|child| child.activity_state == Some(Succeeded)))
    .then_some(Succeeded)
}

/// Find one row anywhere in a row tree. `RowId` carries the namespace, so a
/// key captured from another source or a retired row cannot match.
pub fn find_row(rows: &[TranscriptRow], id: RowId) -> Option<&TranscriptRow> {
    rows.iter().find_map(|row| {
        if row.id == id {
            Some(row)
        } else {
            find_row(&row.children, id)
        }
    })
}

pub fn find_section(rows: &[TranscriptRow], key: SectionKey) -> Option<&Section> {
    find_row(rows, key.0)?
        .sections
        .iter()
        .find(|section| section.key == key)
}

#[cfg(test)]
mod tests;
