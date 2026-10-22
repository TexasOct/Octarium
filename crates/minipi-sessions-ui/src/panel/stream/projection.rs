//! Cached source-to-display projection. Domain order remains untouched.
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::rc::Rc;

use super::content::{self, Content};
use super::tool_summary::{self, ToolSummary};
use crate::domain::session::message::{
    ContentBlock, MessageRole, MessageVisibility, NormalizedMessage,
};
use crate::domain::{ActivityKind, ActivityState, ConversationPhase, TimelineItem};
use crate::resource::{StoredRevision, TranscriptRead};
#[cfg(test)]
use crate::sessions::SessionResource;
use minipi_domain::session::provenance::BlockIdentity;

#[cfg(test)]
#[path = "projection/tests.rs"]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct SourceKey(pub(super) u64);
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct DisplayKey(pub(super) u64);
impl DisplayKey {
    pub(super) fn disclosure(self) -> String {
        format!("session-display-{}", self.0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct SourceRef {
    pub(super) key: SourceKey,
    pub(super) timeline_index: Option<usize>,
    pub(super) epoch: Option<u64>,
    pub(super) block_index: usize,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum SectionKind {
    Input,
    Output,
    Detail,
}
#[derive(Clone, Debug, PartialEq)]
pub(super) struct DetailSection {
    pub(super) kind: SectionKind,
    pub(super) sources: Vec<SourceRef>,
    pub(super) contents: Vec<Content>,
}
#[derive(Clone, Debug, PartialEq)]
pub(super) enum InformationKind {
    Tool,
    Thinking,
    Terminal,
    Notice(crate::domain::session::message::ExtensionNotificationLevel),
    /// A failure record with its typed origin. The origin, not the message
    /// text, decides whether the row can offer a retry.
    Diagnostic(crate::domain::DiagnosticOrigin),
    /// Error metadata owned by an original message, including an empty failure.
    MessageError,
    Marker(crate::domain::MarkerKind),
    Raw,
    Image,
    Message(MessageRole),
}
impl InformationKind {
    pub(super) fn is_tool(&self) -> bool {
        matches!(self, Self::Tool | Self::Terminal)
    }
    pub(super) fn supports_disclosure(&self) -> bool {
        self.is_tool() || matches!(self, Self::Thinking)
    }
}
#[derive(Clone, Debug, PartialEq)]
pub(super) struct InformationModel {
    pub(super) kind: InformationKind,
    pub(super) label: Option<String>,
    pub(super) summary: ToolSummary,
    pub(super) sections: Vec<DetailSection>,
    pub(super) expandable: bool,
    pub(super) error: bool,
    pub(super) state: Option<crate::domain::ActivityState>,
}
#[derive(Clone, Debug, PartialEq)]
pub(super) enum DisplayBody {
    Prose {
        role: MessageRole,
        blocks: Vec<ProseBlock>,
    },
    Information(InformationModel),
    WorkDuration(std::time::Duration),
    Placeholder,
}

/// One cached prose block, with the renderer decision the projection already made.
///
/// `literal_json` says this block is a literal JSON body rather than Markdown. The
/// projection settles that once; the render path used to re-parse every block on
/// every row render, which is what made expanding a large tool result stutter.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct ProseBlock {
    pub(super) document: super::document::DocumentSlot,
    /// The block's own text, already shared. A repaint then clones a refcount
    /// instead of copying the payload, and one tool result in this workspace can
    /// hold tens of kilobytes. `None` for a block kind this row does not render.
    pub(super) text: Option<gpui_kit::SharedString>,
    pub(super) literal_json: bool,
    pub(super) image: Option<content::PreparedImage>,
}

/// Classify prose blocks once, while the row is being projected.
pub(super) fn prose_blocks(blocks: &[ContentBlock]) -> Vec<ProseBlock> {
    blocks
        .iter()
        .map(|block| match block {
            ContentBlock::Text(text) => ProseBlock {
                document: Default::default(),
                literal_json: serde_json::from_str::<serde_json::Value>(text).is_ok(),
                text: Some(gpui_kit::SharedString::from(text.as_str())),
                image: None,
            },
            ContentBlock::Image { .. } => {
                let prepared = Content::blocks(std::slice::from_ref(block), false).remove(0);
                ProseBlock {
                    document: Default::default(),
                    literal_json: false,
                    text: Some(prepared.text),
                    image: prepared.image,
                }
            }
            _ => ProseBlock {
                document: Default::default(),
                literal_json: false,
                text: None,
                image: None,
            },
        })
        .collect()
}
#[derive(Clone, Debug, PartialEq)]
pub(super) struct DisplayRow {
    pub(super) key: DisplayKey,
    pub(super) sources: Vec<SourceRef>,
    pub(super) body: DisplayBody,
}
#[derive(Clone, Debug, PartialEq)]
enum Operation {
    Call(String),
    Result(String),
    Boundary,
    Annotation,
}
#[derive(Clone, Debug)]
struct Atom {
    row: DisplayRow,
    operation: Operation,
    identity: BlockIdentity,
    visible: bool,
}
#[derive(Clone)]
struct CachedItem {
    value: Rc<TimelineItem>,
    atoms: Vec<Atom>,
}

#[derive(Default)]
pub(super) struct Presentation {
    next: u64,
    source_revision: Option<StoredRevision>,
    stream_revision: Option<StoredRevision>,
    committed: Vec<CachedItem>,
    stream: Vec<Atom>,
    stream_epoch: Option<(u64, Option<u64>)>,
    pub(super) rows: Vec<DisplayRow>,
    /// Current display indexes and their exact tool IDs. State-only events can
    /// refresh these headers without reformatting or rematching history.
    tool_rows: Vec<(usize, String, Option<ActivityState>)>,
    observed_tool_states: HashMap<String, ActivityState>,
    observed_phase: Option<ConversationPhase>,
    pub(super) revision: u64,
    pub(super) pending: bool,
    placeholder_key: Option<DisplayKey>,
    projected_sources: Option<StoredRevision>,
    stream_display: HashMap<SourceKey, usize>,
    pub(super) previous_rows: Option<Vec<DisplayRow>>,
    pub(super) changed_rows: Option<Vec<usize>>,
    stream_topology: Vec<(Operation, BlockIdentity, DisplayKey, bool)>,
    stream_call_ids: Vec<String>,
    projected_placeholder: bool,
    pending_pairs: Vec<(DisplayRow, DisplayRow)>,
    call_counts: HashMap<String, usize>,
    result_counts: HashMap<String, usize>,
    stream_source_revision: Option<StoredRevision>,
    #[cfg(test)]
    pub(super) committed_visits: usize,
    #[cfg(test)]
    pub(super) formatted_atoms: usize,
    #[cfg(test)]
    pub(super) matched_atoms: usize,
}

fn message(item: &TimelineItem) -> Option<&NormalizedMessage> {
    match item {
        TimelineItem::Message(m) | TimelineItem::HistoryMessage(m) => Some(m),
        _ => None,
    }
}
fn equivalent(a: &TimelineItem, b: &TimelineItem) -> bool {
    match (message(a), message(b)) {
        (Some(a), Some(b)) => a == b,
        _ => a == b,
    }
}
fn fingerprint(item: &TimelineItem) -> u64 {
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    if let Some(message) = message(item) {
        format!("{message:?}").hash(&mut hash);
    } else {
        format!("{item:?}").hash(&mut hash);
    }
    hash.finish()
}

/// Standalone terminal records carry exit/cancellation metadata rather than a
/// ToolResult's isError flag. This changes display only; original data is kept.
fn terminal_state(message: &NormalizedMessage) -> ActivityState {
    let field = |name: &str| {
        message
            .raw
            .get(name)
            .or_else(|| {
                message
                    .details
                    .as_ref()
                    .and_then(|details| details.get(name))
            })
            .or_else(|| {
                message
                    .raw
                    .get("details")
                    .and_then(|details| details.get(name))
            })
    };
    if message.was_aborted()
        || field("cancelled").and_then(serde_json::Value::as_bool) == Some(true)
    {
        ActivityState::Cancelled
    } else if message.was_failed()
        || field("exitCode")
            .and_then(serde_json::Value::as_i64)
            .is_some_and(|code| code != 0)
    {
        ActivityState::Failed
    } else {
        ActivityState::Succeeded
    }
}

impl Presentation {
    fn append_output(input: &mut InformationModel, output: &InformationModel) {
        let mut sections = output.sections.clone();
        if !output.error {
            for section in &mut sections {
                if section.kind == SectionKind::Output {
                    for content in &mut section.contents {
                        content
                            .read_output(input.label.as_deref(), input.summary.target.as_deref());
                    }
                }
            }
        }
        input.sections.extend(sections);
        input.error |= output.error;
        input.state = output.state.or(input.state);
    }

    fn allocate(&mut self) -> (SourceKey, DisplayKey) {
        self.next += 1;
        let source = SourceKey(self.next);
        self.next += 1;
        (source, DisplayKey(self.next))
    }

    fn atom(
        &mut self,
        timeline_index: Option<usize>,
        epoch: Option<u64>,
        block_index: usize,
        body: DisplayBody,
        operation: Operation,
        identity: BlockIdentity,
    ) -> Atom {
        #[cfg(test)]
        {
            self.formatted_atoms += 1;
        }
        let (source, key) = self.allocate();
        let source = SourceRef {
            key: source,
            timeline_index,
            epoch,
            block_index,
        };
        let mut row = DisplayRow {
            key,
            sources: vec![source.clone()],
            body,
        };
        if let DisplayBody::Information(info) = &mut row.body {
            for section in &mut info.sections {
                section.sources = vec![source.clone()];
            }
        }
        Atom {
            row,
            operation,
            identity,
            visible: true,
        }
    }

    fn info(
        kind: InformationKind,
        label: Option<String>,
        preview: String,
        contents: Vec<Content>,
        section: SectionKind,
        expandable: bool,
    ) -> DisplayBody {
        let expandable = expandable && kind.supports_disclosure();
        DisplayBody::Information(InformationModel {
            kind,
            label,
            summary: ToolSummary {
                target: None,
                preview,
            },
            sections: vec![DetailSection {
                kind: section,
                sources: vec![],
                contents,
            }],
            expandable,
            error: false,
            state: None,
        })
    }

    fn block(
        &mut self,
        block: &ContentBlock,
        role: &MessageRole,
        index: Option<usize>,
        epoch: Option<u64>,
        position: usize,
    ) -> Atom {
        let (body, operation) = match block {
            ContentBlock::Text(_) if matches!(role, MessageRole::Assistant | MessageRole::User) => {
                (
                    DisplayBody::Prose {
                        role: role.clone(),
                        blocks: prose_blocks(std::slice::from_ref(block)),
                    },
                    Operation::Boundary,
                )
            }
            ContentBlock::Text(text) | ContentBlock::Thinking(text) => (
                Self::info(
                    if matches!(block, ContentBlock::Thinking(_)) {
                        InformationKind::Thinking
                    } else {
                        InformationKind::Message(role.clone())
                    },
                    None,
                    if matches!(block, ContentBlock::Thinking(_)) {
                        String::new()
                    } else {
                        tool_summary::bounded(text)
                    },
                    vec![Content::text(text.clone())],
                    SectionKind::Detail,
                    true,
                ),
                Operation::Boundary,
            ),
            ContentBlock::ToolCall {
                id,
                name,
                arguments,
                argument_buffer,
            } => {
                let mut body = Self::info(
                    InformationKind::Tool,
                    Some(name.clone()),
                    String::new(),
                    vec![Content::arguments(arguments, argument_buffer)],
                    SectionKind::Input,
                    true,
                );
                if let DisplayBody::Information(info) = &mut body {
                    info.summary = tool_summary::input(name, arguments, argument_buffer);
                    if matches!(name.as_str(), "bash" | "Bash" | "exec" | "functions.bash") {
                        info.kind = InformationKind::Terminal;
                        info.sections[0].contents = arguments
                            .get("command")
                            .and_then(serde_json::Value::as_str)
                            .map(|command| vec![Content::terminal(command)])
                            .unwrap_or_else(|| info.sections[0].contents.clone());
                    }
                }
                (body, Operation::Call(id.clone()))
            }
            ContentBlock::Unknown(raw) => (
                Self::info(
                    InformationKind::Raw,
                    None,
                    tool_summary::value_preview(raw),
                    vec![Content::json(raw)],
                    SectionKind::Detail,
                    true,
                ),
                Operation::Boundary,
            ),
            ContentBlock::Image { mime_type, .. } => (
                Self::info(
                    InformationKind::Image,
                    mime_type.clone(),
                    String::new(),
                    Content::blocks(std::slice::from_ref(block), false),
                    SectionKind::Detail,
                    false,
                ),
                Operation::Boundary,
            ),
        };
        let mut atom = self.atom(
            index,
            epoch,
            position,
            body,
            operation,
            BlockIdentity::of(block),
        );
        atom.visible = !matches!(block, ContentBlock::Thinking(text) if text.trim().is_empty());
        atom
    }

    fn item(&mut self, item: &TimelineItem, index: usize) -> Vec<Atom> {
        if let Some(message) = message(item) {
            if message.visibility == MessageVisibility::Hidden {
                return vec![];
            }
            if matches!(
                message.role,
                MessageRole::ToolResult | MessageRole::BashExecution
            ) {
                let terminal = message.role == MessageRole::BashExecution
                    || matches!(message.tool_name.as_deref(), Some("bash" | "Bash" | "exec"));
                let kind = if terminal {
                    InformationKind::Terminal
                } else {
                    InformationKind::Tool
                };
                let mut contents = Content::blocks(&message.blocks, terminal);
                let mut metadata = content::metadata(
                    &message.raw,
                    message.details.as_ref(),
                    &message.blocks,
                    &message.role,
                );
                // An unproven content envelope owns the entire payload once.
                if metadata.owns_payload {
                    contents = std::mem::take(&mut metadata.contents);
                }
                if let Some(error) = message.failure_message()
                    && !contents
                        .iter()
                        .any(|content| content.text.as_ref() == error)
                {
                    contents.push(Content::text(error.to_owned()));
                }
                let mut summary = message
                    .blocks
                    .iter()
                    .find_map(|b| match b {
                        ContentBlock::Text(t) => Some(
                            if let Ok(value) = serde_json::from_str::<serde_json::Value>(t) {
                                let mut summary = tool_summary::input(
                                    message.tool_name.as_deref().unwrap_or_default(),
                                    &value,
                                    "",
                                );
                                if summary.preview.is_empty() && summary.target.is_none() {
                                    summary.preview = tool_summary::value_preview(&value);
                                }
                                summary
                            } else {
                                ToolSummary {
                                    target: None,
                                    preview: tool_summary::bounded(t),
                                }
                            },
                        ),
                        _ => None,
                    })
                    .unwrap_or_default();
                if terminal
                    && let Some(command) = message
                        .raw
                        .get("command")
                        .and_then(serde_json::Value::as_str)
                        .filter(|command| !command.trim().is_empty())
                {
                    summary = ToolSummary {
                        target: None,
                        preview: tool_summary::bounded(command),
                    };
                }
                let mut body = Self::info(
                    kind,
                    message.tool_name.clone(),
                    summary.preview.clone(),
                    contents,
                    SectionKind::Output,
                    true,
                );
                if let DisplayBody::Information(info) = &mut body {
                    info.summary = summary;
                    info.error = message.is_error || message.was_failed();
                    let state = if message.role == MessageRole::BashExecution {
                        terminal_state(message)
                    } else if info.error {
                        ActivityState::Failed
                    } else {
                        ActivityState::Succeeded
                    };
                    info.state = Some(state);
                    info.error |= state == ActivityState::Failed;
                    if message.role == MessageRole::BashExecution {
                        info.label = Some("bash".into());
                        if let Some(command) = message
                            .raw
                            .get("command")
                            .and_then(serde_json::Value::as_str)
                        {
                            info.sections.insert(
                                0,
                                DetailSection {
                                    kind: SectionKind::Input,
                                    sources: vec![],
                                    contents: vec![Content::terminal(command)],
                                },
                            );
                        }
                    }
                }
                let op = if message.role == MessageRole::ToolResult {
                    Operation::Result(message.tool_call_id.clone().unwrap_or_default())
                } else {
                    Operation::Boundary
                };
                let identity = message
                    .blocks
                    .first()
                    .map(BlockIdentity::of)
                    .unwrap_or(BlockIdentity::Unknown);
                let mut atom = self.atom(Some(index), None, 0, body, op, identity);
                if message.blocks.is_empty()
                    && message.failure_message().is_none()
                    && !metadata.owns_payload
                {
                    atom.visible = false;
                    atom.operation = Operation::Boundary;
                }
                atom.row.sources = (0..message.blocks.len().max(1))
                    .map(|block_index| SourceRef {
                        block_index,
                        ..atom.row.sources[0].clone()
                    })
                    .collect();
                if let DisplayBody::Information(info) = &mut atom.row.body {
                    for section in &mut info.sections {
                        section.sources = atom.row.sources.clone();
                    }
                }
                return vec![atom];
            }
            // Text and image blocks share one user bubble and source mapping.
            if message.role == MessageRole::User
                && message
                    .blocks
                    .iter()
                    .all(|b| matches!(b, ContentBlock::Text(_) | ContentBlock::Image { .. }))
            {
                let mut atom = self.atom(
                    Some(index),
                    None,
                    0,
                    DisplayBody::Prose {
                        role: message.role.clone(),
                        blocks: prose_blocks(&message.blocks),
                    },
                    Operation::Boundary,
                    message
                        .blocks
                        .first()
                        .map(BlockIdentity::of)
                        .unwrap_or(BlockIdentity::Text),
                );
                atom.visible = !message.blocks.is_empty();
                atom.row.sources = (0..message.blocks.len().max(1))
                    .map(|block_index| SourceRef {
                        block_index,
                        ..atom.row.sources[0].clone()
                    })
                    .collect();
                return vec![atom];
            }
            let mut atoms: Vec<_> = message
                .blocks
                .iter()
                .enumerate()
                .map(|(position, block)| {
                    self.block(block, &message.role, Some(index), None, position)
                })
                .collect();
            if message.role != MessageRole::Assistant {
                for atom in &mut atoms {
                    atom.operation = Operation::Boundary;
                }
            }
            if atoms.is_empty() {
                let mut atom = self.atom(
                    Some(index),
                    None,
                    0,
                    Self::info(
                        InformationKind::Message(message.role.clone()),
                        None,
                        String::new(),
                        vec![],
                        SectionKind::Detail,
                        false,
                    ),
                    Operation::Boundary,
                    BlockIdentity::Unknown,
                );
                atom.visible = false;
                atoms.push(atom);
            }
            if message.role == MessageRole::Assistant && message.was_failed() {
                let contents = message
                    .failure_message()
                    .map(|error| Content::text(error.to_owned()))
                    .into_iter()
                    .collect();
                // This metadata gets its own key after the original blocks. It
                // has no streaming-block handoff and never alters source bytes.
                atoms.push(self.atom(
                    Some(index),
                    None,
                    message.blocks.len(),
                    Self::info(
                        InformationKind::MessageError,
                        None,
                        String::new(),
                        contents,
                        SectionKind::Detail,
                        false,
                    ),
                    Operation::Boundary,
                    BlockIdentity::Unknown,
                ));
            }
            if matches!(
                message.role,
                MessageRole::User | MessageRole::Assistant | MessageRole::System
            ) {
                return atoms;
            }
            // An unproven content envelope owns the entire payload once; its
            // distinct metadata is not rendered as a second section.
            let metadata = content::metadata(
                &message.raw,
                message.details.as_ref(),
                &message.blocks,
                &message.role,
            );
            if metadata.owns_payload
                || (message.blocks.is_empty()
                    && matches!(message.role, MessageRole::Unknown(_))
                    && !message.raw.is_null())
            {
                atoms.clear();
                let mut atom = self.atom(
                    Some(index),
                    None,
                    message.blocks.len(),
                    Self::info(
                        InformationKind::Raw,
                        None,
                        String::new(),
                        vec![Content::json(&message.raw)],
                        SectionKind::Detail,
                        true,
                    ),
                    Operation::Boundary,
                    BlockIdentity::Unknown,
                );
                atom.row.sources = (0..message.blocks.len().max(1))
                    .map(|block_index| SourceRef {
                        block_index,
                        ..atom.row.sources[0].clone()
                    })
                    .collect();
                if let DisplayBody::Information(info) = &mut atom.row.body {
                    for section in &mut info.sections {
                        section.sources = atom.row.sources.clone();
                    }
                }
                atoms.push(atom);
            }
            return atoms;
        }
        let body = match item {
            TimelineItem::WorkDuration(elapsed) => DisplayBody::WorkDuration(*elapsed),
            TimelineItem::Marker(marker) => {
                let contents = Content::marker_details(
                    marker.kind,
                    marker.detail.as_deref(),
                    marker.raw.as_ref(),
                );
                let mut body = Self::info(
                    InformationKind::Marker(marker.kind),
                    Some(marker.title.clone()),
                    tool_summary::bounded(marker.detail.as_deref().unwrap_or_default()),
                    contents,
                    SectionKind::Detail,
                    marker.raw.is_some()
                        || marker
                            .detail
                            .as_ref()
                            .is_some_and(|s| s.chars().count() > 60),
                );
                if let DisplayBody::Information(info) = &mut body {
                    info.state = marker.state;
                }
                body
            }
            TimelineItem::Notification { message, level } => Self::info(
                InformationKind::Notice(level.clone()),
                None,
                tool_summary::bounded(message),
                vec![Content::text(message.clone())],
                SectionKind::Detail,
                message.chars().count() > 60
                    || message.chars().any(char::is_whitespace)
                        && tool_summary::bounded(message) != *message,
            ),
            TimelineItem::Diagnostic { message, origin } => Self::info(
                InformationKind::Diagnostic(*origin),
                None,
                tool_summary::bounded(message),
                vec![Content::text(message.clone())],
                SectionKind::Detail,
                message.chars().count() > 60
                    || message.chars().any(char::is_whitespace)
                        && tool_summary::bounded(message) != *message,
            ),
            TimelineItem::Unknown(item) => Self::info(
                InformationKind::Raw,
                Some(item.label.clone()),
                tool_summary::value_preview(&item.raw),
                vec![Content::json(&item.raw)],
                SectionKind::Detail,
                true,
            ),
            _ => unreachable!(),
        };
        vec![self.atom(
            Some(index),
            None,
            0,
            body,
            // A local timing annotation must not sever an ask/confirm tool's
            // call/result correlation when that tool pauses for user input.
            if matches!(item, TimelineItem::WorkDuration(_)) {
                Operation::Annotation
            } else {
                Operation::Boundary
            },
            BlockIdentity::Unknown,
        )]
    }

    fn remap(atoms: &mut [Atom], index: usize) {
        for atom in atoms {
            for source in &mut atom.row.sources {
                source.timeline_index = Some(index);
                source.epoch = None;
            }
            if let DisplayBody::Information(info) = &mut atom.row.body {
                for section in &mut info.sections {
                    for source in &mut section.sources {
                        source.timeline_index = Some(index);
                        source.epoch = None;
                    }
                }
            }
        }
    }

    fn refresh_sources(&mut self, revision: TranscriptRead<'_>) {
        if self
            .source_revision
            .as_ref()
            .is_some_and(|old| revision.sources.matches(old))
        {
            return;
        }
        let timeline = revision.timeline;
        self.call_counts.clear();
        self.result_counts.clear();
        for item in timeline {
            if let Some(message) =
                message(item).filter(|m| m.visibility == MessageVisibility::Visible)
            {
                for block in &message.blocks {
                    if let ContentBlock::ToolCall { id, .. } = block {
                        *self.call_counts.entry(id.clone()).or_default() += 1;
                    }
                }
                if message.role == MessageRole::ToolResult
                    && let Some(id) = &message.tool_call_id
                {
                    *self.result_counts.entry(id.clone()).or_default() += 1;
                }
            }
        }
        #[cfg(test)]
        {
            self.committed_visits += timeline.len();
        }
        let old = std::mem::take(&mut self.committed);
        let mut prefix = 0;
        while prefix < old.len().min(timeline.len())
            && equivalent(&old[prefix].value, &timeline[prefix])
        {
            prefix += 1;
        }
        let mut suffix = 0;
        while suffix < old.len().min(timeline.len()) - prefix
            && equivalent(
                &old[old.len() - 1 - suffix].value,
                &timeline[timeline.len() - 1 - suffix],
            )
        {
            suffix += 1;
        }
        let mut candidates: HashMap<u64, Vec<usize>> = HashMap::new();
        for (i, item) in old.iter().enumerate().take(old.len() - suffix).skip(prefix) {
            candidates
                .entry(fingerprint(&item.value))
                .or_default()
                .push(i);
        }
        let mut new_counts: HashMap<u64, usize> = HashMap::new();
        for item in &timeline[prefix..timeline.len() - suffix] {
            *new_counts.entry(fingerprint(item)).or_default() += 1;
        }
        for (index, item) in timeline.iter().enumerate() {
            let matching = if index < prefix {
                Some(index)
            } else if index >= timeline.len() - suffix {
                Some(old.len() - (timeline.len() - index))
            } else {
                let hash = fingerprint(item);
                candidates
                    .get(&hash)
                    .filter(|v| v.len() == 1 && new_counts.get(&hash) == Some(&1))
                    .and_then(|v| equivalent(&old[v[0]].value, item).then_some(v[0]))
            };
            let mut atoms = if let Some(matching) = matching {
                old[matching].atoms.clone()
            } else {
                self.item(item, index)
            };
            if matching.is_none() {
                for handoff in revision.completed.iter().filter(|h| {
                    h.timeline_index == index
                        && self.stream_epoch == Some((h.stream.epoch, h.stream.generation))
                }) {
                    for atom in &mut atoms {
                        let position = atom.row.sources[0].block_index;
                        if handoff.blocks.get(&position) != Some(&atom.identity) {
                            continue;
                        }
                        if atom.row.sources.iter().any(|source| {
                            message(item)
                                .and_then(|m| m.blocks.get(source.block_index))
                                .is_none_or(|block| {
                                    handoff.blocks.get(&source.block_index)
                                        != Some(&BlockIdentity::of(block))
                                })
                        }) {
                            continue;
                        }
                        if let BlockIdentity::Tool(id) = &atom.identity
                            && (self.call_counts.get(id) != Some(&1)
                                || self.result_counts.get(id).copied().unwrap_or_default() > 1)
                        {
                            continue;
                        }
                        if let Some(previous) = self.stream.iter().find(|s| {
                            s.row.sources[0].block_index == position && s.identity == atom.identity
                        }) {
                            atom.row.key = previous.row.key;
                            for source in &mut atom.row.sources {
                                source.key = previous.row.sources[0].key;
                            }
                            if let DisplayBody::Information(info) = &mut atom.row.body {
                                for section in &mut info.sections {
                                    for source in &mut section.sources {
                                        source.key = previous.row.sources[0].key;
                                    }
                                }
                            }
                        }
                    }
                }
            }
            Self::remap(&mut atoms, index);
            self.committed.push(CachedItem {
                value: Rc::new(item.clone()),
                atoms,
            });
        }
        self.source_revision = Some(revision.sources.retain());
    }

    fn refresh_stream(&mut self, revision: TranscriptRead<'_>) {
        if self
            .stream_revision
            .as_ref()
            .is_some_and(|old| revision.stream.matches(old))
            && self.stream_source_revision == self.source_revision
        {
            return;
        }
        self.stream_source_revision = self.source_revision.clone();
        let semantics = revision.active.or(revision.retained);
        let epoch = semantics.map(|s| (s.epoch, s.generation));
        let old = std::mem::take(&mut self.stream);
        if let Some(stream) = revision.streaming.filter(|_| !revision.streaming_hidden) {
            let role = semantics
                .map(|s| s.role.clone())
                .unwrap_or(MessageRole::Assistant);
            if matches!(role, MessageRole::ToolResult | MessageRole::BashExecution) {
                let active = semantics.unwrap();
                let mut message = NormalizedMessage::new(
                    role,
                    stream.blocks.values().cloned().collect(),
                    serde_json::Value::Null,
                );
                message.tool_call_id = active.tool_call_id.clone();
                message.tool_name = active.tool_name.clone();
                message.is_error = active.is_error;
                let mut atom = self.item(&TimelineItem::Message(message), 0).remove(0);
                let previous = (self.stream_epoch == epoch)
                    .then(|| old.first())
                    .flatten()
                    .filter(|a| a.operation == atom.operation);
                if let Some(previous) = previous {
                    atom.row.key = previous.row.key;
                }
                let primary = previous
                    .and_then(|a| a.row.sources.first())
                    .map(|s| s.key)
                    .unwrap_or(atom.row.sources[0].key);
                atom.row.sources = stream
                    .blocks
                    .keys()
                    .copied()
                    .map(|block_index| SourceRef {
                        key: primary,
                        timeline_index: None,
                        epoch: epoch.map(|e| e.0),
                        block_index,
                    })
                    .collect();
                if atom.row.sources.is_empty() {
                    atom.row.sources.push(SourceRef {
                        key: primary,
                        timeline_index: None,
                        epoch: epoch.map(|e| e.0),
                        block_index: 0,
                    });
                }
                if let DisplayBody::Information(info) = &mut atom.row.body {
                    info.state = Some(if active.is_error {
                        ActivityState::Failed
                    } else {
                        ActivityState::Running
                    });
                    for section in &mut info.sections {
                        section.sources = atom.row.sources.clone();
                    }
                }
                self.stream.push(atom);
                self.stream_epoch = epoch;
                self.stream_revision = Some(revision.stream.retain());
                return;
            }
            for (position, block) in &stream.blocks {
                let mut atom = self.block(block, &role, None, epoch.map(|e| e.0), *position);
                if role != MessageRole::Assistant {
                    atom.operation = Operation::Boundary;
                }
                let unique = match &atom.identity {
                    BlockIdentity::Tool(id) => !id.trim().is_empty() && self.call_counts.get(id).copied().unwrap_or_default() == 0 && self.result_counts.get(id).copied().unwrap_or_default() <= 1 && stream.blocks.values().filter(|b| matches!(b, ContentBlock::ToolCall { id: other, .. } if other == id)).count() == 1,
                    _ => true,
                };
                if epoch.is_some()
                    && self.stream_epoch == epoch
                    && unique
                    && let Some(previous) = old.iter().find(|a| {
                        a.row.sources[0].block_index == *position && a.identity == atom.identity
                    })
                {
                    atom.row.key = previous.row.key;
                    atom.row.sources[0].key = previous.row.sources[0].key;
                    if let DisplayBody::Information(info) = &mut atom.row.body {
                        for section in &mut info.sections {
                            section.sources[0].key = previous.row.sources[0].key;
                        }
                    }
                }
                self.stream.push(atom);
            }
        }
        self.stream_epoch = epoch;
        self.stream_revision = Some(revision.stream.retain());
    }

    /// Refresh cached payloads, then form only the pairs permitted by viewport
    /// policy. Existing invalid pairs always disappear on this pass.
    #[cfg(test)]
    pub(super) fn update(
        &mut self,
        resource: &SessionResource,
        may_form: impl Fn(&DisplayRow, &DisplayRow) -> bool,
    ) -> bool {
        self.update_read(TranscriptRead::from_legacy(resource), may_form)
    }

    pub(super) fn update_read(
        &mut self,
        conversation: TranscriptRead<'_>,
        may_form: impl Fn(&DisplayRow, &DisplayRow) -> bool,
    ) -> bool {
        self.previous_rows = None;
        self.changed_rows = None;
        let previous_source_revision = self.source_revision.clone();
        self.refresh_sources(conversation);
        self.refresh_stream(conversation);
        let placeholder = !conversation.streaming_hidden
            && conversation.work_started_at.is_none()
            && *conversation.phase == ConversationPhase::Streaming
            && !self.stream.iter().any(|atom| match &atom.row.body {
                DisplayBody::Information(info) if info.kind == InformationKind::Thinking => info
                    .sections
                    .iter()
                    .flat_map(|section| &section.contents)
                    .any(|content| !content.text.trim().is_empty()),
                DisplayBody::Prose { blocks, .. } => blocks.iter().any(|block| {
                    block
                        .text
                        .as_ref()
                        .is_none_or(|text| !text.trim().is_empty())
                }),
                _ => true,
            });
        let topology: Vec<_> = self
            .stream
            .iter()
            .map(|a| {
                (
                    a.operation.clone(),
                    a.identity.clone(),
                    a.row.key,
                    a.visible,
                )
            })
            .collect();
        let stream_call_ids: Vec<_> = conversation
            .streaming
            .filter(|_| !conversation.streaming_hidden)
            .into_iter()
            .flat_map(|stream| stream.blocks.values())
            .filter_map(|block| match block {
                ContentBlock::ToolCall { id, .. } => Some(id.clone()),
                _ => None,
            })
            .collect();
        // Text/argument token updates alter only the cached tail. Matching and
        // committed payloads are untouched until operation topology changes.
        if self.projected_sources == self.source_revision
            && previous_source_revision == self.source_revision
            && topology == self.stream_topology
            && stream_call_ids == self.stream_call_ids
            && placeholder == self.projected_placeholder
            && (!self.pending
                || self
                    .pending_pairs
                    .iter()
                    .all(|(call, result)| !may_form(call, result)))
        {
            let mut changed = vec![];
            if !placeholder {
                for atom in &self.stream {
                    let Some(index) = self.stream_display.get(&atom.row.sources[0].key).copied()
                    else {
                        continue;
                    };
                    let current = &mut self.rows[index];
                    let mut row = atom.row.clone();
                    if current.key != row.key {
                        row = current.clone();
                        row.sources.retain(|s| s.timeline_index.is_some());
                        row.sources.extend(atom.row.sources.clone());
                        if let (DisplayBody::Information(input), DisplayBody::Information(output)) =
                            (&mut row.body, &atom.row.body)
                        {
                            input
                                .sections
                                .retain(|s| s.sources.iter().all(|s| s.timeline_index.is_some()));
                            Self::append_output(input, output);
                        }
                    }
                    if let Some((_, id, settled)) = self
                        .tool_rows
                        .iter()
                        .find(|(row_index, _, _)| *row_index == index)
                        && let DisplayBody::Information(info) = &mut row.body
                    {
                        info.state = Some(Self::tool_state(conversation, id, *settled));
                    }
                    if *current != row {
                        *current = row;
                        changed.push(index);
                    }
                }
            }
            let refresh_stream_states = !changed.is_empty();
            self.refresh_tool_states(conversation, &mut changed, refresh_stream_states);
            changed.sort_unstable();
            changed.dedup();
            if !changed.is_empty() {
                self.revision += 1;
                self.changed_rows = Some(changed);
                return true;
            }
            return false;
        }
        let mut atoms: Vec<_> = self
            .committed
            .iter()
            .flat_map(|c| c.atoms.iter())
            .cloned()
            .collect();
        // A stopped/crashed stream can retain an unfinished tail. The measured
        // boundary belongs after that tail, without fabricating a message_end.
        let stopped_duration = if conversation.work_started_at.is_none()
            && atoms
                .last()
                .is_some_and(|atom| matches!(atom.row.body, DisplayBody::WorkDuration(_)))
        {
            atoms.pop()
        } else {
            None
        };
        if placeholder {
            if self.placeholder_key.is_none() {
                self.placeholder_key = Some(self.allocate().1);
            }
            atoms.push(Atom {
                row: DisplayRow {
                    key: self.placeholder_key.unwrap(),
                    sources: vec![],
                    body: DisplayBody::Placeholder,
                },
                operation: Operation::Boundary,
                identity: BlockIdentity::Unknown,
                visible: true,
            });
        } else {
            atoms.extend(self.stream.iter().cloned());
            self.placeholder_key = None;
        }
        atoms.extend(stopped_duration);
        #[cfg(test)]
        {
            self.matched_atoms += atoms.len();
        }
        let mut calls: HashMap<&str, Vec<usize>> = HashMap::new();
        let mut results: HashMap<&str, Vec<usize>> = HashMap::new();
        let mut segments = Vec::with_capacity(atoms.len());
        let mut segment = 0;
        for (i, atom) in atoms.iter().enumerate() {
            match &atom.operation {
                Operation::Call(id) if !id.trim().is_empty() => {
                    calls.entry(id).or_default().push(i)
                }
                Operation::Result(id) if !id.trim().is_empty() => {
                    results.entry(id).or_default().push(i)
                }
                Operation::Boundary => segment += 1,
                _ => {}
            }
            segments.push(segment);
        }
        let old_pairs: HashSet<_> = self.rows.iter().filter(|r| matches!(&r.body, DisplayBody::Information(info) if info.sections.iter().any(|s| s.kind == SectionKind::Input) && info.sections.iter().any(|s| s.kind == SectionKind::Output))).map(|r| r.sources.iter().map(|s| s.key).collect::<Vec<_>>()).collect();
        let mut pairs = HashMap::new();
        self.pending = false;
        self.pending_pairs.clear();
        let mut stream_calls: HashMap<&str, usize> = HashMap::new();
        for id in &stream_call_ids {
            *stream_calls.entry(id).or_default() += 1;
        }
        for (id, call) in calls {
            let Some(result) = results.get(id) else {
                continue;
            };
            let visible_calls = self.call_counts.get(id).copied().unwrap_or_default()
                + stream_calls.get(id).copied().unwrap_or_default();
            if call.len() != 1
                || visible_calls != 1
                || result.len() != 1
                || call[0] >= result[0]
                || segments[call[0]] != segments[result[0]]
            {
                continue;
            }
            let mut sources = atoms[call[0]]
                .row
                .sources
                .iter()
                .map(|s| s.key)
                .collect::<Vec<_>>();
            sources.extend(atoms[result[0]].row.sources.iter().map(|s| s.key));
            if old_pairs.contains(&sources) || may_form(&atoms[call[0]].row, &atoms[result[0]].row)
            {
                pairs.insert(call[0], result[0]);
            } else {
                self.pending = true;
                self.pending_pairs
                    .push((atoms[call[0]].row.clone(), atoms[result[0]].row.clone()));
            }
        }
        let consumed: HashSet<_> = pairs.values().copied().collect();
        let mut rows = Vec::with_capacity(atoms.len());
        self.tool_rows.clear();
        for (i, atom) in atoms.iter().enumerate() {
            if !atom.visible || consumed.contains(&i) {
                continue;
            }
            let mut row = atom.row.clone();
            if let Some(result) = pairs.get(&i) {
                row.sources.extend(atoms[*result].row.sources.clone());
                if let (DisplayBody::Information(input), DisplayBody::Information(output)) =
                    (&mut row.body, &atoms[*result].row.body)
                {
                    Self::append_output(input, output);
                }
            }
            if let Operation::Call(id) | Operation::Result(id) = &atom.operation
                && !id.trim().is_empty()
                && self.call_counts.get(id).copied().unwrap_or_default()
                    + stream_calls.get(id.as_str()).copied().unwrap_or_default()
                    <= 1
                && results
                    .get(id.as_str())
                    .is_none_or(|results| results.len() <= 1)
                && let DisplayBody::Information(info) = &row.body
            {
                self.tool_rows.push((rows.len(), id.clone(), info.state));
            }
            rows.push(row);
        }
        self.stream_display = rows
            .iter()
            .enumerate()
            .flat_map(|(index, row)| {
                row.sources
                    .iter()
                    .filter(|source| source.timeline_index.is_none())
                    .map(move |source| (source.key, index))
            })
            .collect();
        self.projected_sources = self.source_revision.clone();
        self.stream_topology = topology;
        self.stream_call_ids = stream_call_ids;
        self.projected_placeholder = placeholder;
        // State is an observation of the existing activity owner. It neither
        // authorizes commands nor changes source/disclosure identities.
        let previous = std::mem::replace(&mut self.rows, rows);
        self.refresh_tool_states(conversation, &mut vec![], true);
        let rows = std::mem::replace(&mut self.rows, previous);
        if self.rows == rows {
            return false;
        }
        self.previous_rows = Some(std::mem::replace(&mut self.rows, rows));
        self.revision += 1;
        true
    }

    fn refresh_tool_states(
        &mut self,
        conversation: TranscriptRead<'_>,
        changed: &mut Vec<usize>,
        force: bool,
    ) {
        let tool_activities = || {
            conversation.activities.iter().filter(|(_, activity)| {
                matches!(activity.kind, ActivityKind::Tool | ActivityKind::Bash)
            })
        };
        if !force && !self.tool_states_changed(conversation) {
            return;
        }
        self.observed_tool_states = tool_activities()
            .map(|(id, activity)| (id.clone(), activity.state))
            .collect();
        self.observed_phase = Some(conversation.phase.clone());
        for (index, id, settled) in &self.tool_rows {
            let DisplayBody::Information(info) = &mut self.rows[*index].body else {
                continue;
            };
            let state = Self::tool_state(conversation, id, *settled);
            if info.state != Some(state) {
                info.state = Some(state);
                changed.push(*index);
            }
        }
    }

    pub(super) fn tool_states_changed(&self, conversation: TranscriptRead<'_>) -> bool {
        let activities = || {
            conversation.activities.iter().filter(|(_, activity)| {
                matches!(activity.kind, ActivityKind::Tool | ActivityKind::Bash)
            })
        };
        self.observed_phase.as_ref() != Some(conversation.phase)
            || self.observed_tool_states.len() != activities().count()
            || activities()
                .any(|(id, activity)| self.observed_tool_states.get(id) != Some(&activity.state))
    }

    fn tool_state(
        conversation: TranscriptRead<'_>,
        id: &str,
        settled: Option<ActivityState>,
    ) -> ActivityState {
        settled
            .filter(|state| matches!(state, ActivityState::Succeeded | ActivityState::Failed))
            .or_else(|| {
                conversation
                    .activities
                    .get(id)
                    .filter(|activity| {
                        matches!(activity.kind, ActivityKind::Tool | ActivityKind::Bash)
                    })
                    .map(|activity| activity.state)
            })
            .or(settled)
            .unwrap_or(match conversation.phase {
                ConversationPhase::Queued | ConversationPhase::Streaming => ActivityState::Queued,
                ConversationPhase::WaitingForInput => ActivityState::WaitingForInput,
                ConversationPhase::Aborted => ActivityState::Cancelled,
                _ => ActivityState::Interrupted,
            })
    }

    pub(super) fn source_location(
        &self,
        timeline_index: usize,
        block_index: usize,
    ) -> Option<(usize, Option<SectionKind>)> {
        self.rows.iter().enumerate().find_map(|(index, row)| {
            let source = row.sources.iter().find(|s| {
                s.timeline_index == Some(timeline_index) && s.block_index == block_index
            })?;
            let section = match &row.body {
                DisplayBody::Information(info) => info
                    .sections
                    .iter()
                    .find(|s| s.sources.iter().any(|s| s.key == source.key))
                    .map(|s| s.kind),
                _ => None,
            };
            Some((index, section))
        })
    }
}
