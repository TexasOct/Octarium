# Core Native Continuation 01 — 2026-10-18

## Decision and Native State

Pending request `bcd56f60-5595-4a6a-87aa-dcdbfb28882f` was answered first.
Writer `dd6f4a48-88e9-44c6-a3b4-b5d6ca0858ef` has ended, with observed runner
exit 0 and native disposition `resumable`. Its orchestration status is failed
because checked acceptance rejected `no-staged-files`; the enclosing workflow
`09ea4b3e-dd23-4858-8c6f-29344035b2f4` also failed. These are separate from a
product result: no implementation or Cargo baseline work happened.

The child's capacity claim was unsupported. Runtime metadata records context
limit 272,000 and window/peak 11,923 tokens, with no provider/context error. The
child corrected its claim: `# Juice: 2` described response reasoning/generation
budget, not measured remaining context capacity. Continue bounded work across
tool turns; do not stop merely because a whole task exceeds one response budget.

## Retention and Verified Reads

Predecessor workflow/child artifacts, session and original BLOCKED report are
copied under the existing recovery packet's `continuation-01/` directory.
The copied 48,929-byte session matches its original exactly. `retention.json`
records 28 copied artifacts with hashes, full modes and permission bits.
Original failure/report/runner receipts remain unchanged.

Actual retained tool-result bytes equal the current complete bodies of:

- child `implement.jsonl`, `prd.md`, `design.md`, `implement.md`;
- child `research/execution-contract.md`.

There was no truncation. These reads may be reused on retained continuation.
All other required reads, original assertion mapping, baseline commands,
implementation and gates remain outstanding.

## Preservation and Supplemental Inputs

The raw Git index and staged binary patch match the original captured baseline.
Core/Workspace/Cargo inputs remain unchanged. Four parent/child planning files
changed through the main session's recorded approval updates.

Eleven other baseline paths changed or disappeared outside the core grant:
five Files/Settings source files and six old Files editor sources. Current bytes
or explicit absence are retained separately in `supplemental-source.json` and
`supplemental-source/`; do not restore them or attribute them to this writer.
The later pi-lens notice confirms automatic formatting of Settings `view.rs`.
The earlier child assertion about a surface.rs formatting notice was unsupported;
the current content difference does not establish its author or cause.

The first verification script parsed Python `0o...` full modes with the wrong
JavaScript radix conversion, falsely reporting widespread mode drift. That
output was discarded. Correct normalization reports no mode changes; the
separate content/removal comparison above is authoritative.

## Runtime Acceptance Correction

Installed native documentation explicitly supports
`acceptance: { level: "checked", preserveStagedIndex: true }`, including retained
resumes. The host captures and compares the repository-wide index tree; it does
not stage, unstage or restore files. Apply this supported option to continuation
and subsequent C1 writers. Preserve original task tests, scope and source gates;
do not disable acceptance or claim the existing index is empty. Raw index cache
bytes and semantic staged-tree preservation remain distinct evidence.

Resume the exact retained writer under the same Agent/model/tools/source lease,
using a new stable workflow key and distinct output binding. Consumer and
integration stages remain dependent on an actual complete core handoff. No new
user scope decision or execution-mode switch is required.

## Observed Continuation Receipt

Native `resume` accepted the exact retained child with the documented
`checked + preserveStagedIndex` option and produced run
`df212792-f221-4b3d-bff5-46eeee4916b6`. One-shot inspection confirms it is running
in the same cwd, with `trellis-implement`, `openai/gpt-6.1-sol` and the original
retained session path. Its distinct output binding is
`research/core-delivery-continuation-01.md`. A successful resume is not completed
product work or a final acceptance result.

The original workflow remains failed; its consumer/integration/check stages did
not run. On this continuation's native completion, the main controller must
consume the actual result and current source gates before dispatching the next
already-authorized component. Do not reread completed unchanged artifact bodies
solely because the outer workflow changed.
