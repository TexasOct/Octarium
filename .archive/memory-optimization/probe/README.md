# Synthetic snapshot allocation probe

This standalone Rust executable supports [P1 attribution](../plan.md), not product acceptance.
It uses the current public Domain and API types. The publisher now mirrors
shared `Arc<SessionSnapshot>` delivery and Domain copy-on-write payloads; the
historical baseline remains in `../baseline-w1.md` and must not be relabeled as
a measurement of this candidate. It does not start Octarium, Pi,
GPUI windows, a model request, a terminal or a filesystem history reader.

## Run

Run inside this directory, with its own Cargo.lock and target directory:

```sh
cargo build --release --locked --offline
cargo fmt --package octarium-memory-probe -- --check
cargo clippy --all-targets --locked --offline -- -D warnings

./target/release/octarium-memory-probe immediate 1
./target/release/octarium-memory-probe backlog 1
./target/release/octarium-memory-probe immediate 4
./target/release/octarium-memory-probe backlog 4
```

The executable emits one JSON record on stdout and exits nonzero on a failed
control. Preserve stdout, stderr, command, exit status and executable identity.
Repeat each scenario at least three times, varying order. Do not run another
writer against the same target. Root-workspace checks do not include this nested
`[workspace]`; validate it explicitly. Formatting is package-scoped so that it
does not inspect or rewrite unrelated application dependencies.

## Frozen W1 input

`w1-history-v1` contains 2,000 synthetic history messages, each with 256 bytes of
ASCII text, or 512,000 normalized text bytes. Each message has its own raw JSON;
its history metadata retains another raw entry. The public reducer loads a full
`HistoryBatch`. Nothing is read from the user's session store.

Expected fixture hash:

```text
3b086a8594c175303e0f25f7e44924fe295025edd7d1ec366acee028f2b14a4d
```

The hash length-prefixes normalized text and serialized raw message/entry values
in timeline order. Current locked serde_json defaults use sorted map keys, with
no `preserve_order`. It is an identity for this fixture's content, not every
field of a SessionSnapshot. Revision, clock, pointer and Debug output are not
part of it. If the fixture or feature graph changes, assign a new version and
baseline; do not combine results under this hash.

All delivery scenarios publish 256 updates with **unchanged history content**:

| Mode | Listeners | Queue drain interval |
| --- | --- | --- |
| immediate | 1 or 4 | after every update |
| backlog | 1 or 4 | after every 8 updates |

Capacity is 256, but the backlog experiment intentionally retains at most eight
updates per listener, not 256 complete histories. This caps diagnostic pressure
while testing scaling. The synthetic snapshot's revision is advanced with the
cursor only for the probe's ordering check; production transcript revisions and
EventCursor revisions are independent. This probe does not validate those
production lifecycle semantics or actual UI scheduling.

## Measured boundaries

1. Eight `ConversationSnapshot::from(&state)` samples isolate the first projection.
2. Eight `SessionSnapshot::clone()` samples isolate a complete DTO copy.
3. Delivery uses the real public EventHub and subscriptions. The loop mirrors,
   but does not execute, the private Backend publisher's ownership chain:
   first projection → one immutable Arc → hub/event/per-listener Arc clones.
4. Bootstrap allocation is counted separately; bootstrap snapshots are dropped
   immediately, before ordinary updates. It does not simulate retained UI copies.
5. `max_live_increase_over_ready_bytes` samples **after** publishing and dropping
   the local snapshot, **before** draining. It is a queue-boundary high-water
   mark, not the true instantaneous peak during projection/fan-out.
6. `updates_accounting` covers first projection, publication, local drop, queue
   delivery and assertions. `publish_only_*` excludes first projection and local
   snapshot drop. Neither is complete production publish-to-adoption latency.

The custom allocator wraps `System` only in this process. It counts successful
Rust allocation requests using Layout sizes. Realloc counts a logical free plus
allocation; failed realloc changes nothing. It does not count native allocations
that bypass Rust's global allocator, allocator usable-size rounding, metadata,
stack, graphics resources, RSS, footprint or CPU usage. The atomics perturb
allocation-heavy timings, so these timing fields are diagnostic, not latency
acceptance or native FPS measurements.

Before measurement, the probe checks exact 1,024-byte allocation, growth to 2,048
bytes and full release. Projection/clone samples must return to the original live
bytes/blocks after drop. The delivery lifecycle keeps probe Vec capacities alive
while checking hub/subscription release; after queue drain, small retained queue
capacities may remain until those owners are dropped.

Other controls check sticky overflow/rebootstrap, contiguous cursors, event
revision/row count and initial/final timeline/history equality. They do not
validate every event field, editor intentions, settings/opening transitions,
late completions, actual Backend admission or GPUI adoption. Those require the
existing application tests and candidate-specific behavior controls.

## Evidence and limitations

See [the first baseline](../baseline-w1.md) for measurements, source/build identity,
current test failures and next decisions. The probe has a separate dependency
resolution, not the exact full application's feature graph; its lock is retained
with its source for repeatability. This checkpoint has not created a Git commit. This is a structural attribution baseline,
not a claim about current user-process savings. A/B experiments must freeze this
graph or deliberately establish a fresh common graph for both variants.
