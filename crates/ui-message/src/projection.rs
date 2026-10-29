//! Cached source-to-display projection. Domain order remains untouched.
use std::{
    collections::{HashMap, HashSet},
    hash::{Hash, Hasher},
    rc::Rc,
};

use minipi_domain::session::{
    activity::{ActivityTiming, ObservedToolTiming},
    provenance::BlockIdentity,
};

use super::{
    content::{self, Content},
    tool_summary::{self, ToolSummary},
};
use crate::{
    domain::{
        ActivityKind, ActivityState, ConversationPhase, TimelineItem,
        session::message::{ContentBlock, MessageRole, MessageVisibility, NormalizedMessage},
    },
    transcript_input::{StoredRevision, TranscriptRead},
};

#[cfg(test)]
#[path = "projection/tests.rs"]
mod tests;

#[path = "execution.rs"]
mod execution;
#[path = "projection/thinking.rs"]
mod thinking;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SourceKey(pub u64);
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DisplayKey(pub u64);
impl DisplayKey {
    pub fn disclosure(self) -> String {
        format!("session-display-{}", self.0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct SourceRef {
    pub key: SourceKey,
    pub timeline_index: Option<usize>,
    pub epoch: Option<u64>,
    pub block_index: usize,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SectionKind {
    Input,
    Output,
    Detail,
    /// Opaque adapter-supplied metadata, never interpreted to recover semantics.
    Source,
}
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct DetailSection {
    pub kind: SectionKind,
    pub sources: Vec<SourceRef>,
    pub contents: Vec<Content>,
}
#[derive(Clone, Debug, PartialEq)]
pub enum InformationKind {
    Tool,
    ExecutionCode,
    /// Streaming source preview; carries no execution designation.
    CodePreview,
    Thinking,
    Compaction,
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
    pub(crate) fn is_code(&self) -> bool {
        matches!(self, Self::ExecutionCode | Self::CodePreview)
    }
    pub fn is_tool(&self) -> bool {
        matches!(self, Self::Tool | Self::Terminal)
    }
    pub(crate) fn supports_disclosure(&self) -> bool {
        self.is_tool()
            || matches!(
                self,
                Self::Thinking
                    | Self::Compaction
                    | Self::ExecutionCode
                    | Self::CodePreview
                    | Self::Message(MessageRole::CompactionSummary)
            )
    }
}
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct InformationModel {
    pub kind: InformationKind,
    pub label: Option<String>,
    pub summary: ToolSummary,
    pub sections: Vec<DetailSection>,
    pub expandable: bool,
    pub error: bool,
    pub state: Option<crate::domain::ActivityState>,
    pub timing: Option<ActivityTiming>,
    /// Execution interval carried by this committed result, independent of
    /// transient activity and local observation sidecars.
    pub execution_duration: Option<std::time::Duration>,
}
#[derive(Clone, Debug, PartialEq)]
pub enum DisplayBody {
    Prose {
        role: MessageRole,
        blocks: Vec<ProseBlock>,
    },
    Information(InformationModel),
    WorkDuration(std::time::Duration),
    /// The retained live clock is rendered in this source-less stream footer.
    LiveWorkTimer,
    Placeholder,
}

/// One cached prose block, with the renderer decision the projection already made.
///
/// `literal_json` says this block is a literal JSON body rather than Markdown. The
/// projection settles that once; the render path used to re-parse every block on
/// every row render, which is what made expanding a large tool result stutter.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct ProseBlock {
    pub document: super::document::DocumentSlot,
    /// The block's own text, already shared. A repaint then clones a refcount
    /// instead of copying the payload, and one tool result in this workspace can
    /// hold tens of kilobytes. `None` for a block kind this row does not render.
    pub text: Option<gpui_kit::SharedString>,
    pub literal_json: bool,
    pub markdown_context: Option<gpui_kit::SharedString>,
    pub image: Option<content::PreparedImage>,
}

/// Classify prose blocks once, while the row is being projected.
pub(crate) fn prose_blocks(blocks: &[ContentBlock]) -> Vec<ProseBlock> {
    blocks
        .iter()
        .map(|block| match block {
            ContentBlock::Text(text) => ProseBlock {
                markdown_context: None,
                document: Default::default(),
                literal_json: serde_json::from_str::<serde_json::Value>(text).is_ok(),
                text: Some(gpui_kit::SharedString::from(text.as_str())),
                image: None,
            },
            ContentBlock::Image { .. } => {
                let prepared = Content::blocks(std::slice::from_ref(block), false).remove(0);
                ProseBlock {
                    markdown_context: None,
                    document: Default::default(),
                    literal_json: false,
                    text: Some(prepared.text),
                    image: prepared.image,
                }
            }
            _ => ProseBlock {
                markdown_context: None,
                document: Default::default(),
                literal_json: false,
                text: None,
                image: None,
            },
        })
        .collect()
}
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct DisplayRow {
    pub key: DisplayKey,
    pub sources: Vec<SourceRef>,
    pub body: DisplayBody,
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

struct ExecutionProjection {
    original: DisplayRow,
    evidence: Vec<ContentBlock>,
    workflow_blocks: Vec<ContentBlock>,
    children: Vec<Atom>,
}

#[derive(Default)]
#[non_exhaustive]
pub struct Presentation {
    next: u64,
    execution_keys: HashMap<(DisplayKey, usize), (SourceKey, DisplayKey)>,
    folded_committed: Vec<Atom>,
    execution_cache: HashMap<DisplayKey, ExecutionProjection>,
    thinking_keys: HashMap<(DisplayKey, usize), (SourceKey, DisplayKey)>,
    thinking_cache: HashMap<DisplayKey, thinking::ThinkingProjection>,
    source_revision: Option<StoredRevision>,
    stream_revision: Option<StoredRevision>,
    committed: Vec<CachedItem>,
    live: Vec<(crate::input::LiveMessage, Vec<Atom>)>,
    stream: Vec<Atom>,
    stream_epoch: Option<(u64, Option<u64>)>,
    pub rows: Vec<DisplayRow>,
    /// Current display indexes and their exact tool IDs. State-only events can
    /// refresh these headers without reformatting or rematching history.
    tool_rows: Vec<(usize, String, Option<ActivityState>)>,
    observed_tool_states: HashMap<String, (ActivityState, Option<std::time::Duration>)>,
    // Only rows that currently consume activity partial output retain latest.
    // Topology rebuilds force refresh; state/phase changes re-evaluate membership.
    observed_tool_outputs: HashMap<String, Option<serde_json::Value>>,
    observed_tool_timings: std::collections::BTreeMap<String, ObservedToolTiming>,
    observed_phase: Option<ConversationPhase>,
    pub revision: u64,
    pub pending: bool,
    placeholder_key: Option<DisplayKey>,
    work_timer_key: Option<DisplayKey>,
    projected_work_timer: bool,
    projected_sources: Option<StoredRevision>,
    stream_display: HashMap<SourceKey, usize>,
    pub previous_rows: Option<Vec<DisplayRow>>,
    pub changed_rows: Option<Vec<usize>>,
    stream_topology: Vec<(Operation, BlockIdentity, DisplayKey, bool)>,
    stream_call_ids: Vec<String>,
    projected_placeholder: bool,
    pending_pairs: Vec<(DisplayRow, DisplayRow)>,
    call_counts: HashMap<String, usize>,
    result_counts: HashMap<String, usize>,
    committed_ids: HashSet<String>,
    stream_source_revision: Option<StoredRevision>,
    #[cfg(any(test, feature = "test-support"))]
    pub(crate) committed_visits: usize,
    #[cfg(any(test, feature = "test-support"))]
    pub(crate) formatted_atoms: usize,
    #[cfg(any(test, feature = "test-support"))]
    pub(crate) matched_atoms: usize,
    #[cfg(test)]
    tool_state_refreshes: usize,
}

fn message(item: &TimelineItem) -> Option<&NormalizedMessage> {
    match item {
        TimelineItem::Message(m) | TimelineItem::HistoryMessage(m) => Some(m),
        _ => None,
    }
}
// Source identity can be learned when a live message becomes committed. It
// must not reset the row's reading state, but two known different IDs remain
// distinct even when their source/presentation payloads are equal.
fn message_content(message: &NormalizedMessage) -> impl std::fmt::Debug + PartialEq + '_ {
    (
        (
            &message.role,
            &message.visibility,
            &message.blocks,
            &message.tool_call_id,
            &message.tool_name,
            message.is_error,
            &message.stop_reason,
            &message.error_message,
        ),
        (
            &message.custom_type,
            &message.details,
            &message.raw,
            &message.command,
            &message.coverage,
            &message.detached_tool,
            &message.detached_custom,
            &message.reported_duration,
            &message.compaction_boundary,
        ),
    )
}
fn equivalent(a: &TimelineItem, b: &TimelineItem) -> bool {
    match (message(a), message(b)) {
        (Some(a), Some(b)) => {
            (a.source_entry_id.is_none()
                || b.source_entry_id.is_none()
                || a.source_entry_id == b.source_entry_id)
                && message_content(a) == message_content(b)
        }
        _ => a == b,
    }
}
fn fingerprint(item: &TimelineItem) -> u64 {
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    // Stream Debug directly into the hasher: constructing a String here used
    // to duplicate entire tool payloads (including base64) just to match rows.
    struct Fingerprint<'a>(&'a mut std::collections::hash_map::DefaultHasher);
    impl std::fmt::Write for Fingerprint<'_> {
        fn write_str(&mut self, text: &str) -> std::fmt::Result {
            self.0.write(text.as_bytes());
            Ok(())
        }
    }
    use std::fmt::Write as _;
    if let Some(message) = message(item) {
        write!(Fingerprint(&mut hash), "{:?}", message_content(message))
            .expect("infallible hash writer");
    } else {
        write!(Fingerprint(&mut hash), "{item:?}").expect("infallible hash writer");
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
    #[cfg(any(test, feature = "test-support"))]
    pub fn test_committed_source(&self, index: usize) -> (&TimelineItem, Vec<bool>) {
        let item = &self.committed[index];
        (
            &item.value,
            item.atoms.iter().map(|atom| atom.visible).collect(),
        )
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn test_stream_rows(&self) -> Vec<&DisplayRow> {
        self.stream.iter().map(|atom| &atom.row).collect()
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn test_projected_placeholder(&self) -> bool {
        self.projected_placeholder
    }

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
        if input.label == output.label {
            input.execution_duration = output.execution_duration;
            input.timing = output.timing.or(input.timing);
        }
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
        #[cfg(any(test, feature = "test-support"))]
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
            timing: None,
            execution_duration: None,
        })
    }

    fn block(
        &mut self,
        block: &ContentBlock,
        role: &MessageRole,
        index: Option<usize>,
        epoch: Option<u64>,
        position: usize,
        command: Option<&str>,
    ) -> Atom {
        let (body, operation) = match block {
            ContentBlock::Text(_) if matches!(role, MessageRole::Assistant | MessageRole::User) => {
                (
                    DisplayBody::Prose {
                        role: role.clone(),
                        blocks: if *role == MessageRole::User {
                            super::skill::user_prose_blocks(std::slice::from_ref(block), command)
                        } else {
                            prose_blocks(std::slice::from_ref(block))
                        },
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
                let owns_payload = message.coverage.owns_payload();
                // Distinct metadata remains inspectable source data, but this
                // compatibility view does not format invisible secondary JSON.
                if owns_payload {
                    contents = vec![Content::json(&message.raw)];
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
                    info.execution_duration = match message.reported_duration {
                        Some(crate::domain::session::message::MessageDuration::ToolExecution(
                            elapsed,
                        )) if message.role == MessageRole::ToolResult => Some(elapsed),
                        _ => None,
                    };
                    info.timing = info
                        .execution_duration
                        .map(|elapsed| ActivityTiming::Reported { elapsed });
                    info.error |= state == ActivityState::Failed;
                    if !owns_payload && !message.coverage.additional().is_empty() {
                        info.sections.push(DetailSection {
                            kind: SectionKind::Source,
                            sources: vec![],
                            contents: message
                                .coverage
                                .additional()
                                .iter()
                                .map(Content::json)
                                .collect(),
                        });
                    }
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
                if message.blocks.is_empty() && message.failure_message().is_none() && !owns_payload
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
                        if section.kind != SectionKind::Source
                            && !(message.role == MessageRole::BashExecution
                                && section.kind == SectionKind::Input)
                        {
                            section.sources = atom.row.sources.clone();
                        }
                    }
                }
                return vec![atom];
            }
            // An adapter-declared unproven ordinary envelope must remain
            // inspectable too. Never recover this fact by reading its JSON keys.
            if message.coverage.owns_payload()
                && matches!(message.role, MessageRole::User | MessageRole::Assistant)
            {
                return vec![self.atom(
                    Some(index),
                    None,
                    0,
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
                )];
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
                        blocks: super::skill::user_prose_blocks(
                            &message.blocks,
                            message.command.as_deref(),
                        ),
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
                    self.block(
                        block,
                        &message.role,
                        Some(index),
                        None,
                        position,
                        (position == 0)
                            .then(|| message.command.as_deref())
                            .flatten(),
                    )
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
            if message.coverage.owns_payload()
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
            TimelineItem::Compaction(item) => {
                let mut contents = item
                    .summary
                    .as_ref()
                    .map(|message| Content::blocks(&message.blocks, false))
                    .unwrap_or_default();
                if let Some(error) = &item.error {
                    contents.push(Content::text(error.clone()));
                }
                let expandable = !contents.is_empty();
                let mut body = Self::info(
                    InformationKind::Compaction,
                    None,
                    String::new(),
                    contents,
                    SectionKind::Detail,
                    expandable,
                );
                if let DisplayBody::Information(info) = &mut body {
                    info.state = Some(item.state);
                }
                body
            }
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
        self.committed_ids.clear();
        for item in timeline {
            if let Some(id) = message(item).and_then(|message| message.source_entry_id.as_ref()) {
                self.committed_ids.insert(id.clone());
            }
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
        #[cfg(any(test, feature = "test-support"))]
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
            if matching.is_none() && let TimelineItem::Compaction(current) = item
                && let Some(previous) = old.iter().find(|old| matches!(old.value.as_ref(), TimelineItem::Compaction(previous)
                    if previous.id == current.id || current.summary.as_ref().and_then(|m| m.source_entry_id.as_ref()).is_some_and(|id| previous.summary.as_ref().and_then(|m| m.source_entry_id.as_ref()) == Some(id))))
                && let ([atom], [previous]) = (atoms.as_mut_slice(), previous.atoms.as_slice())
            {
                atom.row.key = previous.row.key;
                for source in &mut atom.row.sources { source.key = previous.row.sources[0].key; }
                if let DisplayBody::Information(info) = &mut atom.row.body {
                    for section in &mut info.sections {
                        for source in &mut section.sources { source.key = previous.row.sources[0].key; }
                    }
                }
            }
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
            // Producer record identity, never equal text, authorizes live handoff.
            if let Some(id) = message(item).and_then(|message| message.source_entry_id.as_deref()) {
                for atom in &mut atoms {
                    let position = atom.row.sources[0].block_index;
                    let candidates: Vec<_> = self
                        .live
                        .iter()
                        .filter(|(live, _)| {
                            live.canonical_id.as_deref() == Some(id)
                                && live.block_offset.is_some_and(|offset| {
                                    position >= offset
                                        && position
                                            < offset
                                                .saturating_add(live.message.blocks.len().max(1))
                                })
                        })
                        .collect();
                    if let [(_, previous)] = candidates.as_slice()
                        && let Some(previous) = previous.iter().find(|old| {
                            old.row.sources[0].block_index == position
                                && old.identity == atom.identity
                        })
                    {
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
            Self::remap(&mut atoms, index);
            self.committed.push(CachedItem {
                value: matching
                    .filter(|index| old[*index].value.as_ref() == item)
                    .map_or_else(|| Rc::new(item.clone()), |index| old[index].value.clone()),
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
        if !revision.live_messages.is_empty() {
            let previous = std::mem::take(&mut self.live);
            for live in revision.live_messages {
                let old = previous.iter().find(|(old, _)| old.key == live.key);
                if live
                    .canonical_id
                    .as_ref()
                    .is_some_and(|id| self.committed_ids.contains(id))
                {
                    continue;
                }
                if let Some((_, atoms)) = old.filter(|(old, _)| old == live) {
                    self.stream.extend(atoms.iter().cloned());
                    self.live.push((live.clone(), atoms.clone()));
                    continue;
                }
                let mut atoms = self.item(&TimelineItem::Message(live.message.clone()), 0);
                for atom in &mut atoms {
                    let local = atom.row.sources[0].block_index;
                    if let Some((_, old_atoms)) = old
                        && let Some(old) = old_atoms.iter().find(|old| {
                            old.row.sources[0].block_index
                                == local.saturating_add(live.block_offset.unwrap_or(0))
                                && old.identity == atom.identity
                        })
                    {
                        atom.row.key = old.row.key;
                        for source in &mut atom.row.sources {
                            source.key = old.row.sources[0].key;
                        }
                    }
                    for source in &mut atom.row.sources {
                        source.timeline_index = None;
                        source.block_index = source
                            .block_index
                            .saturating_add(live.block_offset.unwrap_or(0));
                    }
                    if let DisplayBody::Information(info) = &mut atom.row.body {
                        if live.streaming && live.message.role == MessageRole::ToolResult {
                            info.state = Some(ActivityState::Running);
                        }
                        for section in &mut info.sections {
                            section.sources = atom.row.sources.clone();
                        }
                    }
                }
                self.stream.extend(atoms.iter().cloned());
                self.live.push((live.clone(), atoms));
            }
            self.stream_epoch = None;
            self.stream_revision = Some(revision.stream.retain());
            return;
        }
        self.live.clear();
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
                let mut atom = self.block(block, &role, None, epoch.map(|e| e.0), *position, None);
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

    pub fn update_read(
        &mut self,
        conversation: TranscriptRead<'_>,
        may_form: impl Fn(&DisplayRow, &DisplayRow) -> bool,
    ) -> bool {
        self.previous_rows = None;
        self.changed_rows = None;
        let previous_source_revision = self.source_revision.clone();
        if let (
            Some(StoredRevision::Child { identity: old, .. }),
            crate::input::TranscriptRevision::Child { identity, .. },
        ) = (&previous_source_revision, conversation.sources)
            && old.as_ref() != identity
        {
            // Canonical record IDs are session-local. A different child must
            // never inherit the previous child's disclosure through equal IDs.
            self.live.clear();
        }
        // A commit receipt can arrive together with history. Update only its
        // metadata before refreshing sources, keeping the previous live rows.
        for (old, _) in &mut self.live {
            if let Some(incoming) = conversation
                .live_messages
                .iter()
                .find(|live| live.key == old.key)
            {
                old.canonical_id.clone_from(&incoming.canonical_id);
                old.block_offset = incoming.block_offset;
            }
        }
        self.refresh_sources(conversation);
        self.refresh_stream(conversation);
        let mut committed_fold_changed = false;
        if previous_source_revision != self.source_revision {
            let mut surviving = self.committed.iter().flat_map(|item| &item.atoms).chain(&self.stream).map(|atom| atom.row.key).collect::<HashSet<_>>();
            self.thinking_keys.retain(|(key, _), _| surviving.contains(key));
            self.thinking_cache.retain(|key, _| surviving.contains(key));
            surviving.extend(self.thinking_keys.values().map(|(_, key)| *key));
            self.execution_keys.retain(|(key, _), _| surviving.contains(key));
            self.execution_cache.retain(|key, _| surviving.contains(key));
            let atoms = self.committed.iter().flat_map(|item| item.atoms.iter().cloned()).collect();
            self.folded_committed = self.fold_execution(atoms, conversation);
        } else if let Some(last) = self.committed.last()
            && last.atoms.iter().any(|atom| matches!(&atom.row.body, DisplayBody::Prose { blocks, .. } if blocks.iter().any(|block| block.text.as_ref().is_some_and(|text| text.contains("```")))))
        {
            // Only the final committed message can gain evidence from the live reply.
            let atoms = last.atoms.clone();
            let index = self.committed.len() - 1;
            let folded = self.fold_execution(atoms, conversation);
            let tail_start = self.folded_committed.iter().rposition(|atom| atom.row.sources.first().is_none_or(|source| source.timeline_index != Some(index))).map_or(0, |position| position + 1);
            committed_fold_changed = self.folded_committed[tail_start..].iter().map(|atom| &atom.row).ne(folded.iter().map(|atom| &atom.row));
            self.folded_committed.truncate(tail_start);
            self.folded_committed.extend(folded);
        }
        let stream = self.fold_execution(self.stream.clone(), conversation);
        let placeholder = !conversation.streaming_hidden
            && conversation.work_started_at.is_none()
            && *conversation.phase == ConversationPhase::Streaming
            && !stream.iter().any(|atom| match &atom.row.body {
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
        let work_timer = conversation.work_started_at.is_some();
        let topology: Vec<_> = stream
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
        // Count the actual input blocks, even when a boundary-role message
        // renders as one result atom. A nested duplicate still invalidates pairing.
        let stream_call_ids: Vec<_> = conversation
            .streaming
            .filter(|_| !conversation.streaming_hidden)
            .into_iter()
            .flat_map(|stream| stream.blocks.values())
            .chain(
                self.live
                    .iter()
                    .flat_map(|(live, _)| live.message.blocks.iter()),
            )
            .filter_map(|block| match block {
                ContentBlock::ToolCall { id, .. } => Some(id.clone()),
                _ => None,
            })
            .collect();
        // Text/argument token updates alter only the cached tail. Matching and
        // committed payloads are untouched until operation topology changes.
        if !committed_fold_changed
            && self.projected_sources == self.source_revision
            && previous_source_revision == self.source_revision
            && topology == self.stream_topology
            && stream_call_ids == self.stream_call_ids
            && placeholder == self.projected_placeholder
            && work_timer == self.projected_work_timer
            && (!self.pending
                || self
                    .pending_pairs
                    .iter()
                    .all(|(call, result)| !may_form(call, result)))
        {
            let mut changed = vec![];
            let mut refresh_stream_states = false;
            if !placeholder {
                for atom in &stream {
                    let Some(index) = self.stream_display.get(&atom.row.sources[0].key).copied()
                    else {
                        continue;
                    };
                    let current = &mut self.rows[index];
                    let mut row = atom.row.clone();
                    if current.key != row.key {
                        row = current.clone();
                        let replaced: HashSet<_> =
                            atom.row.sources.iter().map(|source| source.key).collect();
                        row.sources.retain(|source| !replaced.contains(&source.key));
                        row.sources.extend(atom.row.sources.clone());
                        if let (DisplayBody::Information(input), DisplayBody::Information(output)) =
                            (&mut row.body, &atom.row.body)
                        {
                            input.sections.retain(|section| {
                                section
                                    .sources
                                    .iter()
                                    .all(|source| !replaced.contains(&source.key))
                            });
                            Self::append_output(input, output);
                        }
                    }
                    let tool_row = self
                        .tool_rows
                        .iter()
                        .find(|(row_index, _, _)| *row_index == index);
                    if let Some((_, id, settled)) = tool_row
                        && let DisplayBody::Information(info) = &mut row.body
                    {
                        let state = Self::tool_state(conversation, id, *settled);
                        info.state = Some(state);
                        // The live atom is rebuilt from source blocks and never
                        // carries the observation-owned annotations that
                        // refresh_tool_states keeps on the row: local timing, the
                        // execution interval, and the partial output section it
                        // appends for a running invocation. Carry them over before
                        // comparing, otherwise every pass strips and re-applies
                        // them, `changed` never empties, and the refresh below
                        // re-notifies the scroller that observed this pass -- an
                        // observer loop that starves the frame which would settle
                        // the deferred pairing.
                        if let DisplayBody::Information(previous) = &current.body {
                            if info.timing.is_none() {
                                info.timing = previous.timing;
                            }
                            if info.execution_duration.is_none() {
                                info.execution_duration = previous.execution_duration;
                            }
                            if settled.is_none() {
                                let observed: Vec<_> = previous
                                    .sections
                                    .iter()
                                    .filter(|section| section.kind == SectionKind::Output)
                                    .cloned()
                                    .collect();
                                info.sections
                                    .retain(|section| section.kind != SectionKind::Output);
                                if state == ActivityState::Running {
                                    info.sections.extend(observed);
                                }
                            }
                        }
                    }
                    if *current != row {
                        *current = row;
                        changed.push(index);
                        refresh_stream_states |= tool_row.is_some();
                    }
                }
            }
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
        let mut atoms: Vec<_> = self.folded_committed.clone();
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
            atoms.extend(stream.iter().cloned());
            self.placeholder_key = None;
        }
        atoms.extend(stopped_duration);
        if work_timer {
            let key = match self.work_timer_key {
                Some(key) => key,
                None => {
                    let key = self.allocate().1;
                    self.work_timer_key = Some(key);
                    key
                }
            };
            atoms.push(Atom {
                row: DisplayRow {
                    key,
                    sources: vec![],
                    body: DisplayBody::LiveWorkTimer,
                },
                operation: Operation::Boundary,
                identity: BlockIdentity::Unknown,
                visible: true,
            });
        }
        #[cfg(any(test, feature = "test-support"))]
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
        self.projected_work_timer = work_timer;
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

    fn fold_execution(&mut self, atoms: Vec<Atom>, conversation: TranscriptRead<'_>) -> Vec<Atom> {
        let atoms = self.fold_thinking(atoms, conversation);
        let mut output = Vec::with_capacity(atoms.len());
        for atom in atoms {
            let DisplayBody::Prose {
                role: MessageRole::Assistant,
                blocks,
            } = &atom.row.body
            else {
                output.push(atom);
                continue;
            };
            let Some(text) = blocks.first().and_then(|block| block.text.as_ref()) else {
                output.push(atom);
                continue;
            };
            if !text.contains("```") && !text.contains("~~~") {
                output.push(atom);
                continue;
            }
            let source = &atom.row.sources[0];
            let mut evidence = Vec::new();
            if let Some(index) = source.timeline_index {
                for candidate in [Some(index), index.checked_add(1)].into_iter().flatten() {
                    if let Some(message) = conversation.timeline.get(candidate).and_then(message)
                        && message.role == MessageRole::Assistant
                        && message.visibility == MessageVisibility::Visible
                    {
                        evidence.extend(
                            message
                                .blocks
                                .iter()
                                .enumerate()
                                .filter(|(position, _)| {
                                    candidate != index || *position > source.block_index
                                })
                                .map(|(_, block)| block),
                        );
                    }
                }
                if index + 1 == conversation.timeline.len()
                    && !conversation.streaming_hidden
                    && let Some(stream) = conversation.streaming
                {
                    evidence.extend(stream.blocks.values());
                }
            } else if let Some(ix) = self.live.iter().position(|(_, atoms)| {
                atoms
                    .iter()
                    .any(|atom| atom.row.sources.iter().any(|s| s.key == source.key))
            }) {
                for (offset, (live, _)) in self.live[ix..].iter().take(2).enumerate() {
                    if live.message.role == MessageRole::Assistant {
                        evidence.extend(
                            live.message
                                .blocks
                                .iter()
                                .enumerate()
                                .filter(|(position, _)| {
                                    offset > 0
                                        || position.saturating_add(live.block_offset.unwrap_or(0))
                                            > source.block_index
                                })
                                .map(|(_, block)| block),
                        );
                    }
                }
            } else if let Some(stream) = conversation.streaming {
                evidence.extend(
                    stream
                        .blocks
                        .iter()
                        .filter(|(position, _)| **position > source.block_index)
                        .map(|(_, block)| block),
                );
            }
            evidence.retain(|block| matches!(block, ContentBlock::ToolCall { .. }));
            let workflow_blocks = source
                .timeline_index
                .and_then(|index| conversation.timeline.get(index))
                .and_then(message)
                .filter(|message| {
                    message.role == MessageRole::Assistant
                        && message.visibility == MessageVisibility::Visible
                })
                .map(|message| message.blocks.as_slice())
                .or_else(|| {
                    self.live
                        .iter()
                        .find(|(_, atoms)| {
                            atoms
                                .iter()
                                .any(|atom| atom.row.sources.iter().any(|s| s.key == source.key))
                        })
                        .map(|(live, _)| live.message.blocks.as_slice())
                })
                .unwrap_or_default();
            if let Some(cached) = self.execution_cache.get(&atom.row.key)
                && cached.original == atom.row
                && cached.workflow_blocks == workflow_blocks
                && cached.evidence.iter().eq(evidence.iter().copied())
            {
                output.extend(cached.children.iter().cloned());
                continue;
            }
            let mut ranges = execution::ranges(text, &evidence);
            if let Some((block_index, range)) = execution::workflow_range(workflow_blocks)
                && block_index == source.block_index
                && let Some(ContentBlock::Text(original)) = workflow_blocks.get(block_index)
            {
                // Tagged reasoning can leave a prose slice of this source block.
                // Translate original offsets only for an unambiguous exact slice.
                let mut matches = original.match_indices(text.as_ref());
                if let Some((offset, _)) = matches.next()
                    && matches.next().is_none()
                    && range.start >= offset
                    && range.end <= offset + text.len()
                {
                    ranges.push(range.start - offset..range.end - offset);
                }
            }
            let designated = ranges.clone();
            if source.timeline_index.is_none() {
                ranges.extend(execution::preview_ranges(text));
            }
            ranges.sort_by_key(|range| range.start);
            let mut merged: Vec<std::ops::Range<usize>> = Vec::new();
            for range in ranges {
                if let Some(previous) = merged.last_mut()
                    && range.start < previous.end
                {
                    previous.end = previous.end.max(range.end);
                } else {
                    merged.push(range);
                }
            }
            let ranges = merged;
            let cached_evidence = evidence.into_iter().cloned().collect();
            let workflow_blocks = workflow_blocks.to_vec();
            if ranges.is_empty() {
                self.execution_cache.insert(
                    atom.row.key,
                    ExecutionProjection {
                        original: atom.row.clone(),
                        evidence: cached_evidence,
                        workflow_blocks,
                        children: vec![atom.clone()],
                    },
                );
                output.push(atom);
                continue;
            }
            let original = atom.row.clone();
            let output_start = output.len();
            let mut cursor = 0;
            let mut parts = Vec::new();
            for range in ranges {
                if cursor < range.start {
                    parts.push((cursor..range.start, false));
                }
                cursor = range.end;
                parts.push((range, true));
            }
            if cursor < text.len() {
                parts.push((cursor..text.len(), false));
            }
            for (ordinal, (range, code)) in parts.into_iter().enumerate() {
                let mut child = atom.clone();
                let (source_key, key) = if ordinal == 0 {
                    (source.key, atom.row.key)
                } else if let Some(keys) = self.execution_keys.get(&(atom.row.key, ordinal)) {
                    *keys
                } else {
                    let keys = self.allocate();
                    self.execution_keys.insert((atom.row.key, ordinal), keys);
                    keys
                };
                child.row.key = key;
                for source in &mut child.row.sources {
                    source.key = source_key;
                }
                let kind = if designated
                    .iter()
                    .any(|proven| proven.start <= range.start && proven.end >= range.end)
                {
                    InformationKind::ExecutionCode
                } else {
                    InformationKind::CodePreview
                };
                let slice = &text[range];
                child.row.body = if code {
                    let mut body = Self::info(
                        kind,
                        None,
                        execution::summary(slice),
                        vec![Content::text(slice.to_owned())],
                        SectionKind::Input,
                        true,
                    );
                    if let DisplayBody::Information(info) = &mut body {
                        info.sections[0].sources = child.row.sources.clone();
                    }
                    body
                } else {
                    let mut blocks = prose_blocks(&[ContentBlock::Text(slice.to_owned())]);
                    blocks[0].markdown_context = Some(text.clone());
                    DisplayBody::Prose {
                        role: MessageRole::Assistant,
                        blocks,
                    }
                };
                output.push(child);
            }
            self.execution_cache.insert(
                original.key,
                ExecutionProjection {
                    original,
                    evidence: cached_evidence,
                    workflow_blocks,
                    children: output[output_start..].to_vec(),
                },
            );
        }
        output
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
        #[cfg(test)]
        {
            self.tool_state_refreshes += 1;
        }
        self.observed_tool_states = tool_activities()
            .map(|(id, activity)| (id.clone(), (activity.state, activity.execution_duration)))
            .collect();
        let mut outputs = HashMap::new();
        for (_, id, settled) in &self.tool_rows {
            if settled.is_none()
                && Self::tool_state(conversation, id, *settled) == ActivityState::Running
                && let Some(activity) = conversation.activities.get(id)
            {
                // Deferred call/result pairs may share an ID. Clone its latest
                // only once, and never let a settled row mask a live consumer.
                outputs
                    .entry(id.clone())
                    .or_insert_with(|| activity.latest.clone());
            }
        }
        self.observed_tool_outputs = outputs;
        self.observed_tool_timings = conversation.tool_timings.cloned().unwrap_or_default();
        self.observed_phase = Some(conversation.phase.clone());
        for (index, id, settled) in &self.tool_rows {
            let DisplayBody::Information(info) = &mut self.rows[*index].body else {
                continue;
            };
            let state = Self::tool_state(conversation, id, *settled);
            let timing = info
                .execution_duration
                .or_else(|| {
                    conversation
                        .activities
                        .get(id)
                        .filter(|activity| {
                            activity.kind == ActivityKind::Tool
                                && info.label.as_deref() == Some(activity.label.as_str())
                        })
                        .and_then(|activity| activity.execution_duration)
                })
                .map(|elapsed| ActivityTiming::Reported { elapsed })
                .or_else(|| {
                    conversation
                        .tool_timings
                        .and_then(|timings| timings.get(id))
                        .filter(|observed| {
                            info.kind.is_tool()
                                && info.label.as_deref() == Some(observed.tool_name.as_str())
                        })
                        .map(|observed| observed.timing)
                });
            // Partial output belongs to the actual invocation, before group caching.
            // A settled result remains the sole authority for completed output.
            if settled.is_none() {
                let mut sections = info.sections.clone();
                sections.retain(|section| section.kind != SectionKind::Output);
                if state == ActivityState::Running
                    && let Some(content) = conversation
                        .activities
                        .get(id)
                        .and_then(|activity| activity.latest.as_ref())
                        .and_then(|latest| latest.get("content"))
                        .and_then(|content| content.as_array())
                {
                    let blocks = content
                        .iter()
                        .map(|block| match block["type"].as_str() {
                            Some("text") => ContentBlock::Text(
                                block["text"].as_str().unwrap_or_default().into(),
                            ),
                            Some("image") => ContentBlock::Image {
                                mime_type: block["mimeType"].as_str().map(str::to_owned),
                                data: block["data"].as_str().map(str::to_owned),
                            },
                            _ => ContentBlock::Unknown(block.clone()),
                        })
                        .collect::<Vec<_>>();
                    sections.push(DetailSection {
                        kind: SectionKind::Output,
                        sources: info.sections[0].sources.clone(),
                        contents: Content::blocks(
                            &blocks,
                            matches!(info.label.as_deref(), Some("bash" | "Bash" | "exec")),
                        ),
                    });
                }
                if sections != info.sections {
                    info.sections = sections;
                    changed.push(*index);
                }
            }
            if info.state != Some(state) || info.timing != timing {
                info.state = Some(state);
                info.timing = timing;
                changed.push(*index);
            }
        }
    }

    pub(crate) fn tool_states_changed(&self, conversation: TranscriptRead<'_>) -> bool {
        let activities = || {
            conversation.activities.iter().filter(|(_, activity)| {
                matches!(activity.kind, ActivityKind::Tool | ActivityKind::Bash)
            })
        };
        conversation
            .tool_timings
            .map_or(!self.observed_tool_timings.is_empty(), |timings| {
                timings != &self.observed_tool_timings
            })
            || self.observed_phase.as_ref() != Some(conversation.phase)
            || self.observed_tool_states.len() != activities().count()
            || activities().any(|(id, activity)| {
                self.observed_tool_states.get(id)
                    != Some(&(activity.state, activity.execution_duration))
            })
            || self.observed_tool_outputs.iter().any(|(id, previous)| {
                conversation
                    .activities
                    .get(id)
                    .map(|activity| &activity.latest)
                    != Some(previous)
            })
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

    pub fn source_location(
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

impl Presentation {
    #[cfg(any(test, feature = "test-support"))]
    pub fn committed_visits(&self) -> usize {
        self.committed_visits
    }
}

impl Presentation {
    #[cfg(any(test, feature = "test-support"))]
    pub fn formatted_atoms(&self) -> usize {
        self.formatted_atoms
    }
}

impl Presentation {
    #[cfg(any(test, feature = "test-support"))]
    pub fn matched_atoms(&self) -> usize {
        self.matched_atoms
    }
}
