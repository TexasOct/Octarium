# File-preview execution plan

Archive status (2026-10-23): archived at the user’s request after Mermaid rendering/style testing, with P1–P5 unchecked. See [delivery and verification record](implementation.md) for completed work and evidence limits. The sequence below preserves the original plan; remaining local image/link, persistence and native acceptance work is open.

Dependency: language resources child must deliver its accepted resource/theme boundary before preview integration. Existing shared Markdown/sidebar/persistence files require sequential integration.

1. Read full parent requirements/design and relevant Markdown/file/persistence specs.
2. Verify selected Mermaid strict parsing and PNG rendering with five accepted families, labels and fonts; resolve/pin the chosen dependency without GPUI fork changes.
3. Extract shared UI document adapter while preserving existing conversational policies and tests.
4. Add retained Source/Preview presentation and revision-bound auto-update, current errors and stale-result rejection.
5. Add contained image/link handling and cache invalidation.
6. Persist per-file mode with Source default and restore without replacing the editor entity.
7. Execute P1–P5 and affected original regressions; review complete source and receipts before Git UI integration.

```sh
cargo test -p octarium-ui --lib ui::files:: --locked --offline -j1 -- --test-threads=1
cargo test -p octarium-ui --lib ui::sessions::panel::markdown::tests:: --locked --offline -j1 -- --test-threads=1
cargo test -p octarium-ui --lib stream_file_opening_ --locked --offline -j1 -- --test-threads=1
cargo test -p octarium-ui --test native_markdown_width --locked --offline -j1
cargo test -p octarium-ui --test ui_architecture --locked --offline -j1
```

Add new preview/renderer/persistence fixture targets by actual module path and apply parent fmt/check/clippy/test gates. Preserve genuine render failures and distinguish virtual GPUI controls from platform-specific native font/image evidence.
