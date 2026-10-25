# Conversation features

[Code index](../README.md) · [Documentation](../../README.md)

[Session flow](../flows.md#会话发送与观察) · [Subagent flow](../flows.md#子代理观察与子会话) · [Scoped verification](../verification.md#会话与子代理)

Read this branch for main-session presentation, shared message rendering, or
subagent browsing and child conversations. These pages navigate current code;
the linked contracts retain behavioral authority and their own evidence scope.

| Task trigger | Start here | Continue when the change crosses owners |
| --- | --- | --- |
| Message classification, tool pairing, information disclosures, reading layout or scroll anchors | [ui-message](../../../crates/ui-message/README.md) | [ui-sessions](../../../crates/ui-sessions/README.md) for main-panel adapters; [ui-subagents](../../../crates/ui-subagents/README.md) for child history |
| Composer drafts/images, model/thinking controls, extension replies, typed observations, command receipts or session close presentation | [ui-sessions](../../../crates/ui-sessions/README.md) | [Backend](../../../crates/backend/README.md) for execution/admission; [API](../../../crates/api/README.md) for typed contracts |
| Workspace conversation selector, subagent tree/inspector, exact child Dock identity, child transcript or steer draft | [ui-subagents](../../../crates/ui-subagents/README.md) | [ui-sessions](../../../crates/ui-sessions/README.md) for inspection dispatch; [Pi](../../../crates/pi/README.md) for protocol/history decoding |

The production dependency direction is `ui-subagents → ui-sessions → ui-message`;
`ui-subagents` also consumes `ui-message` directly for canonical child transcripts.
Retained GPUI resources keep client presentation alive. Backend execution,
runtime leases, history I/O and release remain separate owners.

Use [current task status](../../plans/current-status.md) for task-level disposition
and [plans](../../plans/README.md) for unfinished work. Historical extraction and
test receipts are not a fresh regression result. The local backend split is
accepted at task level; separate native, producer and broader feature acceptance
limits still apply where their contracts record them.

Before a GPUI implementation change, read the [GPUI Kit skill](../../../.agents/skills/gpui-kit/SKILL.md).
For layout, styling or interaction changes, also read the
[design guides skill](../../../.agents/skills/gpui-kit-design-guides/SKILL.md) and
[project design contract](../../../DESIGN.md). Follow the
[root README](../../../README.md) for check commands and
[quality guidelines](../../spec/engineering/quality-guidelines.md) for evidence scope.
