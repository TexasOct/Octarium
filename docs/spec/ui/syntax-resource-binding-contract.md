# Syntax resources and retained Files binding

[UI contracts](README.md) · [Spec index](../README.md)

## Current NSH boundary and interpretation

The user clarified file presentation on 2026-11-12: syntax highlighting belongs
to normal source reading/editing, not an optional rich-text or Code Preview.
Only documents with a distinct rendered result, currently Markdown, offer a
Source/Preview switch. See the adopted
[file-presentation contract](file-presentation-contract.md).

Current ownership is [ui-syntax](../../../crates/ui-syntax/README.md)
(`SyntaxService`, `SyntaxBinding`, accepted resource registry, worker parsing and
NSH highlighter), [ui-files](../../../crates/ui-files/README.md) (canonical
buffers and source surface) and [ui-settings](../../../crates/ui-settings/README.md)
(preferences and resource controls), composed by the
[NSH App](../../../apps/octarium-client/src/nsh/README.md).
The service/highlighter exists, but registration alone does not highlight the
current plain multiline input. Per-document bindings, accepted theme use on the
normal source surface and Settings resource actions remain tracked as
[UI-FIL-02/06 and UI-SET-04](../../plans/11-06-nsh-ui-migration/ui-development-backlog.md#files).

The following numbered sections retain the **historical GPUI adapter and test
record**. `SyntaxResources`, `EditorSyntax`, Kit `EditorState`, AppView/Root,
reply-gate APIs and the named old fixtures are not current NSH APIs or runnable
acceptance instructions. The parser/version assertions there describe that
checkpoint; consult current manifests and the lockfile for dependencies.
Do not recreate removed adapters or mutate installed packages to satisfy them.

Their framework-independent requirements remain binding: exact source/language,
edit revision, incarnation and accepted grammar fences; worker-owned parsing;
failed-resource retention; theme-only repaint without text replacement;
canonical persisted IDs and shared-writer/durability rules. NSH acceptance must
exercise those properties through current Files/Settings surfaces, including
unknown-language fallback, stale replies, source identity, search/selection/undo,
IME and real native focus. Historical passes do not certify this replacement.
Current check entrypoints are the owner READMEs; headless controls are narrower
than native task acceptance.

## 1. Scope / Trigger

Apply when changing runtime `.sublime-syntax` / `.tmTheme` resources, Files
highlighters, Source highlighting settings or persisted language/theme choices.
At the historical checkpoint below, UI owned Syntect 5.3.0 parsing and GPUI 0.7.0 adapters. Domain owns neutral IDs;
backend owns canonical admission and the activated shared preference writer.
See [client persistence](../workspace/client-preference-persistence-contract.md) and
[file admission](../architecture/pi-rpc-gui-contract.md). The recorded adapter
boundaries do not certify current NSH delivery or all task L1–L5 requirements.

## 2. Signatures

The crate-private UI boundary is `ResourceRegistry::bundled() ->
Result<ResourceRegistry, String>`, `SyntaxResources::new(registry, directory,
window, cx)`, `SyntaxResources::{import(path, window, cx), reload(window, cx)}`
and `ResourceChanged(ResourceStatus)`. `EditorSyntax::new(registry, owner,
language_id, appearance)` provides `factory()`, `set_language(id, editor, cx)`,
`refresh(appearance, editor, window, cx)` and `close()`.

Test-only `FileEditorResource::hold_syntax_reply(exact_source) -> ReplyGate`
forwards to the retained adapter. `ReplyGate::{job, ready, posted, resolved,
release, deliver_reply}` observes one matched real job and controls its reply.
`syntax_alive()` witnesses actual buffer retirement independently of
`syntax_running()` or a workspace-selection change.

Test-only `ResourceRegistry::accepted_resource_identity() -> Vec<usize>` reads
the accepted syntax allocation followed by theme allocations in catalog order.
Compare alongside both revisions and complete language/theme catalogs. These
addresses are observations, never persisted IDs or production API. The snapshot
wrapper may change to publish diagnostics while its accepted child resources
remain exactly the same.

Neutral `SyntaxThemePreferences { light: Option<String>, dark: Option<String> }`
uses `SyntaxThemePatch::{Light, Dark}(Option<String>)`. `FileLanguageOverrides`
maps canonical `WorkspaceFileId` to opaque language IDs. Backend exposes
`ClientPreferenceStore::{load_syntax_themes, load_file_languages,
apply_syntax_theme_patch, file_language_patch, apply_file_language_patch}` and
`ClientPreferenceCoordinator::{schedule_syntax_theme, schedule_file_language}`.
`file_language_patch` takes the addressed `WorkspaceId`, scoped
`WorkspaceService`, path and `Option<String>` and returns a validated
`FileLanguagePatch`; scheduling returns an admitted revision, not durability.

## 3. Contracts

Build bundled resources and complete reload candidates off render. Validate
grammar dependencies before adoption. Syntax/theme revisions are independent;
failed candidates retain the accepted registry and expose diagnostics. The
resource service serializes imports/reloads and scans its global directory once
per second. Production composition uses the metadata directory's
`syntax-resources` child, independently of workspace roots.

Configure each admitted canonical buffer before installing its first text.
Initially install the explicit highlighter ID and then the factory. Subsequent
manual selection, appearance change and resource adoption update the retained
adapter inside the same editor entity with the supplied Window. Do not call a
text setter to recolor. Hidden/inactive buffers remain configured; close the
binding at actual canonical resource release. Completion adoption requires the
same owner/incarnation, edit revision and syntax revision. Ranges are UTF-8 byte
offsets aligned to the exact rope source.

At first Files editor construction, use the existing Kit
`EditorState::new(window, cx).searchable(true).default_value(text)`. The locked
Kit defaults searchable to false, which makes Cmd-F/Ctrl-F bubble to ancestors.
Enable its existing search panel/shortcut without changing the reused-editor
text installation branch. Theme/syntax refresh must not rebuild the editor,
replace text or assign search/selection/scroll state.

Deterministic workspace-switch tests may hold one successful parser result on
the parser OS thread after parsing releases shared locks and before the existing
reply send. The test gate matches canonical owner, incarnation, newer edit
revision, exact UTF-8 source and syntax generation; unmatched startup jobs pass
without consuming it. Only the fixture owns the release sender. Drop/disconnect
unblocks the parser; UI, close and workspace switching never wait on the gate.
All gate fields and APIs are `cfg(test)`; production guards/awaits are unchanged.

Pinned test `BackgroundExecutor::tick` drives a shared scheduler. A held reply
must therefore use the gated-job-only nonblocking mailbox Future rather than
polling a queued blocking `recv`. Its actual `try_recv` result and registered
Waker are forwarded by `deliver_reply` on the fixture scheduler thread, with the
mailbox mutex released before wake. No timer, self-wake or fabricated successful
result is permitted. Weak future ownership plus cancellation cleanup releases
receiver/waiter without a reference cycle. Ordinary jobs retain their existing
await strategy; actual channel disconnection retains its original error.

`None` language means Automatic; `text.plain` explicitly selects Plain Text.
`None` light/dark theme means the corresponding built-in default. Unknown valid
resource IDs survive persistence; missing themes use a built-in fallback with a
diagnostic. IDs are nonempty, at most 4096 bytes and contain no control characters.
Manual overrides resolve aliases through `WorkspaceService::file_id` and remain
per workspace. The worker revalidates workspace/project/root/canonical identity.

Hydrate through validated background store reads for the actual adopted
document/generation/workspace. Reject stale adoption; overlay explicit pending
intent. Invalid bytes do not authorize default hydration. Theme, language,
ordinary preference, ordering and snapshot patches share the existing writer
and preserve each other's fields. Failed scheduling/writes retain pending intent
and display localized failure. Close uses the existing shared deadline and
rejects unvalidated outstanding file-language intent.

## 4. Validation & Error Matrix

| Condition | Required result |
| --- | --- |
| Unknown automatic language | Editable Plain Text; original admission limits |
| Missing dependency or malformed syntax/theme | Visible diagnostics; old accepted registry remains usable |
| Corrected resource on disk | Explicit reload or automatic scan can recover |
| Removed selected theme | Preserve ID, usable default and visible fallback diagnostic |
| Stale parse after edit/close/replacement | No publication into current buffer |
| Matched successful test parse held before reply | Actual workspace switch/release and incoming file parsing remain live |
| Gate release after outgoing retirement | Actual reply resolves; closed owner rejects adoption; incoming cache/styles/text remain unchanged |
| Gate control Drop, await cancellation or channel disconnect | Unblock parser, clean receiver/waiter, original disconnect error; no invented parsed result |
| Alias, escape, directory, stale root/project | Canonical validation; reject invalid patch before write |
| Corrupt or foreign-generation preference document | Preserve bytes and pending choices; refuse hydration/write |
| Appearance or resource refresh | Same entity/text/undo/cursor/selection/focus/scroll ownership |

## 5. Good/Base/Bad Cases

Good: import an unknown grammar through the painted settings control, update its
rule and palette on disk, and observe the same mounted editor refresh. Base:
unknown files stay editable with Automatic; light/dark default independently.
Bad: regenerate editor text to force token repaint or persist an unvalidated UI
path as a language override.

Good: observe ready/notposted for the exact edited job, switch through AppView,
witness removed resource and `syntax_alive == false`, paint the new owner, then
release the reply and verify foreground rejection settles. Bad: assert only that
workspace selection changed or that a parser was running when the switch began.

## 6. Tests Required

Use stock Root, production AppView/FilePanel and actual settings/manual-language
actions. Assert first-language grammar/scopes/color distinctions and exact source
bytes for Rust, JS/TS/JSX/TSX, Python, Go, JSON, TOML, YAML, Markdown, Shell and
Mermaid. Exercise unknown import, rule/palette changes, automatic scan, dependency
and theme failure, old registry preservation and recovery. Read the actual
activated store and cold-start UI for independent theme choices and canonical
workspace overrides. Assert retained editor and real keyboard undo, Unicode
cursor/selection, wheel-created scroll and focus, including inactive/split buffers.
Delayed production completion tests must cover edit, actual close and workspace
switch; adapter-only rejection is narrower evidence.

`workspace_switch_rejects_exact_held_parser_reply_after_real_file_release` drives
actual FilePanel input/paint and AppView workspace switching with two canonical
roots sharing a relative filename. Require real successful-job identity,
ready/notposted/notresolved, outgoing registry removal and binding retirement,
distinct incoming resource/editor and real scope/color output, then actual reply
posted/resolved and foreground running cleared. Compare old cache, new
cache/styles/text and both disk byte sequences after release. Gate helper tests
must prove cancellation ownership cleanup, actual channel disconnection and
unique control Drop after real successful Syntect parsing. These are bounded
virtual controls; they do not complete all L5 or whole-task/native acceptance.

Existing controls are in `ui/settings/syntax/tests.rs`, engine controls in
`ui/syntax/tests.rs` and neutral persistence controls in
`persistence/tests/client_store.rs`. Preserve genuine reds and full workspace
gate exits. Scoped virtual controls establish neither native pixels nor OS picker
interaction. Quiet-frame/session controls are separate open regressions until
their event and render owners are established; startup settlement alone did not
resolve the recorded quiet-frame failure.

`stock_root_files_import_reload_manual_and_appearance_keep_retained_buffers`
must independently reject malformed theme XML and an unresolved syntax include.
For each failure assert painted diagnostics, unchanged accepted child
allocations, both revisions, complete catalogs, both buffers' styles/cache/text
and disk bytes. Correct the exact external file and require diagnostics clear,
the addressed revision advance and the same retained styles/source recover.
Select distinct explicit light/dark IDs through painted controls, read the
actual activated store and hydrate both in a fresh stock Root.

`canonical_alias_language_choices_stay_separate_across_real_workspace_reopening`
opens real filesystem symlinks through normal admission, observes canonical
resource reuse, changes Plain Text/Automatic via the visible menu and rereads
the addressed workspace maps. The same relative canonical filename in the
other workspace must remain independent; switching back must reopen its own
choice and exact bytes. Establish search via Cmd-F, painted Next/case controls,
typed Unicode query and real matches. The kit's plain search-panel div is not a
TestSupport marker; query its registered controls within the viewport.
Next reveals a match without assigning selection; Undo may restore a collapsed
caret. Use ordinary keyboard selection and wheel movement to establish the
state being retained, never assign offsets or SearchSession internals. Require
nonzero moved scroll, UTF-8 selection, unchanged search/text/cursor/focus handle
through appearance and production syntax scans, hidden ownership and the stock
DockArea move/split/merge commands. Check distinct painted input bounds and
retained entities in split slots, then actual redo/undo after refresh. Public
dock command coverage does not establish native mouse drag behavior.

## 7. Wrong vs Correct

```rust
// Wrong: text replacement discards retained editing semantics to recolor.
editor.set_value(source, window, cx);

// Correct: refresh the retained adapter in the existing editor update.
binding.refresh(appearance, editor, window, cx);
```

Wrong: write a complete stale preference document after a theme click. Correct:
schedule the independent theme/file patch through the activated shared writer,
retain pending intent on failure and validate the fresh addressed pair.

Wrong: tick a blocking reply await while the parser gate is held, or release the
gate as soon as workspace selection changes. Correct: use the test-only matched
reply bridge, witness actual outgoing resource release, then forward the actual
posted result and require settled foreground rejection with unchanged caches.
