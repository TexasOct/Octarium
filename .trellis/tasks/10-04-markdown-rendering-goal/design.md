# Markdown rendering design

## Current design and historical sections, 2026-10-06

The live adapter uses retained registry Base0.7.0 TextView and the current list/code/literal adapters. The handwritten-parser, Base0.6.4 and local-port descriptions below record earlier design/migration states, not the present implementation recipe. The registry-only decision remains authoritative; do not restore a local fork or edit downloaded sources. See the [current REWORK review](research/acceptance-review-2026-10-06.md) for three unresolved reference/literal contracts, missing export provenance and the Rust production-window method. Goal IDs and native plans below remain historical.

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
