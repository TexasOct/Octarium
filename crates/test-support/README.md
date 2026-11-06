# octarium-test-support

[Core index](../../docs/code-index/core/README.md)

Shared fixtures selected by consumer dev-dependencies. Read here when several
crates need the same Backend composition, controlled request completion,
session-summary builder, performance observations or optional GPUI setup.
Keep a single-consumer helper with that consumer's test tree.

| Entry | Purpose |
| --- | --- |
| [Cargo.toml](Cargo.toml) | Unpublished `octarium-test-support`; empty default features, optional `ui` dependencies and Backend `test-support` feature selection |
| [src/lib.rs](src/lib.rs) | backend/performance/pi modules; app is gated by `feature = "ui"` |
| [Test organization](../../docs/spec/engineering/testing-guidelines.md) | Authority for reuse scope, helper placement and consumer selection |
| [Dependency ownership](../../docs/spec/architecture/directory-structure.md) | Headless default, optional UI initialization and production graph restrictions |

## Module routes

| Source | Responsibility | Use with |
| --- | --- | --- |
| [backend](src/backend.rs) | Real local-service composition with injected adapters/spawners and a registered profile/catalog; ControlledBackend exposes admitted requests and caller-controlled completions | [Backend](../backend/README.md), [API admission/observers](../api/README.md) |
| [pi](src/pi.rs) | Identity-only session-summary builder with an idle default; it does not execute Pi | [Domain session catalog](../domain/src/session/catalog.rs) |
| [performance](src/performance.rs) | Test-side counters and render-duration sampling on sample drop | Consumer-owned performance assertions |
| [app](src/app.rs) | Optional `ui` initialization; sessions-specific Kit/settings/theme/selection setup and the smaller themed setup remain distinct | Feature consumer virtual-window tests |
| [replay fixture](src/fixtures/d-unknown-replay-recovery.json) | Shared unknown/replay/recovery JSON input used by typed client tests | [Sessions typed-client controls](../ui-sessions/src/controller/tests/typed_client.rs) |

Composition helpers construct the services; the caller retains its adapter spy,
catalog producer, completion controls and execution loop. ControlledBackend is
a deterministic public-API fixture. Its child requests use semantic structs and
fixture-owned identities; native codec validation belongs in deliberate adapter
tests. This library has no Pi dependency.

## Consumer and validation routes

| Entry | What to inspect |
| --- | --- |
| [Sessions manifest](../ui-sessions/Cargo.toml), [test import](../ui-sessions/src/lib.rs) | Dev-dependency selects `ui`; cfg(test) alias exposes shared fixtures locally |
| [Sessions controller tests](../ui-sessions/src/controller/tests.rs), [typed client tests](../ui-sessions/src/controller/tests/typed_client.rs) | Consumer-owned scheduling, original requests and fixture data assertions |
| [Subagents manifest](../ui-subagents/Cargo.toml), [test import](../ui-subagents/src/lib.rs), [host tests](../ui-subagents/src/host/tests.rs) | Optional UI setup and ControlledBackend/session-summary consumers |
| [Backend private support](../backend/src/test_support.rs) | Crate-local helpers remain with their owner rather than being exported here |

This crate currently has no dedicated `tests/` integration target or declared
unit-test child tree. Validate shared helper changes through their actual
consumer assertions as well as compilation. The [root README](../../README.md)
is command authority; the package-scoped forms are:

```sh
cargo check -p octarium-test-support --all-targets --locked --offline
cargo check -p octarium-test-support --all-targets --all-features --locked --offline
cargo clippy -p octarium-test-support --all-targets --all-features --locked --offline -- -D warnings
cargo test -p octarium-ui-sessions --lib controller::tests --locked --offline -- --test-threads=1
cargo test -p octarium-ui-subagents --lib host::tests --locked --offline -- --test-threads=1
```

The first check preserves the headless default; the second compiles optional UI
helpers. Use the root README for formatting and workspace-wide gates. Feature
compilation alone is not evidence that consumer behavior passed.

## Boundaries and evidence limits

Consumers select this library through dev-dependencies and cfg(test) imports;
it must not depend back on feature consumers or enter their normal/build graphs.
The existing Backend feature exposes narrowly scoped test observation; it is not
permission to widen production APIs to relocate private helpers. Follow the
[test placement contract](../../docs/spec/engineering/testing-guidelines.md) for new work.

Shared initialization and performance observations retain consumer policy.
They do not certify native windows, process lifecycle, timing budgets or a
whole-task acceptance. The [quality guidelines](../../docs/spec/engineering/quality-guidelines.md)
separate virtual-window evidence from native interaction. These routes identify
current helpers and callers without claiming fresh test results.
