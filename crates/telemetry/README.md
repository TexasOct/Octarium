# octarium-telemetry

[Core index](../../docs/code-index/core/README.md)

Backend evidence vocabulary: the event specs a business path may emit, the field
inventory that keeps the schema complete, and the request/service context builders
that attach bounded identity. It formats no results and stores nothing; the
sink and file layout belong to `octarium-logging`.

| Entry | Purpose |
| --- | --- |
| [Cargo.toml](Cargo.toml) | Package `octarium-telemetry`; API, domain and logging dependencies, protocol and store fixtures as dev-dependencies |
| [src/lib.rs](src/lib.rs) | Event specs, `INVENTORY`, request/service/start/delivered/attached contexts, command/result/reason/state projections and the inventory test |
| [src/tests.rs](src/tests.rs) | Canonical identity keeps scope separation across rebinding |

## Module routes

| Source | Responsibility | Contract route |
| --- | --- | --- |
| [src/lib.rs](src/lib.rs) | `EventSpec` statics for session, queue, activation and owner facts; `INVENTORY` is the completeness gate over them | [Logging sink](../logging/README.md) |
| [src/lib.rs](src/lib.rs) | Request, service, start, delivered and attached contexts built from typed identities only | [Service consumers](../service/README.md) |
| [src/lib.rs](src/lib.rs) | `operation`, `command_failure`, `result_kind`, `reason` and `state` flatten typed outcomes into bounded strings | [API vocabulary](../api/README.md) |

## Rules

`octarium-telemetry` must not depend back on its service/session consumers.
Consumers may alias it (`pub(crate) use octarium_telemetry as instrumentation;`)
to keep their `crate::instrumentation` spelling; the former `octarium-backend`
package is retired. A new business event
must be declared here and added to `INVENTORY`; the inventory test fails until
it is. Only typed identities, enum kind names and counters cross this seam:
raw results, error formatting, prompts, paths and provider payloads never do.
Field names stay stable because capture evidence is compared across releases.

## Tests

| File | Cases | Covers |
| --- | --- | --- |
| [src/lib.rs](src/lib.rs) | 1 | `INVENTORY` enumerates every declared spec exactly once |
| [src/tests.rs](src/tests.rs) | 1 | Canonical identity keeps scope separation and old observations after rebinding |

## Checks

Scoped commands run from the repository root:

```sh
cargo ck -p octarium-telemetry
cargo ckt -p octarium-telemetry
cargo nextest run -p octarium-telemetry
cargo clippy -p octarium-telemetry --all-targets --all-features --locked --offline -- -D warnings
```
