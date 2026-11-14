# octarium-sync

Poison-tolerant lock access. `PoisonExt::lock_or_recover` and
`RwLockExt::read_or_recover` / `write_or_recover` take the guard back after the
previous holder panicked instead of panicking again.

## Contract

- A `std::sync::Mutex` only fails after a panic while it was held. The value is
  still owned by the lock, so recovering is always possible.
- The workspace policy is recover, not abort: a panic in one call must not
  cascade into every later access to the same state. Terminal bookkeeping,
  daemon tables, session queues and host bindings all revalidate on the next
  mutation, so a stale guard is safe to hand out.
- `lock().expect(..)` is therefore reserved for errors a caller can act on, not
  for poison. Grep for `lock_or_recover` to find the policy in one place.

The crate has no dependencies and no state of its own: it is a `std` extension
only, so every layer may depend on it without inverting the crate graph.
