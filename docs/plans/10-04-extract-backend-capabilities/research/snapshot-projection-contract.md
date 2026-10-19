# Snapshot projection contract

This bounded prerequisite observes existing retained authority before production
typed-controller migration. It changes no execution, selection or receipt policy.

## Source and API shape

The public DTOs live in crates/minipi-api/src/snapshots.rs. Production literals
are session_snapshot and settings_snapshot in backend.rs. Query::Session calls
the worker constructor; publish_session calls the same free constructor and updates
both hub state and SessionChanged at EventHub::publish. Query::Settings calls
settings_snapshot. Bootstrap retains published sessions at the existing hub barrier.

SessionResource::summary returns &SessionSummary. OpeningState retains per-session
RetainedOpening { incarnation: u64, source_revision: u64, history_loading: bool,
history_error: Option<BackendError>, ... }. The projection exposes only those four
facts, with optional absence when no opening is retained. Incarnation is the actual
owner's replacement identity; catalog/discovery/request tokens remain private.
No ready/failed token or ClosePhase-derived release authority is introduced.

SessionSettings retains operation: Option<SettingsOperation>, local_explicit: bool,
catalog_loading/catalog_loaded: bool and catalog_error: Option<String>.
SettingsOperation has stage: Loading/Setting/Synchronizing, state_done/levels_done/
history_done: bool and backend-owned deadline: Instant. The API SettingsProgress
copies stage and completion flags only. Existing pending/failure/context/lease and
nonzero runtime generation semantics remain intact; observation renews no deadline.

Pi SelectionSnapshot.model is Option<AvailableModel>. AvailableModel carries
provider/id/name: String, reasoning: bool and private arbitrary metadata. Existing
UI panel/settings.rs uses settings.displayed() for model name and reasoning, and
SessionSettings::displayed prefers runtime confirmation then local selection.
API Selection keeps model: Option<ModelChoice>, thinking: Option<ThinkingChoice>,
and adds selected_model: Option<SelectedModel>. SelectedModel contains identity:
ModelChoice, name: String, reasoning: bool. Local/confirmed metadata comes directly
from its selected snapshot even when absent from models. Recorded identity remains
separate with selected_model=None. No catalog match/default or levels are invented.
The arbitrary metadata map and client presentation remain excluded from this lease.

ConversationSnapshot already includes pending extension requests/deadlines/status/
widgets; retain that projection. Preparation captures and release progress remain
the accepted close authority. Preserve original unavailable History cursor errors.

## Publication and controls

Pass retained opening projection to the common session constructor for query and
publication. Publish catalog admission immediately and mark every changed opening
transition for final pump publication. Preserve the existing ordering barrier,
service epoch and cursor. Observation only copies retained values; it starts no Pi,
offline read, setter, prompt or retry and consumes no original completion.

Add controls through Backend commands/queries/subscriptions and existing queued
workers/fake runtime: retained summaries/history titles, independent held reads,
catalog error/retry, operation stages/partial flags, selected metadata absent from
catalog, explicit choices, preparation/cancellation/stale outcome/reopen identity,
query/event/bootstrap/resync equality and no observation replay. Preserve all99
backend/71 sessions/16 API original bodies and assertions. Any missing source seam
requires supervisor review before expanding the named lease.

Verification uses serial Cargo --locked --offline -j1, test-threads=1, target
/tmp/mpi-check/target and stable temporary roots. Record complete logs/exits and
actual source/mode/index/cached patch inventories outside the checkout. Original
full UI521/18, workspace fmt1 and native/installed-SDK/provider limits remain open.
