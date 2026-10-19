# Exact release admission and ownership

This authorized in_progress increment implements ReleaseSession, session-close
prepare/cancel/commit, workspace-release prepare/approve/validate/cancel/commit
and retained progress with the existing API. Backend retains original admitted
completions until exact terminal evidence or typed failure. RuntimeService owns
actual generation correlation, one stop and an absolute deadline. Duplicates
share committed effects while retaining their original RequestIds. Dropping or
cancelling an observer cannot erase effects or retained outcomes.

Preparations include dormant identity/incarnation, source revision, open and
startup ownership. Approval is retained and fully revalidated before every
workspace effect. Invalid preflight preserves cancellable preparation. Successful
preflight makes commit non-cancellable and retains per-resource progress under
the token. Dormant sessions close in that commit. Changed/missing generations
are never released by inference. Partial failure retains failed resources and
reports PartialTeardown. Bounded retention cannot evict in-flight work or failed
outgoing authority. Only successful terminal workspace preparations are eligible
for capacity eviction; new preparations otherwise fail with Busy.

NotRunning without exact evidence, poisoned locks, wrong identity/generation,
silent workers and timeout fail honestly. Natural-exit evidence observed after
committed effects belongs to that captured generation; prior exit invalidates
approval. Late outcomes cannot settle a replacement or renew a failed deadline.

Positive matching Stopped/Forced also needs removal of the runtime reservation.
Pi's stop can report reaping while I/O remains undrained, so a positive result
with a remaining reservation fails UnknownOutcome. This uses existing service
status authority and does not change Pi. Physical teardown may finish after the
absolute deadline; the original timeout remains the retained terminal result.

Actual production pre-repair controls failed with exit101 (0/2), and a later
production preparation-pressure control failed with exit101 (0/1). Full logs,
separate fixture compilation failures, superseded pass1 receipts and final
frozen-input checks remain under /tmp/mpi-check/exact-release-1d880. The separate
independent bounded gate now passed with 175 fresh scoped tests and strict checks;
see [the verified release record](./verified-exact-release-and-next-stop.md).
Both rejected delivery/recovery reports remain failed. Their correction does
not relabel historical executions; the record separates fresh independent
receipts, preserved whitelist failures and scoped proof from writer history.

The exclusive source lease and ordered acceptance plan are in design.md and
implement.md. The supervisor approved only three original backend test chronology
migrations: lifecycle release, session-close commit and workspace-release commit.
Each adds Pending, runs the actual queued stop worker and pumps before unchanged
terminal assertions. Further original-body changes require source-backed review.

StopWork and ClearQueue transfer, typed production UI, full task and remote work
remain open. All prior failures and independent prerequisite receipts retain
their original scope. Current staging is nonempty; noStagedFiles=false.
