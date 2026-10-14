# Selector adjustment verification

This follows the original selector adoption. The user excluded composer Model and
Thinking from that adoption and requested populated-only All-conversation groups
with single-line truncated titles. No Trellis task was created.

## Behavior

- All-conversation groups require actual child run rows. Source subscriptions
  refresh group membership and height when retained surfaces change. Named scope
  choices and their existing empty/loading/error behavior remain available.
- Group headings flatten hard line breaks and truncate without losing the full
  accessible value.
- Composer Model/Thinking use compact tinted Buttons again, with their retained
  provider-grouped searchable List and checked PopupMenu. `setting_trigger` owns
  keyboard focus; current settings eligibility, command rechecks, drafts, retries
  and the context ring are retained. Model list code lives in
  `sessions/panel/settings/model_list.rs`.

## Receipts

Commands used stable Cargo, `--locked --offline -j1`, `TMPDIR=/tmp`, and test
`--test-threads=1`. All receipts below exited 0. These are virtual GPUI checks,
not native desktop screenshot or whole-suite acceptance.

| Check/filter | Cases | Log in this directory |
| --- | ---: | --- |
| `check -p minipi-ui --all-targets` | — | `selector-adjust-check.log` |
| `test -p minipi-ui --lib ui::sessions::panel::tests::settings` | 8 | `selector-adjust-session.log` |
| `test -p minipi-ui --lib ui::workspace::subagents::tests` | 18 | `selector-adjust-browser.log` |
| `test -p minipi-ui --lib ui::subagents::` | 17 | `selector-adjust-subagents.log` |
| `test -p minipi-ui --lib ui::app::tests::locale` | 7 | `selector-adjust-locale.log` |
| `test -p minipi-ui --test ui_architecture` | 12 | `selector-adjust-architecture.log` |
| `clippy -p minipi-ui --all-targets -- -D warnings` | — | `selector-adjust-clippy.log` |
| Scoped stable rustfmt `--edition 2024 --check --config skip_children=true` | — | `selector-adjust-format.log` |

Total: 62 distinct passing tests. The new aggregate case covers empty groups,
long/multiline title containment, first-run arrival, final-run removal and zero
runtime starts. Active LSP checked all seven changed Rust files with zero
diagnostics and all paths supported/clean. `git diff --check` exited 0.

## Final changed Rust source SHA256

```text
crates/minipi-ui/src/ui/subagents/browser.rs 4916a535a9ea7e5af60f657bb75d1fcebcdd30a1b20a35f6cf27781d3fa18b23
crates/minipi-ui/src/ui/sessions/panel.rs 03459b961f5db7a781dd8bc7b3619acda0782c752dbf4ab49af599aacec036bc
crates/minipi-ui/src/ui/sessions/panel/composer.rs a3053f107caa3c2f4a120a77dd3704eb4528703a7e144ea209708eb69eec0022
crates/minipi-ui/src/ui/sessions/panel/settings.rs ddbced6d087f29994ffee3be7b072a3ec087b6b2d94e3f1c4b6b9cf8bada2e59
crates/minipi-ui/src/ui/sessions/panel/settings/model_list.rs df626920843033805f167e7c0f46d4826c4285d75360ca17d8c7e3dba21e5f4d
crates/minipi-ui/src/ui/sessions/panel/tests/settings.rs 7976cef59b0b4c28d9c1fcea4d77974e8c031c3eddbeb7f5e43d5806a1180e41
crates/minipi-ui/src/ui/workspace/subagents/tests/agent.rs a51233a8b651d1f09d3d48dc28dbb91547c5824a097b0f62265c61221c1381ae
```
