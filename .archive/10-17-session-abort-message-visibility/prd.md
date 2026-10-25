# Main session stalls with repeated abort errors and cancel-dependent message visibility

## Goal

Track the reported main-session stall and messages becoming visible only after Cancel. Preserve evidence for the observed repeated abort errors and define the recovery and visibility requirements. This delivery is bug registration and diagnosis only; implementation remains unstarted.

## Requirements

- A failed or cancelled parent attempt must leave its failure visible and allow a subsequent user attempt to proceed once actual runtime settlement permits it.
- Sending during an active attempt must provide visible, accurate acknowledgement: queued, consumed, refused, or returned to the draft. Users must not need Cancel to discover whether their input was retained.
- Keep parent generation, queued prompt ownership, child lifetime, and supervisor requests distinct. A running child must not make an unavailable parent appear healthy.
- Preserve exact message text/images, original request identity, and once-only delivery. Never replay an accepted prompt automatically to mask an unknown outcome.
- Diagnose the saved error signature separately from the operator-reported visibility problem until their common cause is established.

## Acceptance Criteria

- [x] Register an open P1 bug with an exact affected session identity and bounded evidence.
- [x] Record the completed tool batch, four empty abort-error entries, and three subsequent user/error pairs with append timestamps.
- [x] Provide an executable read-only trace verifier; label it as evidence verification, not a runtime reproduction or regression test.
- [x] Record source paths, competing explanations, missing observations, and the follow-up reproduction plan.
- [ ] Reproduce the complete user symptom with actual prompt/queue/runtime/UI observations, including Cancel.
- [ ] A settled cancelled/failed attempt does not cause fresh attempts to inherit cancellation; healthy retries can progress.
- [ ] Queued input is visible before Cancel and, on consumption or restoration, appears exactly once with its original text/images.
- [ ] Empty failures remain directly visible in live and reopened history; runtime controls follow actual settlement.
- [ ] Parent recovery does not stop/restart a running child, lose supervisor requests, or apply a foreign/stale generation's events.

## Notes

- Classification: P1, bug, open; root cause unconfirmed.
- See `research/diagnosis.md` and `research/trace-evidence.json`.
- No production edits, live prompts, Stop/Cancel, process signals, provider requests, or session JSONL writes are authorized by this triage delivery.
- Do not count the unrelated B5 test-compilation failures as the cause of this running session's failure. Current source inspection also does not identify the already-running binary's exact build.
