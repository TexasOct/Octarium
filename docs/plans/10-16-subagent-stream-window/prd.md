# Subagent Stream window

## Goal

Simplify the selected subagent's lower detail area and provide direct access to its conversation in the current workspace Dock.

## Requirements

- Keep task content in the lower inspector; remove Transcript, Output and Raw data tabs.
- Show an explicit “打开对话” / “Open conversation” action for an exactly identified observed child. Reuse the existing child Dock identity and focus an already open tab.
- Show the child's attributable messages as a conversational Stream, with Markdown prose, user messages and attributed tool messages rather than inspector tabs. Keep missing or truncated history explicit.
- Use the existing independent child input and exact steering command. Preserve drafts on refusal/uncertainty and prevent duplicate sends.
- Closing a child tab closes only the view and its pending reads. It must not stop the child or cancel an accepted steer.

## Acceptance

- Painted lower inspectors contain task content, Copy/Refresh and Open conversation, without the removed tabs.
- A real Open conversation button click opens the exact child in the current workspace; same-name children retain separate tabs and drafts.
- The child tab displays returned messages directly, retains source Copy, and has an independent steer input; it never submits a parent prompt.
- Close/reopen retains the draft and resource; control receipts and accepted sends remain intact.
- Relevant Rust checks and GPUI virtual-window interaction tests pass. Report unavailable producer history and native compositor evidence separately.

## Authorization and scope

The user explicitly instructed “直接开始修改” after the concrete change summary. Proceed directly with implementation and routine validation. No producer installation, runtime lifecycle changes, automatic recovery, commit, push or unrelated extraction work is included.
