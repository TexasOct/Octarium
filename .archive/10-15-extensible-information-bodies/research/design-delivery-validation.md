# Design delivery validation — 2026-10-26

Browser portion superseded: the user subsequently requested a full Quiet rebuild and deletion of the old preview. See [Quiet rebuild validation](quiet-preview-validation.md) for the active entry, deleted files and new browser checks. Research validation below retains its original scope; removed browser file names are historical receipts, not current runnable targets.

Scope: approved documents, research artifacts and the **existing browser workspace** only. Native implementation AC1–AC9 remain open. No product Rust, dependency, session JSONL, runtime authority or persistent native preference was changed for this task. Existing unrelated dirty-tree work was preserved; no commit/staging was performed.

## Delivered

- [Decision record](2026-10-26-decisions.md): Q1–Q23, Q8 withdrawal, neutral Agent-independent facts, source/memory/formatting contracts, scope and acceptance.
- Updated PRD/design/implementation plan and current contract-reading routes. Original October 15 audit/receipt remain historical.
- [Recent statistics](recent-session-statistics.md), immutable-prefix manifest, aggregate JSON and replay/test scripts without raw conversation/argument/image copies.
- [Current source seams](current-source-seams.md): actual direct-highlight gap, metadata suppression, source/value guarantees and recent notice-name coverage limits.
- Unified preview changes in `docs/previews/`: authored result units, result-first legacy/new completed tools, original/format views, illustrative syntax/diff colors, wrap, bounded ordered output, source-value inspection, diagnostic details, image order, explicit artifacts and task-result location.

## Research validation — PASS within available local corpus

Commands from repository root:

```sh
PYTHONDONTWRITEBYTECODE=1 python3 .archive/10-15-extensible-information-bodies/research/statistics-20261026/test_analyze.py
PYTHONDONTWRITEBYTECODE=1 python3 .archive/10-15-extensible-information-bodies/research/statistics-20261026/analyze.py analyze
```

Six tests passed, including independent raw-prefix count reconciliation and all 104 included SHA-256 checks. Recomputed `statistics.json`, `deduplication.json` and `supplementary-structures.json` matched retained values structurally. A deliberately incorrect manifest hash was also rejected under optimized `python3 -O`, proving the integrity gate is not disabled with asserts. Frozen inputs are not overwritten; the recorded replay used `IB_STATS_OUTPUT=/tmp/octarium-information-bodies-recompute`. Default output is now a securely created private temporary directory; the CLI prints its location. Missing private inputs must fail the full replay, not be silently replaced. This does not certify producer schemas or a main-session distribution.

## Syntax, documents and static findings

- `node --check` passed for `preview-appearance.js`, `workspace-m3.js`, `information-bodies.js`, `information-fixtures.js`.
- `git diff --check -- docs/plans/10-15-extensible-information-bodies docs/previews` passed after removing an extra EOF blank line.
- Local Markdown links in changed design documents resolved; current RPC contract route is `docs/spec/architecture/pi-rpc-gui-contract.md`.
- Bounded read-only consistency review found and corrected an obsolete “settings-only highlighting” statement and an inconsistent diff hunk header. Browser test now verifies the authored hunk counts: old 5/new 6. No independent native review is claimed.
- Changed-path active LSP probes reported no errors. The final seven-path probe confirmed six clean and one inconclusive (silent-on-clean server), so this is **not** a seven-file clean assertion. Earlier focused probes confirmed the new JS/HTML/CSS paths without primary findings. Existing workspace JS nested-ternary/flag warnings and CSS hidden/reduced-motion `!important` warnings remain outside this feature's behavioral changes. The initial retained research scripts produced style/modernization findings; these were fixed rather than dismissed. `uvx ruff check --select E,F,I,UP,C4,B,S --target-version py311` and `uvx ruff format --check` passed for both scripts, alongside the Python execution/replay controls. The prefix integrity gate uses an explicit exception, not an assert that optimized Python could disable.

## Browser — PASS, 44 main checks + 22 state/style assertions

Used installed Playwright **1.64.1** and local Chromium headless shell **1248**, loading the local HTML via `file://`; no dependencies installed and no server left running.

Following the preview's policy, test scripts/logs/screenshots remain outside the repository:

- `/tmp/octarium-information-bodies-20261026/check-preview.cjs`
- `/tmp/octarium-information-bodies-20261026/check-review-states.cjs`
- `/tmp/octarium-information-bodies-20261026/browser-checks.json`
- `/tmp/octarium-information-bodies-20261026/review-state-checks.json`
- `/tmp/octarium-information-bodies-20261026/results-{light,dark}-{1920,1280,1024}.png`
- `/tmp/octarium-information-bodies-20261026/review-dark.png`

These are local receipts, not durable external-host guarantees. The assertions and covered behaviors are retained here; a future environment must rerun equivalent checks with its own browser installation rather than rely on a surviving `/tmp` path.

### Main behavior checks

- Local initialization, no page errors, hidden sample absent, no implicit external network requests and no fictitious supervisor response actions.
- Completed old tools reuse result-first body. One operation contains its ordered multi-part result; result precedes collapsed complete input.
- Diff addition/deletion colors; exact text Copy including tab and trailing newline.
- Keyboard Enter opens tool disclosure. JSON syntax colors; large integer `9007199254740993`, exponent/decimal lexemes, duplicate keys and invalid-input fallback retained. Literal HTML in JSON remains text, not executed.
- Original/format switches and Copy retain exact source; source-Value inspection says “复制 JSON 值” and does not claim an original JSONL envelope.
- Long result is bounded; code lines are horizontally accessible by default; wrap leaves text unchanged; collapse/reopen retains result scroll.
- Explicit full-output dialog, Escape dismissal/focus restoration, unavailable artifact state.
- Text/image/text order; existing image dialog opens/closes and returns focus.
- Authored verified receipt locates its authored result; report headings/lists/code and exact original view.
- Batch headings do not fabricate child operations; incomplete JSON remains readable/plain.
- Both modes at 1920×1080, 1280×800 and 1024×768: no page horizontal overflow or mounted result wider than its parent. Smaller-than-desktop layout remains outside this matrix.
- Reduced-motion disables tool animation. No automatic resource loading occurred across the test.

Clipboard used an **injected browser test sink**. This proves the text sent to Copy, not OS clipboard permission or desktop integration. An initial assertion raced the asynchronous dialog close event; the test was fixed to wait for detached/hidden state and rerun successfully, rather than adding a sleep or changing product behavior.

### State/style controls

Both UI themes × GitHub/Ocean illustrative syntax selections (four combinations):

- Existing long-result scroll/open state survives syntax and UI-language settings changes.
- All sampled syntax-span foregrounds against their code surface reached at least **6.53:1** contrast. This is scoped syntax-text evidence, not whole-interface accessibility certification. Addition/deletion colors follow the selected syntax surface even when UI mode and syntax choice differ.
- Repeated result labels align on one leading coordinate (zero measured difference in the sampled body).
- Authored diff hunk count matches its lines.

Review screenshots were inspected for open prose, local technical surfaces, result controls and narrow-panel containment. These do not prove native alignment/scaling/compositor pixels.

## Explicitly unverified / deferred

No Cargo/GPUI/provider/native-window tests were run because this stage changes only documents/browser design. Browser code uses a small illustrative tokenizer and hand-authored report blocks; it is not the production accepted syntax registry, a Markdown parser or a source-protocol adapter. Review height `21rem` is provisional.

No claim is made for native source adaptation, actual non-Pi support, current installed extension schema coverage, live/replayed streaming, cancelable async highlighting, memory reduction, large-document performance, system clipboard, OS accessibility, font/IME acceptance or new command routes. Current action-chain behavior (Q8) is unchanged in native code; this browser has no equivalent canonical chain reducer, so it is not its acceptance control. Unknown visibility/correspondence remains deliberately conservative.
