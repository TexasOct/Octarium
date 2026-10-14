# Repair session composer settings and draft transitions

## Goal

Automatically initialize attached thinking settings and preserve unsent composer text and images across Stop and settlement, including legacy queue restoration.

## Requirements

- R1: A reasoning session automatically obtains current-runtime thinking choices after its first message. Opening the model chooser must not be required to enable thinking changes.
- R2: Thinking changes continue to use the confirmed current model, supported choices and originating session. Preserve the existing ability to adjust thinking during a running turn.
- R3: Stop and natural settlement retain the current unsent composer text and images visibly. Sending that retained input while idle uses ordinary Prompt delivery.
- R4: Existing Prompt, Steer and FollowUp payloads survive reconciliation without silent replacement or repeated submission. Explicit queue-mode selection continues to use independent drafts.
- R5: Empty and nonempty clear_queue replies preserve local unsent edits and images in both typed and legacy controller paths.
- R6: Preserve first-prompt identity, startup selection, delivery ordering, history coalescing, settings correlation and accepted-outcome recovery.

## Acceptance Criteria

- [x] AC1: A controlled reasoning catalog is usable while dormant; first-prompt attachment triggers current-generation settings reads and restores model-bound thinking choices without a popup Refresh.
- [x] AC2: Current state/levels/history confirmation, stale context/generation rejection and thinking mutation work after automatic initialization.
- [x] AC3: Steer and FollowUp unsent text, including whitespace and image-only payloads, remains visible after Stop or settlement and is submitted exactly once as a plain Prompt while idle.
- [x] AC4: A preexisting Prompt and current queue draft are reconciled without silent loss; the consumed source slot does not resurrect the submitted text on the next turn.
- [x] AC5: Empty returned queues retain local drafts; nonempty returned work merges with local edits and preserves image multiplicity.
- [x] AC6: Focused regressions and broader Backend/UI session tests pass. Formatting, compilation and strict Clippy cover the changed packages; unrelated baseline failures are identified with retained evidence.

Independent scoped PASS and exact evidence boundaries are recorded in [final acceptance](./research/acceptance.md). Same-caption settlement and the full typed empty/nonempty plus dirty-editor combinations are shared-primitive/source evidence, not separately executed new painted controls. The accepted code and tests are complete; Trellis retains `in_progress` until its separate archive operation. No commit, push or archive is included in this delivery.

## Background and authorization

The analysis reproduced three failures in `/tmp/minipi-input-diagnosis-rRxzvG/`: missing attached capability reads, visible draft-slot replacement on Stop, and legacy empty-queue overwrite. The user subsequently approved the concrete repair summary with “开始进行调整”. This authorizes this implementation; no additional product decision is pending.

## Scope limits

Do not alter public API/wire formats, dependencies, model defaults, persisted Pi JSONL or unrelated workspace/UI work. No commit, push, release or deployment is included. Runtime fixtures and GPUI virtual windows establish behavior; native desktop/provider acceptance is separately reported.
