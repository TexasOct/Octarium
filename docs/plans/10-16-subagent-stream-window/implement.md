# Implementation

1. Simplify the lower inspector to task content and explicit Open conversation action.
2. Add and integrate the read-only child transcript renderer, preserving exact steering control and view lifetime.
3. Update targeted inspector tests; verify actual Open conversation click, same-child reuse, direct transcript, Copy and close/reopen behavior.
4. Run serial locked/offline Cargo check, targeted tests and Clippy where the ongoing crate extraction permits; preserve any unrelated baseline failures.
5. Update the subagent UI contract with final behavior and record actual verification results.
