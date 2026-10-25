# Code reuse

[Engineering contracts and guides](README.md) · [Spec index](../README.md)

Search the affected packages for existing behavior before adding a helper or a
second implementation. Prefer an existing owner when it already provides the
required interface; extract shared logic when the duplication has a clear common
contract.

Repeated decoding of the same JSON or RPC fields is duplicated contract logic.
Keep normalization and typed projections beside the data owner, and let consumers
format the resulting values. Keep state transitions in the owning reducer or
dispatcher so replay and live updates follow the same rules.

For repeated constants or similar branches, check all consumers when changing
the shared meaning. For two mechanisms that promise identical outputs, share the
implementation or verify their parity. Avoid introducing an abstraction that
costs more to understand than the behavior it shares.
