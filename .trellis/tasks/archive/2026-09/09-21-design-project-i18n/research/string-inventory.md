# Rust String Inventory

Scope: all current Rust sources under `src/`, with focused coverage of `app.rs`, `domain.rs`, `persistence.rs`, `workspace.rs`, `main.rs`, and `pi/*.rs`. This is an implementation checklist, not a proposed translation.

Ownership rules:

- **application-owned**: localize through a catalog `MessageId`.
- **external verbatim**: Pi, extension, user, filesystem, serde, or OS text; preserve exactly and interpolate only into an application-owned shell.
- **protocol token**: wire value, JSON field, persisted identifier, widget/control ID, or registry identifier; never translate.
- **internal-only**: panic/debug/implementation text not intended for UI; keep out of the catalog unless its data flow changes.
- **test-only**: fixture/assertion text; preserve unless the test is explicitly testing localization.

`None` in the Test column means there is no current direct assertion for the text or rendered result.

The dotted names in the `Future MessageId` column are logical catalog paths for
review. Rust enum variants use PascalCase and concrete FTL identifiers use the
kebab-case mapping defined in `design.md`. For example,
`workspace.preview.too_large` maps to `WorkspacePreviewTooLarge` and
`workspace-preview-too-large`. Runtime values are never converted into keys.

## `src/app.rs`

| ID | Source | Current text / pattern | Ownership | Future `MessageId` or keep reason | Dynamic parameters | Test |
|---|---|---|---|---|---|---|
| APP-001 | `MiniPiApp::new` L111 | `Message Pi or queue guidance` | application-owned | `composer.placeholder` | none | None; add catalog lookup test |
| APP-002 | `MiniPiApp::new` L112; `render_session_sidebar` L986 | `Session name` placeholder + aria label | application-owned | `session.name.placeholder`, `session.name.aria` | none | None; add widget accessibility test |
| APP-003 | `MiniPiApp::new` L114-L116; `render_conversation` L1188 | `Extension response` placeholder/aria | application-owned | `extension.response.placeholder`, `extension.response.aria` | none | None |
| APP-004 | `render_conversation` L1204-L1207 | `Extension editor response` aria label | application-owned | `extension.editor_response.aria` | none | None |
| APP-005 | `persist_catalog` L190 | `Could not save GUI metadata: {error}` | application-owned shell + external verbatim detail | `error.metadata.save` | `error` | None |
| APP-006 | `load_directory` L207 | `Workspace is unavailable` | application-owned | `error.workspace.unavailable` | none | None |
| APP-007 | `load_preview` L230; `render_workspace` L1666 | `workspace is unavailable` reason, later `Could not read {path}: {reason}` | application-owned | use `error.workspace.unavailable` as a structured cause; do not translate by nesting rendered English | `path` | None |
| APP-008 | `apply_background_event` L311 | `Could not load Pi sessions: {error}` | application-owned shell + external verbatim detail | `error.sessions.load` | `error` | None |
| APP-009 | `apply_background_event` L322 | `Could not read workspace: {error}` | application-owned shell + external verbatim detail | `error.workspace.read` | `error` | None |
| APP-010 | `apply_runtime_event` L370-L372 | `Pi needs input` | application-owned fallback | `extension.background.default_title` | none | None |
| APP-011 | `apply_runtime_event` L380-L381 | `Unknown session` | application-owned fallback | `session.unknown` | none | None |
| APP-012 | `apply_runtime_event` L382 | `{owner} extension {level}: {message}` | application-owned shell + external verbatim fields | `extension.notification.banner` | `owner`, `level`, `message` | None |
| APP-013 | `apply_runtime_event` L443-L445 | `Could not recover Pi entries after an invalid cursor: {error}` | application-owned shell + external verbatim detail | `error.entries.invalid_cursor_recovery` | `error` | None |
| APP-014 | `apply_runtime_event` L452-L455 | `Pi command {command} failed: {error}` | application-owned shell + protocol/external fields | `error.pi_command.failed` | `command`, `error` | None |
| APP-015 | `apply_runtime_event` L454-L455 | `unknown`; `unknown error` fallbacks | application-owned | `common.unknown`, `error.unknown` | none | None |
| APP-016 | `apply_runtime_event` L479-L481 | `Could not abort Pi after clearing the queue: {error}` | application-owned shell + external verbatim detail | `error.pi_abort_after_clear` | `error` | None |
| APP-017 | `apply_runtime_event` L506-L507 | `Pi returned a different session identity; the runtime was stopped` | application-owned | `error.runtime.session_identity_mismatch` | none | None |
| APP-018 | `apply_runtime_event` L531-L533 | `Ignored malformed Pi RPC record: {error}. Record: {line}` | application-owned shell + external verbatim fields | `diagnostic.rpc.malformed_record` | `error`, `line` | None |
| APP-019 | `apply_runtime_event` L535-L540 | raw Pi stderr line shown as diagnostic | external verbatim inside localized shell | Wrap with `diagnostic.pi_stderr` and preserve `line` exactly | `line` | None |
| APP-020 | `apply_runtime_event` L551 | `Pi RPC exited with status {code:?}` | application-owned | `error.rpc.exited` | optional integer `code` | None |
| APP-021 | `ensure_runtime` L576 | `session was not found` | application-owned error | `error.session.not_found` | none | None |
| APP-022 | `create_session` L646 | `New session` default name | application-owned | `session.default_name`; store semantic default separately so locale changes do not persist translated text | none | None |
| APP-023 | `archive_selected` L720 | `Wait for queued or active work to settle before archiving` | application-owned | `session.archive.wait_for_settle` | none | `domain::queued_messages_block_archive_even_when_runtime_state_is_idle` tests guard only |
| APP-024 | `send_composer` L765 | `Create or select a session before sending a message` | application-owned | `composer.error.no_session` | none | None |
| APP-025 | `abort_selected` L813 | `Could not clear queued messages: {error}` | application-owned shell + external verbatim detail | `error.queue.clear` | `error` | None |
| APP-026 | `respond_to_extension` L829 | `The extension request expired before the response was sent` | application-owned | `extension.response.expired` | none | `domain::dialog_timeout_expires_without_sending_a_late_response` tests state, not text |
| APP-027 | `respond_to_extension` L841 | `Could not answer extension request: {error}` | application-owned shell + external verbatim detail | `error.extension.respond` | `error` | None |
| APP-028 | `mark_runtime_error` L854-L860 | propagated runtime/anyhow reason displayed directly | external verbatim today | Prefer typed error + localized shell; until then preserve exact to avoid double translation | `reason` | None |
| APP-029 | `render_session_sidebar` L906; L945; `render_conversation` L1031 | `SessionSummary::display_name()` output | mixed | See DOM-002: external session name verbatim, catalog fallback only | session name | None |
| APP-030 | `render_session_sidebar` L911 | `RuntimeState::label()` | application-owned | See DOM-001 status keys | runtime state | None |
| APP-031 | `render_session_sidebar` L918; `format_age` L1904-L1910 | `updated {age}`; `now`; `{n}m ago`; `{n}h ago`; `{n}d ago` | application-owned | `session.updated`, `relative_time.now/minutes/hours/days`; use locale plural rules | `age`, `n` | None; add boundary/plural tests |
| APP-032 | `render_session_sidebar` L931-L950 | `ARCHIVED`; `Restore` | application-owned | `session.archived.heading`, `session.restore` | none | None |
| APP-033 | `render_session_sidebar` L972-L978 | `Sessions`; `New session` tooltip | application-owned | `session.list.heading`, `session.new.tooltip` | none | None |
| APP-034 | `render_session_sidebar` L995-L1017 | `Rename`; `Archive`; `Archive is available after the session settles` | application-owned | `session.rename`, `session.archive`, `session.archive.disabled_tooltip` | none | None |
| APP-035 | `render_conversation` L1032 | `No session selected` | application-owned | `conversation.no_session_title` | none | None |
| APP-036 | `render_conversation` L1038-L1039 | extension-provided pane title | external verbatim | Preserve `setTitle.title`; see PRO-017 | `title` | `protocol::extension_fire_and_forget_methods_are_not_dialogs` checks decoding only |
| APP-037 | `render_conversation` L1058 | `Start a conversation with Pi` | application-owned | `conversation.empty` | none | None |
| APP-038 | `render_conversation` L1090-L1092 | `Status: {phase}` | application-owned | `conversation.status` + phase key from APP-057 | `phase` | None |
| APP-039 | `render_conversation` L1102-L1103 | activity label + activity-state label | mixed | Activity state uses APP-058; tool names external; built-ins use DOM-005/006/008 | `label`, `state` | reducer tests cover state only |
| APP-040 | `render_conversation` L1122 | `{queued} queued message(s)` | application-owned | `queue.message_count`; ICU/Fluent plural | `queued` | None |
| APP-041 | `render_conversation` L1129-L1132 | `Select`; `Confirm`; `Input`; `Editor` | application-owned | `extension.method.select/confirm/input/editor` | none | `protocol::extension_input_fields_are_preserved` checks protocol values only |
| APP-042 | `render_conversation` L1138 | ` Expires in {seconds} s.` | application-owned | `extension.expires_in`; no leading-space coupling | `seconds` | None; add singular/plural test |
| APP-043 | `render_conversation` L1141-L1145 | extension `title`, else `message`, else `Extension request` | mixed | Preserve title/message verbatim; `extension.request.default_label` for fallback | title/message | protocol input-fields test covers preservation |
| APP-044 | `render_conversation` L1152-L1157 | extension option labels | external verbatim | Preserve each option exactly | `option` | None |
| APP-045 | `render_conversation` L1166-L1227 | `Confirm`; `Decline`; `Submit`; `Cancel` | application-owned | `common.confirm/decline/submit/cancel` | none | None |
| APP-046 | `render_conversation` L1244-L1246 | `This request belongs to the selected session.{timeout}` | application-owned | `extension.request.selected_session`; render timeout separately | optional timeout | None |
| APP-047 | `render_conversation` L1259-L1277 | `Steer`; `Follow-up` | application-owned | `queue.mode.steer`, `queue.mode.follow_up` | none | None |
| APP-048 | `render_conversation` L1353-L1374 | `Message Pi` aria; `Abort`; `Queue`; `Send` | application-owned | `composer.aria`, `session.abort`, `composer.queue`, `composer.send` | running state selects key | None |
| APP-049 | `render_timeline_item` L1422-L1430 | `Unknown Pi event`; `Could not format payload` | application-owned shell/fallback | `timeline.unknown_event`, `error.payload.format` | none | `protocol::unknown_event_and_content_are_preserved` tests preservation only |
| APP-050 | `render_message` L1453-L1487 | `Thinking`; `Tool: {name}`; `Image ({mime})`; `unknown type`; `Unknown content block` | application-owned shell + external tool/MIME | `message.thinking`, `message.tool`, `message.image`, `message.image.unknown_type`, `message.unknown_block` | `name`, `mime` | protocol unknown-content test covers raw preservation only |
| APP-051 | `render_message` L1500-L1521 | `Empty message`; `error` | application-owned | `message.empty`, `message.error_badge` | none | None |
| APP-052 | `render_workspace` L1564-L1585 | `.` and `..` path/navigation labels | protocol token | Keep as filesystem navigation notation | none | None |
| APP-053 | `render_workspace` L1621-L1666 | `Select a text file to preview it`; `Loading {path}`; `{path}  \|  {bytes} bytes\n\n{content}` | application-owned shell + external content | `workspace.preview.empty`, `workspace.preview.loading`, `workspace.preview.text` | `path`, `bytes`, verbatim `content` | `workspace::preview_distinguishes_text_binary_oversized_and_missing` tests states only |
| APP-054 | `render_workspace` L1639-L1659 | `{path} is binary or not valid UTF-8 ({bytes} bytes)`; `{path} is too large to preview ({bytes} bytes, limit {limit})`; `{path} no longer exists`; `Access to {path} is outside the workspace` | application-owned | `workspace.preview.binary/oversized/missing/denied` | `path`, `bytes`, `limit` | workspace preview/escape tests cover states only |
| APP-055 | `render_workspace` L1666 | `Could not read {path}: {reason}` | application-owned shell + external/app-owned cause | `workspace.preview.unreadable` | `path`, `reason` | preview test covers state only |
| APP-056 | `render_workspace` L1683-L1689 | `Workspace`; `Refresh current folder` | application-owned | `workspace.heading`, `workspace.refresh.tooltip` | none | None |
| APP-057 | `conversation_phase_label` L1914-L1923 | `settled`, `queued`, `streaming`, `retrying`, `compacting`, `waiting for input`, `failed`, `aborted` | application-owned | `conversation.phase.*` | enum variant | None; add exhaustive enum test |
| APP-058 | `activity_state_label` L1927-L1935 | `queued`, `running`, `waiting`, `completed`, `failed`, `cancelled`, `interrupted` | application-owned | `activity.state.*` | enum variant | None; add exhaustive enum test |
| APP-059 | `render` L1774-L1799 | `Dismiss`; `Background session needs input: {title}`; `Open` | application-owned shell + external title | `common.dismiss`, `extension.background.notice`, `common.open` | verbatim `title` | None |
| APP-060 | `open_app` L1813-L1817 | `WindowOptions::default()`; no explicit window title; panic `failed to open minipi-ui window` | title: application-owned missing; panic: internal-only | Add `app.window.title`; keep panic out of catalog | none | None |
| APP-061 | command JSON/button IDs throughout | e.g. `get_entries`, `clear_queue`, `abort`, `bash`, `get_state`, `set_session_name`, `steer`, `followUp`, `extension-*`, `workspace-*` | protocol token/internal-only | Keep exact; never catalog | command/id fields | runtime protocol tests partially cover pending commands |

## `src/domain.rs`

| ID | Source | Current text / pattern | Ownership | Future `MessageId` or keep reason | Dynamic parameters | Test |
|---|---|---|---|---|---|---|
| DOM-001 | `RuntimeState::label` L71-L81 | `idle`, `starting`, `ready`, `running`, `waiting`, `retrying`, `compacting`, `stopping`, `crashed` | application-owned | `runtime.state.*` | enum variant | None; add exhaustive enum test |
| DOM-002 | `SessionSummary::display_name` L98-L99 | session `name`, fallback `Untitled session` | mixed | Preserve user/Pi session name verbatim; catalog only fallback as `session.untitled` | optional name | None; add named + unnamed test |
| DOM-003 | `SessionCatalog::archive` L161 | `session not found` | application-owned error | `error.session.not_found` | none | `archive_guard_and_restore_follow_runtime_state` checks only `is_err` |
| DOM-004 | `SessionCatalog::archive` L163 | `wait for the session to settle or abort it before archiving` | application-owned | reuse `session.archive.wait_for_settle` | none | same test checks only `is_err` |
| DOM-005 | `ConversationState::expire_extension_request` L321-L323 | `Extension request {id} expired before a response was sent` | application-owned | `extension.request.expired_diagnostic` | protocol request `id` | timeout test does not assert text |
| DOM-006 | `ConversationState::apply` L479-L482 | `Automatic retry` | application-owned | `activity.automatic_retry` | none | compaction/retry tests cover state only |
| DOM-007 | `ConversationState::apply` L505 | `Context compaction` | application-owned | `activity.context_compaction` | none | `compaction_end_distinguishes_retry_abort_and_success` covers state only |
| DOM-008 | `ConversationState::apply` L545 | `Extension {level}: {message}` | application-owned shell + external fields | `extension.notification.diagnostic` | `level`, `message` | None |
| DOM-009 | `ConversationState::apply` L586 | `Direct bash command` | application-owned | `activity.direct_bash` | none | None |
| DOM-010 | internal activity/session identifiers | `tool`, `retry`, `compaction`, `bash`, `direct-bash`, provisional `minipi-*` | protocol token/internal-only | Keep exact; identity and reducer keys | IDs | reducer tests cover several IDs |
| DOM-011 | `#[cfg(test)]` L604-L885 | fixture names/text such as `Hello`, `done`, `working`, `draft`, `Continue?`, `queued` | test-only | Keep; not catalog input | fixture-specific | owning test functions |

## `src/persistence.rs`

All `anyhow` contexts can surface through APP-005 or the recovery banner; localize the application-owned context while preserving the chained OS/serde detail verbatim.

| ID | Source | Current text / pattern | Ownership | Future `MessageId` or keep reason | Dynamic parameters | Test |
|---|---|---|---|---|---|---|
| PER-001 | `UiMetadataStore::load` L155 | `failed to read GUI metadata` | application-owned error context | `error.metadata.read` | chained error | recovery test only checks warning exists |
| PER-002 | `UiMetadataStore::load` L158 | `GUI metadata {path} is invalid` | application-owned error context | `error.metadata.invalid` | `path`, chained serde error | recovery test only checks warning exists |
| PER-003 | `UiMetadataStore::load` L160 | `unsupported GUI metadata version {version}` | application-owned error | `error.metadata.unsupported_version` | `version` | legacy v1 test covers successful compatibility, not this error |
| PER-004 | `UiMetadataStore::load_or_recover` L179-L182 | `GUI metadata was reset after a read error: {error}. The original file is at {backup}` | application-owned shell + external detail | `error.metadata.recovered` | `error`, `backup` | corrupt metadata test checks only `Some` |
| PER-005 | `UiMetadataStore::save` L190 | `failed to create GUI metadata directory` | application-owned error context | `error.metadata.create_directory` | chained OS error | None |
| PER-006 | `UiMetadataStore::save` L193 | `failed to encode GUI metadata` | application-owned error context | `error.metadata.encode` | chained serde error | None |
| PER-007 | `UiMetadataStore::save` L195 | `failed to create temporary GUI metadata` | application-owned error context | `error.metadata.create_temporary` | chained OS error | None |
| PER-008 | `UiMetadataStore::save` L197 | `failed to write temporary GUI metadata` | application-owned error context | `error.metadata.write_temporary` | chained OS error | None |
| PER-009 | `UiMetadataStore::save` L199 | `failed to flush temporary GUI metadata` | application-owned error context | `error.metadata.flush_temporary` | chained OS error | None |
| PER-010 | `UiMetadataStore::save` L200 | `failed to replace GUI metadata` | application-owned error context | `error.metadata.replace` | chained OS error | None |
| PER-011 | paths/env/serde names L126-L145, L210-L215 | `MINIPI_UI_DATA_DIR`, `LOCALAPPDATA`, `APPDATA`, `HOME`, `XDG_DATA_HOME`, `ui-metadata.json`, `camelCase` | protocol token/internal-only | Keep exact | none | metadata round-trip tests |
| PER-012 | `#[cfg(test)]` L224-L283 | `/workspace`, `metadata.json`, invalid JSON and serialized fixture keys | test-only | Keep exact | fixture-specific | owning persistence tests |

## `src/workspace.rs`

| ID | Source | Current text / pattern | Ownership | Future `MessageId` or keep reason | Dynamic parameters | Test |
|---|---|---|---|---|---|---|
| WSP-001 | `WorkspaceService::new` L69 | `workspace {path} is unavailable` | application-owned error context | `error.workspace.unavailable_with_path` | `path`, chained OS error | None |
| WSP-002 | `WorkspaceService::new` L71 | `workspace root is not a directory` | application-owned error | `error.workspace.not_directory` | none | None |
| WSP-003 | `WorkspaceService::preview` L146 | `the selected path is not a regular file` | application-owned cause | `workspace.preview.not_regular_file` | none | None |
| WSP-004 | `WorkspaceError::Unreadable(String)` and I/O mapping | OS error text later shown as `{reason}` | external verbatim | Preserve exact inside APP-055 shell | `reason` | preview/escape tests cover classifications |
| WSP-005 | `#[cfg(test)]` L223-L286 | file names/content such as `text.txt`, `hello`, `secret.txt` | test-only | Keep exact | fixture-specific | owning workspace tests |

## `src/pi/protocol.rs`

| ID | Source | Current text / pattern | Ownership | Future `MessageId` or keep reason | Dynamic parameters | Test |
|---|---|---|---|---|---|---|
| PRO-001 | `MessageRole::label` L186-L193 | `System`, `You`, `Pi`, `Tool result`, `Bash`, `Branch summary`, `Compaction summary` | application-owned (`Pi` is product name) | `message.role.system/user/assistant/tool_result/bash/branch_summary/compaction_summary` | role | None; add exhaustive role-label test |
| PRO-002 | `MessageRole::label`; `normalize_message` L491-L499 | custom role name and unknown role name | external verbatim | Preserve exact; never use as `MessageId` | `customType` or raw `role` | `unknown_event_and_content_are_preserved` covers unknown role storage |
| PRO-003 | `NormalizedMessage::plain_text` L247-L258 | text verbatim; `Thinking: {text}`; `Tool: {name}`; `[image]`; `[unknown content]`; newline join | mixed, currently unused | Preserve text/name; catalog `message.plain.thinking/tool/image/unknown_content` before any UI/export/a11y use | `text`, `name` | No test and no current call sites; add unit test before adoption |
| PRO-004 | `JsonlDecoder::push` L319 | `record is not valid UTF-8` | application-owned diagnostic | `diagnostic.rpc.invalid_utf8` | none | malformed/Unicode decoder tests do not assert this exact text |
| PRO-005 | `decode_event` L383-L393; `decode_delta` L469; `normalize_block` L527 | `unknown tool` fallback | application-owned fallback | `tool.unknown` | none | None |
| PRO-006 | `decode_event` L421 | `Extension error` fallback | application-owned fallback | `error.extension.generic` | none | None |
| PRO-007 | unknown event/content payloads, `DecodedRecord::Unknown`, `ContentBlock::Unknown` | raw JSON retained and pretty-printed | external verbatim | Preserve structure/content; localize only APP-049/050 wrappers | raw payload | `unknown_event_and_content_are_preserved` |
| PRO-008 | `normalize_extension_event` L539-L544 | extension methods `select`, `confirm`, `input`, `editor` | protocol token | Keep exact; map to APP-041 display keys | method | input-fields preservation test |
| PRO-009 | `ExtensionRequest` L549-L556 | `id` | protocol token | Keep exact; used for response correlation, not translated | request ID | input-fields preservation test |
| PRO-010 | same | `title`, `message`, `options`, `placeholder`, `prefill` values | external verbatim | Preserve exact; extension owns language/content | extension values | input-fields test covers placeholder/prefill; no title/message/options assertion |
| PRO-011 | same | `timeout` milliseconds | protocol token | Keep numeric; format locally with APP-042 | `timeout_ms` | input-fields preservation test |
| PRO-012 | L562-L565 | `notify`: `message`, `notifyType` (default token `info`) | method/level: protocol token; message: external verbatim | Keep exact; localize wrapper only | level, message | fire-and-forget methods test checks routing only |
| PRO-013 | L567-L570 | `setStatus`: `statusKey`, `statusText` | key: protocol token; text: external verbatim | Preserve exact; extension owns rendered label/text | key, text | fire-and-forget + domain update tests |
| PRO-014 | L572-L585 | `setWidget`: `widgetKey`, `widgetLines`, `widgetPlacement` | key/placement: protocol token; lines: external verbatim | Preserve exact | key, lines, placement | fire-and-forget methods test checks routing only |
| PRO-015 | L587-L589 | `setTitle`: `title` | method: protocol token; title: external verbatim | Preserve exact | title | fire-and-forget methods test checks routing only |
| PRO-016 | L591-L593 | `set_editor_text`: `text` | method: protocol token; text: external verbatim | Preserve exact | text | fire-and-forget + domain update tests |
| PRO-017 | event kinds, role/block kinds, JSON field names L335-L597 | e.g. `agent_start`, `message_update`, `toolCall`, `branchSummary`, `stopReason` | protocol token | Keep exact; serialization contract | wire fields | protocol decoder tests cover representative values |
| PRO-018 | `#[cfg(test)]` L623-L813 | raw JSON, event names, `hello`, `cancelled`, `type here`, `existing text`, assertion message | test-only | Keep exact protocol fixtures | fixture-specific | owning protocol tests |

## `src/pi/runtime.rs`

These errors can reach `mark_runtime_error` or the timeline. Localize application contexts; preserve process/OS/session identifiers and raw stderr.

| ID | Source | Current text / pattern | Ownership | Future `MessageId` or keep reason | Dynamic parameters | Test |
|---|---|---|---|---|---|---|
| RUN-001 | `RuntimeSupervisor::start` L102-L105 | `failed to start Pi RPC from {path}` | application-owned error context | `error.rpc.start` | `path`, chained OS error | None |
| RUN-002 | `start` L111/L115/L119 | `Pi RPC stdin/stdout/stderr was not available` | application-owned error context | `error.rpc.pipe_unavailable`; pass technical pipe token verbatim | `pipe` | None |
| RUN-003 | writer thread L134-L136 | `failed to write Pi RPC command: {error}` | application-owned shell + external detail | `error.rpc.write_command` | `error` | None |
| RUN-004 | stdout thread L160 | `Pi RPC record exceeded the 16 MiB limit` | application-owned | `error.rpc.record_too_large` | fixed limit or numeric bytes | oversized decoder test covers framing only |
| RUN-005 | stdout thread L179-L181 | `failed to read Pi RPC stdout: {error}` | application-owned shell + external detail | `error.rpc.read_stdout` | `error` | None |
| RUN-006 | stderr reader L195 | `failed to read Pi RPC stderr: {error}` | application-owned shell + external detail | `error.rpc.read_stderr` | `error` | None |
| RUN-007 | stderr reader L191-L201 | ordinary Pi stderr lines | external verbatim | Preserve exact; displayed through APP-019 | line | None |
| RUN-008 | `send` L242 | `Pi RPC command must be a JSON object` | application-owned developer/runtime error | `error.rpc.command_not_object` if still user-visible; otherwise log only | none | None |
| RUN-009 | `send` L254; `extension_response` L285 | `session {session_id} has no running Pi process` | application-owned | `error.rpc.no_process` | `session_id` | pending-command test covers scoping only |
| RUN-010 | `send` L256; `extension_response` L293 | `Pi RPC process for session {session_id} is not accepting commands` | application-owned | `error.rpc.not_accepting_commands` | `session_id` | None |
| RUN-011 | command flags/types/IDs L88-L99, L233-L247, L269-L293 | `--mode`, `rpc`, `--session-dir`, `--session`, `--session-id`, `gui-*`, `prompt`, `streamingBehavior`, `extension_ui_response` | protocol token | Keep exact | command data | runtime tests cover prompt/pending IDs |
| RUN-012 | `#[cfg(test)]` L342-L393 | session IDs `a`/`b`, `hello`, `prompt` | test-only | Keep exact | fixture-specific | owning runtime tests |

## `src/pi/session_index.rs`

| ID | Source | Current text / pattern | Ownership | Future `MessageId` or keep reason | Dynamic parameters | Test |
|---|---|---|---|---|---|---|
| IDX-001 | `discover_sessions` L27 | `workspace {path} is unavailable` | application-owned error context | reuse `error.workspace.unavailable_with_path` | `path`, chained OS error | None |
| IDX-002 | `discover_sessions` L31 | `failed to read Pi session directory` | application-owned error context | `error.sessions.read_directory` | chained OS error | None |
| IDX-003 | `read_session_summary` L50 | `failed to read Pi session {path}` | application-owned error context | `error.sessions.read_file` | `path`, chained OS error | None |
| IDX-004 | session paths/extensions/header fields L13-L20, L37, L59-L79 | `.pi/agent/sessions`, `jsonl`, `session`, `session_info`, `id`, `cwd`, `name` | protocol token/internal-only | Keep exact; storage contract | none | None |

## `src/theme.rs`

| ID | Source | Current text / pattern | Ownership | Future `MessageId` or keep reason | Dynamic parameters | Test |
|---|---|---|---|---|---|---|
| THM-001 | `AppearancePreference::label` L26-L31 | `System`, `Light`, `Dark` | application-owned | `appearance.mode.system/light/dark` | enum variant | `preference_resolves_against_system_without_mutating_it` tests behavior only |
| THM-002 | `PRESET_PALETTES` L99-L155 | `Teal`, `Cyan`, `Blue`, `Indigo`, `Violet`, `Rose`, `Amber`, `Green` | application-owned display labels | `theme.preset.*` | preset | preset tests cover seeds/pairs, not labels |
| THM-003 | `light_theme_name`/`dark_theme_name` L73-L79 | `MiniPi Material {preset} Light/Dark` | protocol token / registry identity | Keep stable for registry and persisted lookup; expose separate localized label in UI | preset | complete-theme test checks generated pairs |
| THM-004 | `theme_set_value` L335 | `MiniPi Material 3`; author `MiniPi` | protocol token/product metadata | Keep stable | none | parsed theme tests |
| THM-005 | serialization `expect` strings L285-L306 | theme serialization/registration panic messages | internal-only | Keep out of catalog | theme name | theme tests prevent most failures |
| THM-006 | color/theme JSON keys and hex values L338-L523 | `colors`, `primary.background`, hex values, etc. | protocol token/internal-only | Keep exact | none | theme completeness/contrast tests |
| THM-007 | `#[cfg(test)]` L536-L693 | assertion templates such as `{preset} must have a theme pair` | test-only | Keep exact | test values | owning theme tests |

## `src/main.rs`, `src/lib.rs`, `src/pi/mod.rs`

| ID | Source | Current text / pattern | Ownership | Future `MessageId` or keep reason | Dynamic parameters | Test |
|---|---|---|---|---|---|---|
| ENT-001 | `src/main.rs::main` | no string literals and no window-title assignment | application-owned missing title | Set title via `app.window.title` at window creation; do not infer locale text from crate/package name | none | None |
| ENT-002 | `src/lib.rs` L1; `src/pi/mod.rs` | recursion limit and module names only | internal-only | No catalog entries | none | compile coverage |

The deduplicated catalog-family and keep-verbatim checklists are in
`string-inventory-summary.md` so both research files remain below Trellis's
per-file context injection limit.

## Migration statistics and verification

This 132-row base inventory is extended by the 34 rows in
`string-inventory-addendum.md`. Together they describe the source hashes in
`source-snapshot.md`. Re-scan before implementation when any hash changes.

| Module | Inventory rows | Application-owned/mixed rows | Verbatim/token/internal/test rows | Existing tests directly assert localized text |
|---|---:|---:|---:|---:|
| `app.rs` | 61 | 54 | 7 | 0 |
| `domain.rs` | 11 | 9 | 2 | 0 |
| `persistence.rs` | 12 | 10 | 2 | 0 |
| `workspace.rs` | 5 | 3 | 2 | 0 |
| `pi/protocol.rs` | 18 | 5 | 13 | 0 |
| `pi/runtime.rs` | 12 | 9 | 3 | 0 |
| `pi/session_index.rs` | 4 | 3 | 1 | 0 |
| `theme.rs` | 7 | 2 | 5 | 0 |
| entry/module files | 2 | 1 | 1 | 0 |
| **Total** | **132** | **96** | **36** | **0** |

Implementation verification:

- [ ] Every application-owned row resolves from a typed/static `MessageId`; no runtime string is used as a catalog key.
- [ ] Plural-sensitive rows APP-031, APP-040, and APP-042 use locale plural/number formatting rather than English suffix concatenation.
- [ ] Error chains retain external details but localize each application context exactly once.
- [ ] Protocol, persistence, command, theme-registry, and control identifiers remain byte-for-byte stable.
- [ ] Unknown/custom payload tests prove lossless preservation after localization is introduced.
- [ ] Add exhaustive tests for runtime, conversation, activity, message-role, appearance, and theme-preset mappings.
- [ ] Add UI/catalog tests for placeholders, tooltips, aria labels, default/fallback titles, and all empty/error states.
- [ ] Set and test an explicit localized window title; current `WindowOptions::default()` leaves it unspecified.
