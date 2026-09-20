# Source snapshot for the i18n inventory

The 166-row string inventory was checked against these compiled Rust sources.
Files ending in `.orig` or `.rej` are merge artifacts, not Rust modules, and
are excluded. If any hash changes before follow-up implementation, re-run the
inventory before migrating strings.

| File | SHA-256 |
| --- | --- |
| `src/app.rs` | `1074ea5df512aaf6a40cf9d6ec4577b45295d958f3921985210b1409a29d72c1` |
| `src/domain.rs` | `883a348daf4f2317b130291bb88d179c3b5dc9a254af1c643b4a140b8da8751d` |
| `src/lib.rs` | `81c9fe5fe05b9bf373f5277d8a07004f5a2244b2c72145170243ec1591dcf0bd` |
| `src/main.rs` | `8403143faee470e380fde29110db5a93b0c9996202cfd0e1cdcfd27a9e40394d` |
| `src/persistence.rs` | `6ea891a2ce4462e48509552afc2806a3c057902c7d64135e2247c78caecf1224` |
| `src/pi/activity.rs` | `40f66b225f23c27a5c7fe33dda1554d4179b9f31e76510fc0da1fe30fc37521d` |
| `src/pi/mod.rs` | `4ba36905381d0ef187a7414411e00414edc6e333a59f96ae578ce9fe6f212f71` |
| `src/pi/protocol.rs` | `aba77992558957bbcb73d30482f8a55134d7464dd8afe7faee7ee751df9d6b6f` |
| `src/pi/runtime.rs` | `73c48d68ef231df5756595cd2133bc920bb21236a57612789e2409a3e033d92e` |
| `src/pi/session_entry.rs` | `c21be549809af311adda4423c14deca671040306424e5c1cfa769c5b550f2a05` |
| `src/pi/session_index.rs` | `94cfdfb1fc814cbc36bda71b0bf7db4a2ada937e1fbb69354f23af7176cba325` |
| `src/theme.rs` | `814b3e7fa47af00ffbbd50c01d6fe559900f4690cdf868a46c1b763483fe7c25` |
| `src/workspace.rs` | `dd6ec5c93bacb79dc0147d60c19827bd71f1ceeeea9eb3cefc52ac6cdd86cec2` |
