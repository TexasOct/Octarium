# Conversation features

[Code index](../README.md) · [Documentation](../../README.md)

[Session flow](../flows.md#会话发送与观察) · [Subagent flow](../flows.md#子代理观察与子会话) · [Scoped verification](../verification.md#会话与子代理)

Read this branch for main-session presentation, shared message projection,
native text/image reading, or subagent browsing and child conversations. These pages navigate current code;
the linked contracts retain behavioral authority and their own evidence scope.

| Task trigger | Start here | Continue when the change crosses owners |
| --- | --- | --- |
| Message classification, tool pairing and action-chain projection | [ui-message](../../../crates/ui-message/README.md) | [NSH reader](../../../apps/octarium-client/src/nsh/README.md) owns native disclosure/layout; [ui-text](../../../crates/ui-text/README.md) owns native rich payloads; child history remains with [ui-subagents](../../../crates/ui-subagents/README.md) |
| Composer drafts/images, model/thinking controls, extension replies, typed observations, command receipts or session close presentation | [ui-sessions](../../../crates/ui-sessions/README.md) | [Service](../../../crates/service/README.md) for execution/admission; [API](../../../crates/api/README.md) for typed contracts |
| Workspace conversation selector, subagent tree/inspector, exact child Dock identity, child transcript or steer draft | [ui-subagents](../../../crates/ui-subagents/README.md) | [ui-sessions](../../../crates/ui-sessions/README.md) for inspection dispatch; [Pi](../../../crates/pi/README.md) for protocol/history decoding |

The current feature dependency direction is `ui-sessions → ui-subagents → ui-message`,
with `ui-sessions → ui-message` as well. Both feature crates contain NSH views;
mounted behavior and remaining native acceptance are scoped in their READMEs. The active NSH client
uses the original `Presentation` and `ActivityGroups` directly, with native
`ui-text` painting rather than a second matching algorithm. Worker-owned
projection caches retain source identity; native owners retain mounted reading
state and geometry. Backend execution, runtime leases, history I/O and release
remain separate owners.

Use [current task status](../../plans/current-status.md) for task-level disposition
and [plans](../../plans/README.md) for unfinished work. Historical extraction and
test receipts are not a fresh regression result. The local backend split is
accepted at task level; separate native, producer and broader feature acceptance
limits still apply where their contracts record them.

For current UI implementation, read the [NSH boundary](../../../apps/octarium-client/src/nsh/README.md).
For layout, styling or interaction changes, read the relevant
[UI contracts](../../spec/ui/README.md) and
[project design contract](../../../DESIGN.md). Former GPUI skills are not bundled.
Follow the
[root README](../../../README.md) for check commands and
[quality guidelines](../../spec/engineering/quality-guidelines.md) for evidence scope.
