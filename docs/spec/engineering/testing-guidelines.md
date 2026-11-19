# Test organization guidelines

[Engineering contracts and guides](README.md) · [Spec index](../README.md)

> Adopted placement contract for tests, test helpers and fixture data.

---

## 1. Status and scope

This guide is the approved target organization for tests. It governs every
newly added test and any test that is relocated for another reason. Existing
layouts remain valid until a dedicated migration changes them: inline
`#[cfg(test)] mod tests { ... }` bodies, `*_tests.rs` files and helper modules
placed beside their consumers stay where they are. This contract records no
migration, no checker and no test count; current source and Cargo manifests
remain the evidence for what exists today.

Use it when adding a test module or package test target, introducing a shared
helper or fixture, or moving tests during an extraction. Runtime, frame-boundary
and behavior-assertion requirements stay in
[Quality Guidelines](quality-guidelines.md); package ownership and validation
commands stay in [Directory Structure](../architecture/directory-structure.md).

## 2. Unit tests live in external child modules

A unit test tree is declared from its owning implementation and lives in a
directory beside it. The implementation file keeps only the declaration.

```rust
// src/controller.rs
#[cfg(test)]
mod tests;
```

```rust
// src/controller/tests.rs — cases and/or behavior-named children.
mod opening;
mod recovery;
mod support;
```

```text
src/controller/tests.rs
src/controller/tests/opening.rs
src/controller/tests/recovery.rs
src/controller/tests/support.rs
```

Crate-root unit tests may use `src/tests.rs` with the same child layout:

```rust
// src/lib.rs
#[cfg(test)]
mod tests;
```

Rules for new and relocated unit tests:

- Declare `#[cfg(test)] mod tests;` instead of appending an inline test body to
  the implementation file. Existing inline modules stay until they are migrated.
- Name test files for the behavior they cover and place them under the owning
  `tests` module: `opening.rs`, `recovery.rs`. Shared helpers for that tree use
  `support.rs` (section 4). Do not add `*_tests.rs`, `test_*.rs` or
  `part1`/`part2` shards.
- A `tests.rs` may contain cases directly, declare behavior-named children, or
  both. Split by coherent responsibility or behavior; line count alone is not a
  reason to split or merge.
- Use ordinary Rust modules, `foo.rs` plus optional `foo/` children. Do not add
  `mod.rs` files and do not mount test code with `include!`; the single named
  exception is in section 7.

## 3. Integration targets test public seams

A package's integration tests live at `tests/<contract>.rs`, one file per
independent target:

```text
tests/retained_sessions.rs
tests/public_registration.rs
```

A large target may own children under `tests/<contract>/`. Cargo collects only
`tests/*.rs` and `tests/*/main.rs`, so those children are not targets; mount each
one explicitly from the entry. An integration crate root resolves a plain
`mod child;` against the `tests/` directory rather than the target directory, so
a child in `tests/<contract>/` needs an explicit path:

```rust
// tests/retained_sessions.rs — crate root of one integration target.
#[path = "retained_sessions/opening.rs"]
mod opening;
#[path = "retained_sessions/recovery.rs"]
mod recovery;
```

An inline module named after the directory (`mod retained_sessions { mod
opening; }`) also resolves `tests/retained_sessions/opening.rs`. Both forms are
normal Rust modules; pick one per entry and keep the file readable.

Rules:

- Integration tests assert through public seams. Do not widen production
  visibility, add forwarding APIs or expose internals only to relocate a test.
- A cross-feature or lifecycle test belongs to the crate that actually composes
  that behavior (the shell or application composition owner). A feature's public
  contract belongs to that feature crate.
- Cargo placement and GPUI runner choice are independent axes. `#[gpui_kit::test]`
  may run a local unit test in a source module as well as a public integration
  test in `tests/`. Using the harness does not move a test out of its owning
  module, and placing a test in `tests/` does not require the harness.

## 4. Helpers live at their reuse scope

| Reuse scope | Location |
| --- | --- |
| One test or one test module | Local to that module |
| One unit-test tree | `src/<owner>/tests/support.rs` (may have children) |
| Several unit-test modules in one crate | `#[cfg(test)] mod test_support;` in `src/test_support.rs` |
| Several integration targets in one crate | `tests/support/*.rs`, mounted explicitly as normal modules |
| Genuine cross-crate fixtures or harnesses | `octarium-test-support`, selected through dev-dependencies |

```rust
// tests/public_registration.rs — tests/support/ is not itself a Cargo target.
#[path = "support/fixture.rs"]
mod fixture;
```

Rules:

- Keep a helper local until a second real consumer needs it, then raise it one
  scope at a time. Do not create a global helper for a single consumer.
- Never place a helper directly at `tests/*.rs`: Cargo would compile it as its
  own target. Helper files belong in a mounted module tree such as
  `tests/support/*.rs`.
- Library `cfg(test)` items are not visible to integration crates. Do not expose
  them through production APIs or production features to reuse a private helper;
  compile the integration support module into the targets that need it instead.
- Consume `octarium-test-support` only through dev-dependencies and `cfg(test)`
  imports. Preserve its headless default, its optional UI initialization and the
  existing initialization order of every consumer.
- Do not add a reverse dependency or a production support feature so one
  consumer can reach another consumer's private helper.

## 5. Fixture data stays separate from test code

`tests/fixtures/` holds data only: JSON, Markdown, images and other inputs that
tests read. Rust helpers, builders, harnesses and executable tests belong to
source modules or support modules, not to a fixtures directory.

Fixture data is owned by the capability that consumes it. Keep an asset next to
the tests that read it, for example `crates/ui/ui-text/tests/fixtures/` and
`crates/ui/ui-sessions/tests/fixtures/`. Move an asset into shared support only
when several owners genuinely reuse it and the shared owner is meaningful; do
not force unrelated fixtures into one directory.

A `tests/` directory that contains only fixtures is valid. Do not create empty
directories to satisfy this contract.

## 6. Registered native and non-Rust targets

A target that disables the default harness keeps an explicit `[[test]]` Cargo
registration with its `name`, `path` and `harness = false`, and documents the
platform or run conditions it requires. The existing `native_markdown_width` and
`native_input_width` targets are registered in `crates/ui/ui-theme/Cargo.toml` under
`octarium-ui-theme` with `harness = false`; no other member registers them.

Node and Python checks keep their existing owners and runners, including the Pi
`.test.mjs` files. This contract introduces no new runner convention.

## 7. The single named `include!` exception

The only permitted `include!` of executable test code is the existing
performance fixture:
`include!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/session_performance_fixture.rs"))`
in the `#[cfg(test)] performance` module of
`crates/ui/ui-sessions/src/controller/tests.rs`, with its data file at
`crates/ui/ui-sessions/tests/fixtures/session_performance_fixture.rs`. It shares a
pre-existing measurement fixture with that controller harness, is not a
production module or an arbitrary test shard, and the existing architecture
check permits exactly that expression and scope.

That exception is transitional: it contrasts with the Rust-module rule in
section 2 and is not precedent. Do not add another exception, and do not migrate
this fixture as part of an unrelated change.

## 8. Migrating a test

Relocating a test is a structural change. Preserve its assertions, the behavior
it covers, its owning crate and its execution conditions: GPUI harness use,
serial execution, platform gates and any registered target settings. Keep the
GPUI testing rules in [Quality Guidelines](quality-guidelines.md) and the
package validation commands in [Directory Structure](../architecture/directory-structure.md)
unchanged by the move.

Do not delete, weaken or split a failing assertion to make a relocation look
complete, and do not report a migration count or an acceptance that the moved
tests have not produced. Reordering a layout is not evidence that behavior is
preserved.

This document does not migrate code, register targets, add a CI checker or
change any existing test. Each of those needs its own approved change.

## 9. Wrong and correct

Wrong: append a new inline `#[cfg(test)] mod tests { ... }` body to
`src/controller.rs`.
Correct: declare `#[cfg(test)] mod tests;` and add
`src/controller/tests/recovery.rs` for the recovery behavior.

Wrong: create `src/controller/tests_part1.rs` and `tests_part2.rs` to keep files
short.
Correct: split by behavior, for example `opening.rs` and `recovery.rs`.

Wrong: move a private unit test into `tests/` and make the tested item `pub` to
compile it.
Correct: keep the test beside its owning implementation, or move the assertion
to the public seam that already exists.

Wrong: lift a single target's helper into `tests/fixtures/` or a production
feature so another target can use it.
Correct: keep it local, or add an explicit `tests/support/` module and consume
`octarium-test-support` only for genuine cross-crate reuse.

Wrong: describe existing inline tests as already migrated because this contract
exists.
Correct: treat them as pending migration and change one layout per approved
structural change.
