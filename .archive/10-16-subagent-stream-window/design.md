# Design

The current workspace owns `SubagentsSurface` and `SubagentDockPanel` in `octarium-workspace-ui`. Preserve `WorkspaceTabKey::Agent` and exact producer identity/epoch admission. Existing `open_agent_panel`, `close_agent_panel` and `control.rs` already separate view lifetime from execution.

Replace the browser inspector tab switcher with one task summary and a text-labelled “打开对话” / “Open conversation” button, following the user's wording clarification. The independent Agent surface renders a dedicated transcript instead of calling the inspector. Keep its existing scroll handle, refresh cadence, current-target guard and steering receipt state.

Add a narrow read-only subagent Stream renderer in `octarium-sessions-ui`, beside the existing Stream Markdown implementation, and export only that renderer. It consumes typed inspection evidence, has no SessionResource or runtime command authority, and shares the existing Markdown renderer. Structured messages retain roles/tool attribution; unstructured transcript is literal fallback, never parsed into invented messages. Inline saved output remains explicitly labelled evidence when full history is unavailable.

Change the existing bilingual Open Agent label to Open conversation. No Dock wire format or dependency changes are required. Update interaction tests for the intentionally removed controls while retaining identity, correlation, exact Copy and lifecycle assertions.
