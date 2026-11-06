# Current source seams, 2026-10-26

Static, bounded source/test inspection during this design delivery. No Cargo, GPUI, provider or installed-producer acceptance is implied. Line coordinates are navigation hints for this working tree, not a frozen implementation baseline. The [October 15 source audit](source-audit.md) remains historical; re-audit at execution S0.

## Existing foundation and gaps

| Concern | Source/test evidence | Consequence for approved design |
| --- | --- | --- |
| Public memory seam | `crates/domain/src/session/message.rs:119-151`; domain/API manifests; `crates/api/src/snapshots.rs:119-123` | Domain types already cross API without Pi Rust dependencies. Semantic independence still needs work, not a wholesale replacement. |
| Source preservation | message `raw: Value`, `details: Option<Value>`; `crates/domain/src/session/history.rs:12-16`; `crates/pi/src/protocol/rpc.rs:74-83` | Parsed values are not original JSONL bytes. Source strings retain exact Copy independently. Custom/summary normalization may inject role into message.raw while entry meta retains the source entry. |
| Semantic leakage | `crates/domain/src/session/message.rs:107,147,179-193`; `crates/ui-message/src/{content,tool_summary,projection}.rs` | String stop reasons/“Pi” label and UI aliases/envelope/partial decoding remain migration targets. Dependency checks alone are insufficient. |
| Ordered blocks | `crates/pi/src/protocol/decode.rs:30-70`, `content.rs:6-70`; `crates/domain/src/session/projection.rs:30-31`; `crates/ui-message/src/projection.rs:523-754,1016-1118` | Content order and sparse stream identity exist. Multiple result blocks are contents of one Output, not independent operations. |
| Strict input/output pairing | `crates/ui-message/src/projection.rs:1303-1405`; `crates/ui-sessions/src/panel/tests/stream_projection.rs:339-396` | Unique exact nonempty IDs, call-before-result and boundary segment are required. Interleaved calls can reconnect by ID; wrapper decomposition is not thereby proven. |
| Coverage and metadata | `crates/ui-message/src/content.rs:329-551`; `projection.rs:537-552,754-811`; host tests `:1337-1483` | Metadata helper preserves correspondence, but production normally omits distinct secondary details. Unproven content ownership displays full envelope once. Promoting useful details is a deliberate product extension with coverage tests. |
| Copy and source identity | `crates/ui-message/src/information/sections.rs:105-118,230-251`; content JSON pretty serialization `:171-178` | Per-payload text Copy exists. Value fallback is serialized JSON, not original JSON spelling. Preserve section/source mapping while extending parts. |
| Direct payload highlighting | `crates/ui-message/src/content.rs:132-140,264-312`; `crates/ui-text/src/markdown/code.rs:29-40`; `crates/ui-syntax/src/readonly.rs` | Direct Code/Json/IncompleteJson/Terminal remain mostly literal text. Source-read classification does not carry a canonical language parser binding. Reuse Markdown's readonly syntax seam, not a new production tokenizer. |
| Syntax resources | `crates/ui-syntax/src/bundled.rs:15-50`, `resources/syntax/README.md`; `crates/ui-text/src/markdown/code/tests.rs:245-304` | Accepted registry/light-dark themes and fallback exist for Markdown code leaves. Diff grammar fixture presence is not production built-in support. Theme-only updates should reuse scopes. |
| Long results | `crates/ui-message/src/information.rs:891-916`; `crates/ui-text/src/retained_text/viewport.rs:165-188`; index `:60-113` | Existing bounded vertical reading and retained visible painting are useful, but direct technical wrap/横滚 controls and genuinely incremental preparation of large documents are not established. Initial/width-change full shaping remains a performance concern. |
| Live partials | `crates/ui-message/src/projection.rs:1637-1682`; `crates/pi/tests/domain_projection/message_assembly.rs:48-71` | Cumulative replacement exists, but UI still interprets limited `latest.content` shapes. No promise that arbitrary extension details stream equivalently to final/history yet. |
| Images and references | `crates/ui-message/src/content.rs:73-97,150-169`; `information/sections.rs:310-354`; `crates/ui-text/src/markdown/tests.rs:526-579` | Native prepared images and per-document references exist. Cross-content Markdown reference sharing, structured retrieval references and automatic remote image loading are not proven. |

## Recent task/notification boundary

`crates/pi/src/activity.rs:12-69` recognizes the older `background-task-notification` and `subagent-notification` plus structured task launch/results. It does not establish support for recent `subagent-notify`, `subagent-incremental-child-notify`, supervisor/control/steering notices or crew names. The latter fall back according to actual entry type and visibility; namespace alone does not determine hidden or visible behavior (`history/entry.rs:55-60`, `protocol/decode.rs:38-42`, domain `projection.rs:570-573,618-643`).

Old launch/notification identity can update the same activity (`activity.rs:104-150`; domain `projection.rs:699-748`), but this is not a proof of output-body deduplication or new-name coverage. Existing tests `crates/pi/tests/domain_projection/subagent_activities.rs:228-294` cover the older names only. Do not delete a body or create a duplicate run owner based on apparent text similarity.

The real `/octarium-subagents-steer` bridge validates owner identity, observation capability/version and exact target (`crates/pi/src/process/subagents_bridge.ts:239-263`). It is not a supervisor-request response command. Inspected `ui-subagents` steer entry functions were test-gated (`subagents/control.rs:302-368`), so their source presence does not establish a production reply button.

`provider_id` in `crates/domain/src/session/subagents/observation.rs:18-23` is an observer-producer namespace (the Pi adapter currently uses `pi-subagents`), not a general Agent driver identifier. Any future adapter identity design must keep that distinction.

## Evidence limits

The original full worker investigations were retained outside the repository under `/tmp/octarium-information-bodies-20261026/investigation-handoff.task-{1,2}.md`. This document preserves the bounded conclusions, not raw transcripts. Test assertions were read but native suites were not executed. Installed extension payload schemas, real runtime registration, OS clipboard, compositor, performance and future Agent compatibility remain unverified. See [current delivery validation](design-delivery-validation.md) for browser/research checks actually run.
