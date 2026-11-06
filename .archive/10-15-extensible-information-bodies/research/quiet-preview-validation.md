# Quiet preview rebuild validation — 2026-10-26

Scope: the user rejected the old preview entry and explicitly requested a **new Quiet preview**, with replaced old files deleted rather than archived. This receipt supersedes the browser portion of [the preceding design delivery](design-delivery-validation.md). Research statistics and native planning remain valid within their original limits. No native Rust, dependency, runtime protocol or session JSONL change was made.

## Rebuilt, not overlaid

`docs/previews/index.html` now loads only `quiet.css`, `quiet-results.css`, `quiet-workspace.js`, `information-bodies.js`, `information-fixtures.js` and the subsequently added `quiet-groups.js`. The title is **Octarium · Quiet 工作区**. The Quiet shell is newly authored; there is no M3 stylesheet override or four-study switch behind the same entry.

Deleted without a new archive or redirect: `workspace-m3-prototype.html`, `workspace-m3.css`, `workspace-m3.js`, `preview-appearance.js`, `stream-m3-assets/`, and the entire `visual-languages-20261025/` comparison directory. A new local `assets/tag-layout.svg` replaces the old screenshot dependency. The standalone neutral result-body implementation/fixtures were retained and wired into the new shell.

Updated DESIGN/style-guide links point to the sole preview README. The historical source-audit link now points to the active Quiet entry rather than a deleted JavaScript file. No active runtime asset references a removed file.

Quiet design invariants: neutral light/dark opaque surfaces, small concentric radii, no blur/gradient/shadow, no identity/avatar/timestamp rows, right-aligned question with left-aligned text, open responses, neutral tabs, inset composer, sidebar navigation and lower-band File/Agent choice. Actual workspace width selects one versus two panes; hidden panes remain reachable.

## Checks run

### Syntax, static and link checks

```sh
node --check docs/previews/quiet-workspace.js
node --check docs/previews/quiet-groups.js
node --check docs/previews/information-bodies.js
node --check docs/previews/information-fixtures.js
git diff --check -- docs/previews DESIGN.md docs/spec/ui/ui-style-system.md docs/plans/10-15-extensible-information-bodies
```

These passed. Preview Markdown/HTML resource links and external documentation links to the preview were checked after deletion. No legacy shell resource dependencies remain.

Active diagnostics were requested for all changed HTML/CSS/JS and SVG paths. The first focused probe confirmed four paths clean and reported only auxiliary style warnings (`[hidden]` important and existing flag-parameter patterns), no errors. The final push-server probe reported no errors but six paths were silent-on-clean/inconclusive and SVG had no configured server. Do not call that a seven-file clean proof; syntax and browser execution are separate evidence.

Bounded read-only static checks found seven issues before final validation. Fixed and regression-tested:

1. Reopening a closed child now reattaches its retained view instead of selecting a missing tab.
2. Tab arrow/Home/End focuses the newly rendered selected control, not a detached old node.
3. Pointer tab selection retains the selected control's focus.
4. Project/workspace/agent redraw restores an appropriate keyed focus target.
5. Narrow-pane choices follow the actual current tab/workspace/new-session names.
6. A width-forced single-pane layout disables the ineffective split command and explains the limitation.
7. Any focused/pointer-active pane control, including the model selector, owns activePane; narrowing does not hide that focused pane.

### Browser main suite — 87 checks PASS

Installed Playwright 1.64.1 / Chromium headless shell 1248 loaded the local HTML; no preview server or Agent was started. Script/results:

- `/tmp/octarium-information-bodies-20261026/check-quiet.cjs`
- `/tmp/octarium-information-bodies-20261026/quiet-checks.json`

Coverage:

- New Quiet entry/no old shell; balanced pane widths; hidden state absent.
- Action chain collapsed by default, factual type/count header without aggregate outcome (Q8); keyboard disclosure.
- Ordered same-operation parts, result-first input disclosure, source/diff/JSON highlighter demonstration.
- Exact text Copy, source/value distinction, JSON large integers/original view, literal HTML not executed, wrap.
- Retained file/tab/workspace draft, model, disclosure, format and scroll state; theme/settings/reading-size changes.
- Bounded long-output viewport, horizontal access, wrap preservation, collapse offset.
- Explicit complete-output dialog, unavailable artifact, Escape/focus, local image position/loading/viewer.
- Receipt location, batch-text fallback, partial JSON and no unsupported response actions.
- File/Agent lower-band inspector, keyboard choice, file opening and child transcript.
- Search target/focus, safe local sending, running queue/stop and other pane draft isolation.
- New/close tab; keyboard split adjustment/Home reset.
- Light/dark × 1920×1080, 1440×900, 1280×800, 1024×768, 768×900, 390×844. No page overflow; double-pane widths >=448px; single-pane switch reaches both views. Window/panel surfaces have no shadows or gradient.
- No page errors or automatic HTTP(S) requests in the suite.

The clipboard is an injected browser test sink, not OS clipboard. File attachments retain names only and do not read/upload data. Search close and resize assertions wait for the actual close/observer state, not fixed sleeps.

### Boundary regression suite — 16 checks PASS

- `/tmp/octarium-information-bodies-20261026/check-quiet-regressions.cjs`
- `/tmp/octarium-information-bodies-20261026/quiet-regressions.json`

Covers tab replacement-node focus, Home/click focus, project/workspace/agent redraw focus, closing/reopening a child with draft intact, truthful disabled narrow split, dynamic narrow labels after workspace/new session, wide recovery, preservation of a focused model-selector pane on narrowing and no browser errors.

### Style matrix — six combinations PASS

- `/tmp/octarium-information-bodies-20261026/check-quiet-style.cjs`
- `/tmp/octarium-information-bodies-20261026/quiet-style.json`

Light/dark UI × follow/light/dark illustrative syntax:

- Sampled syntax text against code surfaces minimum **4.98:1**.
- Body text minimum **13.74:1**; sampled muted text minimum **5.68:1** against pane.
- Repeated result labels align at the same coordinate (0 measured difference).
- Desktop question width <=74%, 10px radius.

This is scoped text/geometry evidence, not whole-page accessibility certification. The first style assertion incorrectly parsed hex tokens as RGB; the test parser was corrected, with no product color change needed.

Screenshots inspected: `quiet-{light,dark}-{1920,1440,1280,1024,768,390}.png` and `quiet-detail-{light,dark}.png`, all under the same `/tmp` directory. Browser scripts/logs/screenshots remain outside the repository under preview policy. Old preview checks are not counted as new Quiet acceptance.

## Follow-up: preserve current group style, enlarge expanded reading

The user requested the group design remain consistent with current implementation, allowing a larger expanded window for readability. Bounded current-source inspection verified the existing frame: quiet full-width header, 36px height, 20px slot/16px chevron, 12px tool text and separate factual count; no aggregate outcome. The native body's single inset surface and child hairlines remain the reference.

The preview header was aligned to those existing dimensions (it had used 32px/14px/10px). Its group label elides with full accessible text and expand/collapse context. No native summary algorithm, count, grouping, default disclosure or outcome policy was changed. The authored fixture is static, not evidence of native active/latest/code-specific summary behavior.

Only expanded limits are enlarged: `.chain-body` uses `min(44rem,70dvh)` (616px maximum at the standard base); nested result viewports use `min(36rem,60dvh)` (504px maximum). Standalone result height remains `21rem` (294px). Short content remains natural height, width stays within the reading column, and viewport clamping avoids fixed oversized windows. These are preview review values; native 320px group/240px detail contracts remain unchanged pending implementation approval.

`/tmp/octarium-information-bodies-20261026/check-group-reading.cjs` and `group-reading-checks.json`: **73 directed checks passed**, light/dark × 1920×1080, 1280×800, 768×900 and 390×844. Assertions cover existing header geometry/text, keyboard disclosure, larger viewport caps, width containment, nested/outer independent scroll retention, child disclosure retention and unchanged standalone height. Long source and extra children were injected only into the test DOM, not the shipped fixture. The original 87 main and 16 regression checks were rerun successfully. Active changed-path diagnostics reported no errors, with one clean and one inconclusive path; JS syntax and diff whitespace checks passed. Screenshots `group-reading-{light,dark}.png` show the test-only long-content control, not real tool results.

## Follow-up: actual group-wrapped conversation scenes

The user supplied a native screenshot showing a singleton thinking group, prose-separated groups and a mixed tool/thinking group. The previous browser only hand-wrapped the first three items, leaving later tools outside; that was not representative and is now removed.

`quiet-groups.js` now projects authored neutral canonical rows before rendering. User/assistant prose, work-duration/live-work/placeholder rows form boundaries; every consecutive information run, including one row, becomes a group. Hidden rows and explicit source-range gaps split groups. A partial failure retains its prose then adds an error information row; visibility/source-range survive that decomposition. Future unknown information stays inspectable inside grouping. Tool schema/name interpretation is not added: fixtures provide neutral action/state facts explicitly.

Summary matches current `groups/summary.rs` and `information.rs` facts: descending action frequency, stable native tie order, maximum three types, “等操作” for >=3 types, separate “X 个操作” count. Last-active action and latest-child detail follow current native behavior (including its distinction between active child and last child); execution-code rows have the existing code-preview special case. Code parts inside a tool result do not trigger that row-level special case. No group success/failure aggregation or duration is invented.

Group body rows now match the leading-status layout: outcome stays visible on hover; Thinking uses its semantic icon and original preview without a fabricated completion state. Tool label/target/preview are monospace and elided; no observed timing fixture means no elapsed lane. The preview deliberately does not copy screenshot seconds. All groups and individual tool details start collapsed; opening the group first exposes a compact child list. Direct informational messages/receipts retain their appropriate bodies inside the common wrapper. Hairlines span peer rows within one inset surface.

Shipped scenes: singleton Thinking → prose → two Reads → prose → nine-item mixed group (Edit, Thinking, two Reads, execution log, delegated report, receipt, context record, task entry) → concluding prose. Right pane: two context records → prose → six information rows including diagnostics/log/batch/partial/unknown/request → preserved failure prose → singleton message-error group. Counts derive from children, never result parts.

`/tmp/octarium-information-bodies-20261026/check-automatic-groups.cjs` and `automatic-group-checks.json`: **28 checks passed**, including singleton/later groups, prose/hidden/range boundaries, unknown fallback, multi-content counts, stable summary ranking, active/code cases, hidden failure non-disclosure, actual DOM parent membership, no nested group inside payloads, state glyph on hover, no fake timers, larger nested reading caps and independent scroll retention. `automatic-group-{light,dark}.png` show the shipped compact mixed-group body with child details closed.

The 87 main, 16 regression, 73 group-reading checks and six style combinations were adapted to the new automatically generated group identity and rerun successfully. Changed-path LSP reported no errors (two confirmed clean, three silent-on-clean inconclusive at that probe). No native source or 320px/240px contract changed. The enlarged browser reading limits remain as approved above.

## Deliberate limits

Everything is local fictional data. New project/workspace/send/queue/stop controls simulate browser state, not native filesystem or runtime capabilities. No real child steer/reply/approval controls were added. Native Q8 reducer/state is untouched; the authored browser chain demonstrates its visible rule only.

The small token highlighter and hand-authored report blocks are design demonstrations, not a production syntax registry, generic Markdown parser, Pi decoder or future-Agent implementation. Bounded height remains a review value. Live replay, async cancellation, native selection/clipboard, IME, native layout/pixel scaling, OS accessibility, full zoom and performance require separate acceptance. No Cargo/provider/native window tests were run for this browser-only rebuild.
