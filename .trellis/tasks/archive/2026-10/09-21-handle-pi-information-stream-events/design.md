# Pi information stream event projection design

## Status

Implemented and independently reviewed. History/activity projection and typed extension-notification severity are complete; current test execution remains blocked by unrelated concurrent file-editor test compilation errors.

## Summary

Replace the UI-local `get_entries` switch with a typed history decoder and replay reducer. Apply the same message visibility rules to history and live messages, add compact state markers for model and thinking-level changes, and introduce structured adapters for detached background tasks and subagents.

Pi remains authoritative for session entries. Extension payloads remain authoritative for detached activity state. The GUI does not edit Pi JSONL, infer state from prose, or invoke extension tools indirectly through synthetic prompts.

## Ownership boundaries

| Layer | Owns | Does not own |
|---|---|---|
| `src/pi/protocol.rs` | RPC records, message and content normalization | History replay or UI state |
| `src/pi/session_entry.rs` | Typed `get_entries` entry decoding and raw fallback | Conversation mutation |
| `src/pi/activity.rs` | Validated extension activity snapshots and status mapping | Activity storage or rendering |
| `src/domain.rs` | History replay, visibility, deduplication, metadata, activity correlation | Raw JSON field extraction |
| `src/ui.rs` | Applying domain effects, session-name updates, and rendering typed items | Session-entry or extension-payload parsing |

The two new Pi modules remove protocol knowledge from `app.rs` without mixing historical entries into the live RPC event enum.

## Data flow

### History and reconnect

```text
get_entries response
  -> decode_history_batch(data)
  -> HistoryBatch { entries, leaf_id }
  -> ConversationState::apply_history_batch(batch, mode)
  -> timeline markers/messages + metadata + detached activities + app effects
  -> GPUI rendering
```

### Live stream

```text
tool_execution_* / message_end
  -> existing PiEvent decoder
  -> structured activity adapter when result/details match
  -> ConversationState reducer
  -> persistent activity shelf

custom message_end
  -> normalized visibility + custom type/details
  -> structured terminal activity adapter when recognized
  -> compact timeline marker + activity update
```

## Historical entry contract

`decode_history_batch` validates the response envelope once and returns:

```rust
struct HistoryBatch {
    entries: Vec<SessionEntry>,
    leaf_id: Option<String>,
}

struct EntryMeta {
    id: Option<String>,
    parent_id: Option<String>,
    timestamp: Option<String>,
    raw: Value,
}

enum SessionEntryKind {
    Message(NormalizedMessage),
    ModelChange { provider: Option<String>, model_id: Option<String> },
    ThinkingLevelChange { level: Option<String> },
    Usage,
    CustomState { custom_type: Option<String> },
    CustomMessage(NormalizedMessage),
    Label,
    SessionInfo { name: Option<String> },
    BranchSummary(NormalizedMessage),
    Compaction(NormalizedMessage),
    Unknown { entry_type: Option<String> },
}
```

Missing optional fields remain `None`. An entry with an unknown `type` retains its complete raw value. A malformed entry becomes a diagnostic or unknown entry without blocking later entries.

## Entry projection matrix

| Entry | Domain effect | Timeline |
|---|---|---|
| system message | retain recognized hidden metadata | hidden |
| user, assistant, tool result, bash message | append normalized message; inspect structured activity details | visible |
| custom role message with `display: true` | append normalized custom message unless a purpose-built activity notification handles it | visible |
| custom role message with `display: false` | retain recognized hidden metadata | hidden |
| `model_change` | update current provider/model | compact marker |
| `thinking_level_change` | update current thinking level | compact marker |
| `usage` | retain recognized metadata | hidden |
| `custom` | retain recognized metadata | hidden |
| `custom_message` | apply `display`; run custom activity adapter | visible, hidden, or compact marker |
| `session_info` | return session-name effect to `AppView` | hidden |
| `label` | retain recognized metadata | hidden |
| `branch_summary` | append normalized summary | visible, collapsed by existing policy |
| `compaction` | append normalized summary | visible, collapsed by existing policy |
| unknown | append typed fallback | collapsed fallback labeled with raw type |

`NormalizedMessage` gains explicit custom metadata and visibility rather than forcing consumers to inspect `raw`:

```rust
enum MessageVisibility { Visible, Hidden }

struct NormalizedMessage {
    visibility: MessageVisibility,
    custom_type: Option<String>,
    details: Option<Value>,
    // existing role, blocks, tool fields, stop reason, and raw value
}
```

## Replay, cursor, and deduplication

`ConversationState` stores entry IDs already applied to its history projection. Incremental batches skip repeated IDs and still advance `last_entry_id` in append order. Entries without IDs produce a diagnostic and are applied once per received batch because they cannot be durable cursors.

A full replay calls `reset_history_projection` before applying entries. The reset clears:

- timeline items sourced from history
- recognized hidden history metadata
- history entry IDs and cursor
- detached activities reconstructed only from history
- current model/thinking metadata derived from history

It preserves drafts, extension dialogs, live queues, and unrelated live runtime state. Each activity records its source entry or live event so a resync can remove only history-derived state.

`leafId` from every successful response replaces the prior value. An invalid cursor still triggers one full request, but `ui.rs` delegates reset and replay behavior to the domain API.

## Timeline markers

Add a typed marker variant rather than formatting protocol values in the renderer:

```rust
struct TimelineMarker {
    id: String,
    kind: MarkerKind,
    title: String,
    detail: Option<String>,
    state: Option<ActivityState>,
    raw: Option<Value>,
}
```

Marker kinds initially cover model change, thinking-level change, background task terminal state, and subagent terminal state. Markers render as compact rows with restrained status color. Raw details are collapsed and local.

Unknown items gain an extracted type label such as `Unknown Pi entry: future_type`; raw JSON remains collapsed.

## Extension notification severity

Keep notification severity structured across protocol, domain, and rendering:

```rust
enum ExtensionNotificationLevel {
    Info,
    Warning,
    Error,
    Unknown(String),
}

enum TimelineItem {
    // existing variants
    Notification {
        message: String,
        level: ExtensionNotificationLevel,
    },
}
```

`normalize_extension_event` converts `notifyType` case-insensitively and preserves unknown strings. `ConversationState::apply` projects `ExtensionNotification` to `TimelineItem::Notification` without adding an application banner.

Rendering matrix:

| Severity | Presentation |
|---|---|
| Info | compact neutral/info row, information icon, no large filled error block |
| Warning | compact warning-container row with warning icon |
| Error | error-container row with error icon |
| Unknown | compact neutral row labeled with the preserved raw severity |

`TimelineItem::Diagnostic` remains the explicit error path for malformed transport records, command failures, runtime stderr, extension errors, and other actual failures.

## Detached activity contract

The protocol adapter returns typed mutations:

```rust
enum DetachedActivityKind { BackgroundTask, Subagent }

struct DetachedActivitySnapshot {
    kind: DetachedActivityKind,
    external_id: String,
    label: String,
    state: ActivityState,
    source_tool_call_id: Option<String>,
    output_path: Option<String>,
    error: Option<String>,
    details: Value,
}
```

The map key is namespaced as `background-task:<id>` or `subagent:<id>`. Repeated snapshots update the existing item.

### Background task adapter

Accept these validated shapes:

- tool result `details.task` containing at least string `id` and known `status`
- status result `details.tasks[]` containing the same snapshot shape
- custom message `customType == "background-task-notification"` whose `details` are a task snapshot

This payload-shape adapter covers `bg_run`, `bg_run_pi_attested`, delegated tasks, and Fusion tasks when they expose the shared `BgTaskSnapshot`. It does not depend on an exhaustive tool-name list.

Status mapping:

| Extension status | Domain state |
|---|---|
| `running` | `Running` |
| `completed` | `Succeeded` |
| `failed` | `Failed` |
| `killed` | `Cancelled` |

### Subagent adapter

Accept these validated shapes:

- detached `Agent` result with `status == "background"` and string `agentId`
- `subagent-notification` details with string `id` and known status
- each object in `subagent-notification.details.others`

Status mapping:

| Extension status | Domain state |
|---|---|
| `background`, `running` | `Running` |
| `queued` | `Queued` |
| `completed`, `steered` | `Succeeded` |
| `error` | `Failed` |
| `aborted`, `stopped` | `Cancelled` |

`get_subagent_result` remains a normal tool result because version 0.19.0 exposes its status as prose. A future structured payload can be added to the adapter without changing the reducer.

### Generic tool behavior

When a tool-end result contains one detached launch snapshot, replace the short tool-call activity with the detached item and keep the tool-call ID as provenance. The launch is running or queued even though the launch tool succeeded.

Status-list results update matching detached items while the status-query tool follows the ordinary tool lifecycle. Results that do not validate as detached snapshots retain the existing generic behavior.

## Activity shelf UX

Each detached row shows:

- kind icon or text label
- human-readable name or description
- shortened stable external ID
- queued, running, completed, failed, or cancelled state

Rows use stable dimensions. Expanding a row shows available structured details such as full ID, output path, model, error, exit code, result preview, or duration. The UI never renders raw notification XML as the primary content.

Completed and failed activities remain in the shelf for inspection, matching the parent prototype contract. Dismiss controls remain deferred because the current domain has no dismissal state.

The conversation header shows the latest model and thinking level when known. State-change markers preserve when each change occurred.

## Failure and compatibility behavior

- Unknown session entry: collapsed fallback, continue replay.
- Unknown extension notification severity: preserve the raw severity and render a neutral compact notification row.
- Known entry with missing optional fields: partial typed marker or metadata, continue replay.
- Activity payload with missing ID or unknown status: leave it as a normal custom/tool message and preserve raw data.
- Duplicate activity snapshot: update one namespaced item.
- Notification received before launch history: create the item from the terminal snapshot.
- Older sessions without system entries or visibility fields: preserve current visible-message behavior.
- Extension schema changes: adapter rejects the shape without breaking generic rendering.

## Security and privacy

System prompt sections, tool declarations, hidden custom messages, and extension custom state stay out of the normal transcript. Raw values remain local. Output paths and result previews are shown only within the owning session.

## Rollback

The change is a projection-only migration. It writes no Pi or GUI persistence schema. Rolling back restores the prior rendering and loses only derived in-memory metadata and activity classification.

## Validation strategy

- Unit-test session-entry decoding and visibility in `src/pi/session_entry.rs`.
- Unit-test background-task and subagent payload adapters in `src/pi/activity.rs`.
- Unit-test full and incremental replay, deduplication, state markers, and detached lifecycle transitions in `src/domain.rs`.
- Keep existing protocol framing, streaming, queue, retry, compaction, runtime isolation, persistence, and workspace tests unchanged.
- Run formatting, build, full tests, clippy, LSP diagnostics, and a native launch against an existing session containing hidden system context and known metadata entries.
