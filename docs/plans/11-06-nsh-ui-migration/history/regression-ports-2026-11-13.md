# 三类回归迁移 — 2026-11-13

状态：**历史**。这是该轮验证记录，不是文档整理时重新运行的结果。
[当前状态](../current-status.md) · [历史索引](README.md)

用户要求暂缓 Terminal A，仅把审计选出的三类回归迁到当前 owner；没有恢复旧 worker／Host／renderer。

| 类别 | 当前测试入口 | 新增范围 |
| --- | --- | --- |
| Composer 原生协议 | `crates/ui/ui-sessions/src/composer/binding/tests.rs`、`crates/ui/ui-sessions/src/composer/completion/tests.rs` | 4 项 binding + 3 项 completion：精确 Adopted、原来源 IME／handoff、readback quarantine、UTF-16 与补全策略／恰好一次插入 |
| stale worker/mailbox | `crates/ui/ui-sessions/src/controller/mailbox/tests.rs` | 2 项：stale discovery／agent intent 被确认处理，投影真实广告，不编辑草稿、不发后端命令 |
| Subagents scope callback | `crates/ui/ui-subagents/src/view/panel/tests/scope_callbacks.rs` | 2 项实际挂载：A→B→A、epoch／incarnation 替换，拒绝旧回调且保留同 scope 的折叠状态 |

共新增 11 项回归。该轮两个受影响 package 共 **101 项测试通过，0 skip**，8 个回归相关文件验证期间无漂移；
定向格式、whitespace、LSP 与 affected `--no-deps` 严格 lint 通过。
包含依赖的严格 lint 未全通过：当时 `crates/sessions/src/service/adapter.rs` 存在未使用的 `octarium_sync::PoisonExt` import。

根 README 的完整 workspace 验证也已尝试，但 fmt／check／clippy／daemon wrapper 测试未全部通过：
该轮 NSH 模块迁移中出现缺失的 `mounted_tests`、`transfer_tests`、`restart_tests` 等模块和旧 import 路径；
验证期间另有 15 个范围外输入变化。不能把 affected package 通过写成整个 workspace 或原生窗口通过。

原始机器回执位于本地 `.pi/tasks/regression-ports-20261113/`；临时产物不是永久文档依赖。
18 个审计过的临时 Git worktree 已随后按用户要求删除，未另建源码备份。
Terminal A 没有在该轮合入，其旧 worktree 也已删除；这里不承诺原候选还能从原路径恢复。
