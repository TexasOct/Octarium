# String inventory addendum

This addendum covers current theme controls and Pi activity/history modules
that landed after the 132-row base inventory was produced. The union of this
file and `string-inventory.md` is the authoritative 166-row inventory for the
hashes in `source-snapshot.md`.

## `src/app.rs` additions

| ID | Source | Current text / pattern | Ownership | Future logical `MessageId` or keep reason | Dynamic parameters | Test |
|---|---|---|---|---|---|---|
| APP-062 | `persist_and_apply_appearance` | `Could not save appearance preference: {error}` | application-owned shell + external detail | `error.appearance.save` | `error` | Add persistence-failure UI state test |
| APP-063 | `render_appearance_panel` mode buttons | `AppearancePreference::label()` | application-owned | `appearance.mode.system/light/dark`; see THM-001 | mode | Add exhaustive mapping and control-label test |
| APP-064 | `render_appearance_panel` preset swatches | `{preset} theme preset` accessibility label and preset tooltip | application-owned | `theme.preset.aria` plus `theme.preset.*` | preset | Add accessibility and tooltip catalog test |
| APP-065 | `render_session_sidebar` appearance button | `Appearance` accessibility label and tooltip | application-owned | `appearance.menu.label`, `appearance.menu.tooltip` | none | Add accessibility and tooltip catalog test |
| APP-066 | `AppView::render` recovery banner | `Metadata recovered` heading | application-owned | `metadata.recovered.heading` | none | Add recovery-banner catalog test |
| APP-067 | `AppView::render` background notice | `Input needed` heading | application-owned | `extension.background.input_needed_heading` | none | Add background-notice catalog test |
| APP-068 | `render_session_status` archived branch | `archived` badge | application-owned | `session.state.archived` | none | Add archived-status mapping test |
| APP-069 | `render_conversation` empty state | `Messages, tool activity, and extension requests appear here.` | application-owned | `conversation.empty.description` | none | Add empty-state catalog test |
| APP-070 | `render_conversation` activity section | `Activity` heading | application-owned | `activity.heading` | none | Add section-heading catalog test |
| APP-071 | `render_conversation` empty activity state | `No active tools or queued messages.` | application-owned | `activity.empty` | none | Add empty-activity catalog test |
| APP-072 | `render_conversation` queue summary | `{steer_count} steer, {follow_up_count} follow-up` | application-owned | `queue.mode_counts`; use complete Fluent message with both numeric arguments | `steer_count`, `follow_up_count` | Add zero/one/many combinations in both locales |
| APP-073 | `render_conversation` pane eyebrow | `CONVERSATION` | application-owned | `conversation.eyebrow` | none | Add pane-heading catalog test |
| APP-074 | `render_conversation` widget section | `Extension widgets` | application-owned | `extension.widgets.heading` | none | Add section-heading catalog test |
| APP-075 | `render_conversation` composer section | `Queue mode` | application-owned | `queue.mode.heading` | none | Add running-composer catalog test |
| APP-076 | `render_timeline_item` diagnostic card | `Diagnostic` | application-owned | `timeline.diagnostic.heading` | none | Add diagnostic-card catalog test |
| APP-077 | `AppView::new` session-root default | `.pi-sessions` | internal filesystem default | Keep exact; not visible application copy | none | Existing startup/session discovery coverage |
| APP-078 | `load_directory` background error conversion | `{error:?}` | external diagnostic detail | Preserve exact inside the localized `error.workspace.read` shell | `error` | Add wrapper test with verbatim detail |

## `src/domain.rs` additions

| ID | Source | Current text / pattern | Ownership | Future logical `MessageId` or keep reason | Dynamic parameters | Test |
|---|---|---|---|---|---|---|
| DOM-012 | `UnknownTimelineItem::live` | `Unknown Pi event: {event_type}` / `Unknown Pi event` | application-owned shell + protocol token | `timeline.unknown_event_with_type`, `timeline.unknown_event` | verbatim `event_type` | Add known/absent type mapping test |
| DOM-013 | `ActivityKind::label` | `Tool`, `Background task`, `Subagent`, `Retry`, `Compaction`, `Bash` | application-owned | `activity.kind.*` | kind | Add exhaustive enum mapping test |
| DOM-014 | `UnknownTimelineItem::history` | `Unknown Pi entry: {entry_type}` / `Unknown Pi entry` | application-owned shell + protocol token | `timeline.unknown_entry_with_type`, `timeline.unknown_entry` | verbatim `entry_type` | Add known/absent type mapping test |

## `src/pi/activity.rs`

| ID | Source | Current text / pattern | Ownership | Future logical `MessageId` or keep reason | Dynamic parameters | Test |
|---|---|---|---|---|---|---|
| ACT-001 | `DetachedActivityKind::label` | `Background task`, `Subagent` | application-owned | reuse `activity.kind.background_task/subagent` | kind | Add exhaustive mapping test |
| ACT-002 | `DetachedActivityKind::key_prefix`, `DetachedActivitySnapshot::key` | `background-task`, `subagent`, `{prefix}:{external_id}` | internal/projection identity | Keep byte-for-byte stable | prefix, external ID | Existing stable-key tests |
| ACT-003 | `parse_background_task` fallback | `Background task` when extension fields are absent | application-owned fallback | `activity.background_task.default_label` | none | Add missing-label fallback test |
| ACT-004 | `parse_subagent_launch`, `parse_subagent_notification` fallback | `Subagent` when description is absent | application-owned fallback | `activity.subagent.default_label` | none | Add missing-description fallback test |
| ACT-005 | activity label selection | extension `name`, `description`, `command`, `displayName`, `subagentType` | external verbatim | Preserve selected value exactly; never use as catalog key | extension field | Extend precedence/preservation tests |
| ACT-006 | status decoding | `running`, `completed`, `failed`, `killed`, `queued`, `steered`, `aborted`, `stopped`, `interrupted`, `error`, `background` | protocol token | Keep exact; map to semantic states whose UI labels are localized | status | Existing state tests plus exhaustive token fixture |
| ACT-007 | snapshot details | external ID, output path, error, details JSON, tool-call ID | external/protocol data | Preserve exact; localize only surrounding application chrome | snapshot fields | Existing stable-key tests; add verbatim field assertions |
| ACT-008 | `adapt_custom_message` | `background-task-notification`, `subagent-notification` | protocol token | Keep exact for routing | custom type | Existing adapter tests |
| ACT-009 | module tests | task names, commands, paths, descriptions, result previews | test-only external fixtures | Keep exact | fixture values | Owning tests |

## `src/pi/session_entry.rs`

| ID | Source | Current text / pattern | Ownership | Future logical `MessageId` or keep reason | Dynamic parameters | Test |
|---|---|---|---|---|---|---|
| SEN-001 | `decode_session_entry` dispatch and JSON fields | entry types such as `message`, `model_change`, `custom_message`, `session_info`, and all field names | protocol token | Keep byte-for-byte stable | entry type/field | Existing realistic batch test |
| SEN-002 | normalized history content | messages, summaries, session names, labels, provider/model IDs, thinking levels, and custom types | external verbatim | Preserve exact; localize only renderer-owned labels around projected values | entry values | Extend verbatim preservation assertions |
| SEN-003 | `EntryMeta.raw`, `SessionEntryKind::Unknown` | raw entry and unknown `entry_type` | external/protocol fallback | Preserve losslessly for future rendering and diagnostics | raw JSON/type | Existing future-entry test |
| SEN-004 | `with_role` synthetic roles | `custom`, `branchSummary`, `compactionSummary` | protocol token | Keep exact because `normalize_message` consumes protocol role names | role | Existing realistic batch test |
| SEN-005 | module tests | history IDs, timestamps, content, provider/model, labels, custom types | test-only external fixtures | Keep exact | fixture values | Owning tests |

## Addendum totals

| Classification | Rows |
| --- | ---: |
| Application-owned or mixed | 21 |
| External, protocol, internal, or test-only | 13 |
| Total | 34 |
