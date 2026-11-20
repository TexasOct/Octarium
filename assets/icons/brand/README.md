# Brand marks

Official product marks identify terminal agents in creation menus and terminal
controls. They are trademarks of their owners and do not imply endorsement.
NSH renders these through [`brand.rs`](../../../ui/ui-terminal/src/view/brand.rs) (`view::agent_icon`); do not tint
the authored Claude or Pi fills into the generic icon color.

- `claude-code.svg`: Claude starburst, from <https://claude.ai/favicon.svg>.
  Brand color `#D97757` is kept.
- `codex.svg`: OpenAI mark, from <https://developers.openai.com/favicon.svg>.
  The blue tile and white fill were removed; the mark uses `currentColor` so it
  follows the tab and status-bar foreground in both themes.
- `opencode.svg`: OpenCode mark, from <https://opencode.ai/favicon.svg>.
  The dark tile was removed; the outer mark uses `currentColor` and the inner
  block uses the same color at 38% opacity.
- `pi.svg`: Pi three-block mark, from <https://pi.dev/logo-auto.svg>.
  The official coral, blue and yellow fills are kept.

Agent marks were fetched 2026-11-02, except Pi on 2026-11-03.

- `octarium.svg`: Octarium's Linux launcher mark, installed by
  [the packager](../../../packaging/distribute.py).

These marks are separate from the [Tabler UI icon family](../tabler/README.md).
