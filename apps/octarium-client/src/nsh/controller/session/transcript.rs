//! Native row transport over the existing production transcript projection.
//! Matching, tool pairing, hidden-source policy and completion handoff remain
//! exclusively in `octarium_ui_message::presentation`.

#![allow(dead_code, reason = "consumed when the rebuilt UI layers are wired")]
use std::{
    collections::HashMap,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Instant,
};

use octarium_api::{ServiceId, SessionKey, WorkspaceKey, snapshots::SessionSnapshot};
use octarium_domain::{session::message::MessageRole, settings::locale::SupportedLocale};
use octarium_ui_message::{
    content::{Content, ContentKind, PreparedImage},
    groups::ActivityGroups,
    input::TranscriptRead,
    locale::{self, SessionLocale},
    presentation::{
        DisplayBody, DisplayKey, DisplayRow, InformationKind, Presentation, SectionKind,
    },
};

static NEXT_SCOPE: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct RowId(u64, DisplayKey);

impl RowId {
    pub(crate) fn namespace(self) -> u64 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SectionPresentation {
    Body,
    Inset,
    Code,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TextKind {
    Plain,
    Markdown,
    Code,
    Terminal,
}

pub(crate) type SectionKey = (RowId, Option<u64>, usize, usize);

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Section {
    /// Exact source identity plus its content occurrence, not label/text identity.
    pub(crate) key: SectionKey,
    pub(crate) presentation: SectionPresentation,
    pub(crate) label: String,
    pub(crate) text: Arc<str>,
    pub(crate) kind: TextKind,
    pub(crate) language: Option<String>,
    pub(crate) formatted: Option<Arc<str>>,
    pub(crate) markdown_context: Option<Arc<str>>,
    pub(crate) image: Option<PreparedImage>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RowPresentation {
    User,
    Assistant,
    Inset,
    Notice,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TranscriptRow {
    pub(crate) id: RowId,
    pub(crate) presentation: RowPresentation,
    pub(crate) title: String,
    pub(crate) status: String,
    pub(crate) summary: String,
    pub(crate) expandable: bool,
    pub(crate) disclosure: bool,
    pub(crate) sources: Vec<(u64, u64)>,
    pub(crate) accessibility_label: String,
    pub(crate) error: bool,
    pub(crate) sections: Vec<Section>,
    pub(crate) work_started_at: Option<Instant>,
    pub(crate) group: bool,
    pub(crate) nested: bool,
    pub(crate) children: Vec<TranscriptRow>,
}

struct Projector {
    scope: (ServiceId, Option<u64>),
    namespace: u64,
    presentation: Presentation,
    groups: ActivityGroups,
    locale: SessionLocale,
    rows: Arc<Vec<TranscriptRow>>,
}

#[derive(Default)]
pub(crate) struct Transcripts(HashMap<SessionKey, Projector>);
impl Transcripts {
    pub(crate) fn clear(&mut self) {
        self.0.clear();
    }
    pub(crate) fn remove(&mut self, key: &SessionKey) {
        self.0.remove(key);
    }
    pub(crate) fn retain_workspace(
        &mut self,
        workspace: &WorkspaceKey,
        snapshots: &HashMap<SessionKey, Arc<SessionSnapshot>>,
    ) {
        // An observation only proves absence inside its own workspace. Keep
        // inactive workspaces' reading identities across ordinary navigation.
        self.0
            .retain(|key, _| &key.workspace != workspace || snapshots.contains_key(key));
    }
    pub(crate) fn project(
        &mut self,
        service: &ServiceId,
        snapshot: &SessionSnapshot,
    ) -> Arc<Vec<TranscriptRow>> {
        let scope = (
            service.clone(),
            snapshot.opening.as_ref().map(|opening| opening.incarnation),
        );
        let projector = self
            .0
            .entry(snapshot.key.clone())
            .or_insert_with(|| Projector::new(scope.clone()));
        if projector.scope != scope {
            *projector = Projector::new(scope);
        }
        let read = TranscriptRead::from_snapshot(snapshot);
        if projector.presentation.update_read(read, |_, _| true) {
            // Use the original action-chain owner, not native-side adjacency
            // heuristics. The UI alone owns open state and measured geometry.
            projector
                .groups
                .rebuild(&projector.presentation.rows, |_| false);
            projector.rows = Arc::new(
                projector
                    .groups
                    .rows
                    .iter()
                    .map(|row| {
                        let mut native = native_row(
                            projector.namespace,
                            row,
                            &projector.locale,
                            snapshot.conversation.work_started_at,
                        );
                        if let Some(group) = projector.groups.headers.get(&row.key) {
                            native.title = group.label(&projector.locale);
                            native.status = group.operations_label(&projector.locale);
                            native.summary.clear();
                            native.sections.clear();
                            native.group = true;
                            native.disclosure = true;
                            native.expandable = true;
                            native.accessibility_label =
                                format!("{} · {}", native.title, native.status);
                            native.children = group
                                .children
                                .iter()
                                .map(|child| {
                                    let mut child = native_row(
                                        projector.namespace,
                                        child,
                                        &projector.locale,
                                        snapshot.conversation.work_started_at,
                                    );
                                    child.nested = true;
                                    child
                                })
                                .collect();
                        }
                        native
                    })
                    .collect(),
            );
        }
        projector.rows.clone()
    }
}
impl Projector {
    fn new(scope: (ServiceId, Option<u64>)) -> Self {
        Self {
            scope,
            namespace: NEXT_SCOPE.fetch_add(1, Ordering::Relaxed),
            presentation: Presentation::default(),
            groups: ActivityGroups::default(),
            locale: SessionLocale::new(SupportedLocale::EnUs),
            rows: Arc::new(Vec::new()),
        }
    }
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
        title: String::new(),
        status: String::new(),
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
        work_started_at: None,
        group: false,
        nested: false,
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
                            TextKind::Plain
                        } else if block.literal_json {
                            TextKind::Code
                        } else {
                            TextKind::Markdown
                        },
                        language: block.literal_json.then(|| "json".into()),
                        formatted: None,
                        markdown_context: block.markdown_context.clone(),
                        image: block.image.clone(),
                    });
                }
            }
        }
        DisplayBody::Information(info) => {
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
            if let Some(timing) = info.execution_duration {
                native.status.push_str(&format!(
                    " · {}",
                    octarium_ui_message::work_time::duration_text(timing)
                ));
            }
            native.expandable = info.expandable;
            native.error = info.error;
            let mut sections = info.sections.iter().enumerate().collect::<Vec<_>>();
            if native.disclosure
                && info.state.is_some_and(|state| {
                    matches!(
                        state,
                        octarium_domain::ActivityState::Succeeded
                            | octarium_domain::ActivityState::Failed
                            | octarium_domain::ActivityState::Cancelled
                            | octarium_domain::ActivityState::Interrupted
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
                    );
                    if !native.disclosure {
                        section.label.clear();
                    }
                    native.sections.push(section);
                }
            }
        }
        DisplayBody::WorkDuration(elapsed) => {
            native.title = format!(
                "Worked for {}",
                octarium_ui_message::work_time::duration_text(*elapsed)
            );
        }
        DisplayBody::LiveWorkTimer => {
            native.title = "Working".into();
            native.work_started_at = started;
        }
        DisplayBody::Placeholder => {
            native.title = "Waiting for response…".into();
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
) -> Section {
    let (text_kind, presentation) = match content.kind {
        ContentKind::Code | ContentKind::Json | ContentKind::IncompleteJson => {
            (TextKind::Code, SectionPresentation::Code)
        }
        ContentKind::Terminal => (TextKind::Terminal, SectionPresentation::Code),
        ContentKind::Thinking => (TextKind::Plain, SectionPresentation::Inset),
        ContentKind::Text if content.markdown => (TextKind::Markdown, SectionPresentation::Body),
        _ => (TextKind::Plain, SectionPresentation::Body),
    };
    Section {
        key: (owner, source, section, index),
        presentation,
        label: match kind {
            SectionKind::Input => "Input",
            SectionKind::Output => "Output",
            SectionKind::Detail => "",
            SectionKind::TerminalMetadata => "",
            SectionKind::Source => "Source",
        }
        .into(),
        text: content.text.clone(),
        kind: text_kind,
        language: content.language().map(str::to_owned),
        formatted: content.formatted().map(Arc::from),
        markdown_context: None,
        image: content.image.clone(),
    }
}
