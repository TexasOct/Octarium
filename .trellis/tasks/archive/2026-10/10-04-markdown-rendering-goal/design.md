# Markdown rendering design

## Acceptance source binding, 2026-10-08

The [file-opening amendment](research/acceptance-reconciliation-2026-10-08/file-opening-amendment.md) is implemented and [independently accepted](research/acceptance-reconciliation-2026-10-08/p3-final-review.md). Local dialogs and explicit read/edit/write paths carry an optional typed `FileOpenHost`. The synchronous callback uses its supplied Window and weak AppView; the host verifies workspace/session/panel/surface ownership and calls the retained Files editor route. Existing asynchronous subscriptions keep their window update boundary. `FilesPanelOpened` distinguishes explicit open from passive restore so explicit saved-slot targets select/focus while restoration retains the saved active tab. Location suffixes identify the file; cursor positioning is not implemented. Standalone rendering without a file host preserves existing fallback behavior.

The [reconciliation plan](research/acceptance-reconciliation-2026-10-08/plan.md) assigned the three user-named acceptance gaps to independent read-only workers in the existing worktrees. Originals and gates passed for the integrated predecessor. The independent reviewer identified a reference-label AST-boundary P2. The [follow-up](research/acceptance-reconciliation-2026-10-08/p2-followup.md) confines repair to the shared scanner and two existing test modules; the older worktree candidates remain preserved.

Definitions remain in one typed document store with canonical first-definition precedence. Reference and mixed literal blocks share it. Retained cumulative document updates, public TextView state replacement, source mapping and selection leases retain their existing boundaries. The scanner now bounds emitted references with their AST positions, skips opaque spans and refuses missing outer references around existing links. Rejection advances inside the label so it can still discover a valid inner reference. Six controls verify ordinary and mixed HTML blocks through drawing, activation and exact Source/Plain Copy. No projection, renderer or dependency replacement is part of this repair.

The complete delivery combines nine checkpoint Markdown baselines with nine verified pre-feature UI snapshots and two absent-file baselines, as recorded in `p4-repair/scope-map-v4.json`. This preserves unrelated dirty UI hunks. The worker's complete patch already reconstructs all20 accepted files; the parent formal export repeats reconstruction in a temporary directory. The accepted full-owned digest is `0cffcf41c5e5c3bdc9e4a8177deaba5669e6f2a15207a4e8ee5f1275379e9844`. This composition does not reconstruct missing historical original or migration baselines.

The v2 review demonstrated an unclosed outer candidate aborting the scan before an emitted inner reference. The [candidate-local repair](research/acceptance-reconciliation-2026-10-08/p3-followup.md) precomputes opaque-aware and raw bracket pairs once per inline span, processes escapes in order, limits raw label reads to1000 characters and advances within rejected/unclosed candidates. Real ordinary/mixed controls include second-label failures and128 nested unfinished prefixes. Shared definitions, opaque spans, emitted bounds, maintained rendering, source maps and selection leases remain intact.

## Historical design sections, 2026-10-06

The adapter uses retained registry Base0.7.0 TextView and the list/code/literal adapters. The handwritten-parser, Base0.6.4 and local-port descriptions below record earlier design/migration states. The registry-only decision remains authoritative; do not restore a local fork or edit downloaded sources. See the [historical REWORK review](research/acceptance-review-2026-10-06.md) for the then-unresolved reference/literal contracts, missing export provenance and the Rust production-window method. Goal IDs and native plans below remain historical.

## Current registry-only dependency decision

The user explicitly requested removal of the local Base patch and crate. This supersedes the historical migration's porting instructions below. Use the registry package under the current version constraints; preserve the application adapter and tests. Reference-link and literal-HTML differences remain recorded regressions, not authorization to restore the patch or edit the downloaded package.

The latest instruction `固定0.7.0` settles the version choice at published registry Kit/Base0.7.0 and the current GPUI0.3.7 boundary. Keep Cargo.toml and Cargo.lock unchanged. The [decision record](research/registry-version-decision-2026-10-07.md) retains REWORK for the reference/append/literal failures. Further application work must fit the reviewed public interfaces and preserve source, selection and streaming contracts; dependency migration is outside this scope.

## Ownership and existing failures

The live `markdown.rs` matches the original-directory baseline. Its handwritten parser supports only flat headings/lists and simple backticks. Rendering prints inline backticks, turns ordered markers into bullets, leaves ordinary prose unselectable and reuses selection/list IDs. `rows.rs` routes conversational text into this renderer. `information/sections.rs` enables it only for block-like syntax, leaving inline-only Markdown literal.

## Component boundary

Use the installed GPUI Kit 0.6.4 Base `TextView` Markdown component, whose maintained Markdown parser and rich inline flow already support the needed structures, selection and link callbacks. Verify its actual locked source and rendered behavior before relying on it. Adapt local M3 colors, typography, spacing, code and table styling through `TextViewStyle`. Use one retained, row-scoped rich-text identity per prose block. Keep the existing list/presentation/provenance owners intact.

Own `markdown.rs`, its helper/test modules and narrowly necessary prose routing in `rows.rs` and `information/sections.rs`. Preserve `presentation.rs`, its tests and shared transcript tests owned by the empty-Thinking task. Add a dedicated rendered test module. Dependencies change only if component verification proves them necessary.

## Content and interaction

The original normalized source remains authoritative. Rich selection uses the component's source mapping where appropriate and preserves code bytes. Existing plain selection handles excluded content. Links render labels and preserve targets; allow only verified safe web/mail navigation. Local targets use existing contained navigation if available, otherwise a visible explicit copy-target fallback. Unsafe schemes never invoke OS navigation. Raw HTML, images, Mermaid and math require a readable nonexecuting fallback if stock behavior would lose content or trigger unwanted work.

Bound wrapping and table/code overflow using verified Base layout APIs. Test wide and narrow geometry rather than assuming `min_w_0` prevents overflow. Rendering the same cumulative source through streaming and history uses the same adapter and produces the same rich document.

## Compatibility and recovery

Re-read shared files before narrow patches. Compare deliverable changes to the captured baseline, while retaining concurrent edits. Recover only task-owned hunks; never restore index/HEAD copies. Native verification launches a separate fixture using temporary stores and does not control the user's app. No schema, reducer, protocol, workspace, theme-global or process lifecycle changes.

## GPUI 0.7.0 migration

Use exact Kit 0.7.0 in dependency/dev declarations and port the published Base 0.7.0 package into the existing local patch. Retain parser-context persistence, append references and global definition collection. New inline HTML grouping must defer to a registered inline plugin when it claims a tag; preserve ordinary grouping when no plugin claims it. Keep list and source-Copy adapters.

Replace removed heading-size builders with `with_heading` returning `StyleRefinement`. Remove manual dialog layers from shell, rendered tests and native fixture; retain the current `Root::new` window construction and init-before-window order. The Root now hosts overlays automatically. Changes outside these API points require a demonstrated migration failure.

The dispatcher-retained migration baseline predates dependency edits and includes the existing Markdown implementation. It is separate from the original Markdown baseline. Old0.6.4 results are historical; final acceptance requires new original-directory checks. Both previous owned gate runner PIDs (10265,16959) were verified absent before dependency changes. The old check agent completed read-only with no code defect, but requested final evidence; a new0.7 review is required.
