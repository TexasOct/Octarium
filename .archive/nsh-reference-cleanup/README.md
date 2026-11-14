# 已替代 NSH 界面 reference 清理

本记录只确认旧界面参考文件被当前 NSH 表现层替代，不表示整个功能、
原生交互或持久化验收完成。没有迁移新功能，没有更改 Cargo 依赖或生产行为，
没有删除旧行为测试，也不恢复 GPUI。

## 退休范围与当前 owner

以下文件删除前均为 Git 已跟踪、相对基准提交未修改的文件。
基准提交为 `d9a9b17f900eccc2cd8ffaf43122990a53a3f793`；原内容可用
`git show <commit>:<原路径>` 追溯，不在归档中再复制一套 Rust 实现。

| 已删除路径 | 当前表现层 owner | 边界 |
| --- | --- | --- |
| `crates/ui-sessions/reference/panel/activity.rs` | [NSH session list](../../apps/octarium-client/src/nsh/ui/sessions/list.rs)、[conversation](../../apps/octarium-client/src/nsh/ui/sessions/conversation.rs) | 当前会话状态文字/头部替代旧 Dock 状态点；不宣称 Dock 已迁移 |
| `crates/ui-sessions/reference/panel/settings/thinking.rs` | [NSH session controls](../../apps/octarium-client/src/nsh/ui/settings/session_controls.rs)、[settings worker](../../apps/octarium-client/src/nsh/controller/agent/settings.rs) | 读取 advertised choices/selected/enabled，提交原样 action；不保留旧 Picker 图标/tooltip 皮肤 |
| `crates/ui-sessions/reference/panel/settings/toolbar.rs` | [NSH session controls](../../apps/octarium-client/src/nsh/ui/settings/session_controls.rs)、[bounded composer shelf](../../apps/octarium-client/src/nsh/ui/sessions/composer/controls.rs) | 现行换行控件与有界纵向 shelf 替代旧横向 viewport；旧横滚焦点算法不是新实现 |
| `crates/ui-subagents/reference/empty.rs` | [NSH subagents panel](../../apps/octarium-client/src/nsh/ui/subagents/panel.rs) | 当前未选择/空 inventory/连接/coverage 状态替代旧居中占位 |
| `crates/ui-subagents/reference/subagents/tree.rs` | [NSH subagents panel](../../apps/octarium-client/src/nsh/ui/subagents/panel.rs)、[details](../../apps/octarium-client/src/nsh/ui/subagents/details.rs) | 复用共享 inventory，保留 scoped disclosure、selection 与状态/freshness/activity/elapsed 事实；不保留旧配色/动画/tooltip 皮肤 |

### 删除前 SHA256

| 原路径（省略 `crates/`） | SHA256 |
| --- | --- |
| `ui-sessions/reference/panel/activity.rs` | `74a00c33b6a6fcca0f8a654c5846ff8775b1f61bb75c878bf0ac67bfa72b43d5` |
| `ui-sessions/reference/panel/settings/thinking.rs` | `643263dac276dc4ee22e5a210ff5d8450ec649f7e9949373a078e8f2dbfdf683` |
| `ui-sessions/reference/panel/settings/toolbar.rs` | `b6ed130a5bcf3f7d2fc1563e1d913e898920c89bcaedb12176f9f6d2cad23933` |
| `ui-subagents/reference/empty.rs` | `8fa4e123d821244bb63df3ce22dc28b61714bfbeb9ad38b4c96dd26080bf867a` |
| `ui-subagents/reference/subagents/tree.rs` | `fb583eeb555835ab04540b4043ef161024b047900cecb8807c1086c04deed154` |

## 仍保留的迁移输入

- Sessions：图片导入、application slash / `@`、扩展回答、plan、附加设置、
  完整 retained draft/queue/close 交接，以及包含这些行为的混合 UI 文件。
- Subagents：workspace browser、完整 canonical child transcript、独立 steer、
  Dock/placement 和 lifecycle。
- Shell/Workspace/App/client：通知、resize、创建/搜索/rename/remove、
  Dock capture/restore、关闭持久化屏障，以及尚未闭环的文件/工作区行为。
- Terminal：原生 grid、IME、鼠标、selection 与 launch/cleanup。

这是一棵**不编译、不可直接恢复的部分参考树**。历史 `panel.rs`、`settings.rs`、
`composer/view.rs`、`browser.rs`、`subagents/details.rs` 与旧测试仍可能引用已退休的
模块/方法；这些引用只解释当时的组合关系，不是当前生产依赖。后续迁移从当前
NSH owner 和规范出发，不通过重新启用整个 reference 树恢复功能。

## 已退休快照的 provenance 搬迁

`apps/octarium-client/reference/nsh-neutral-surfaces/` 原先只剩两个历史文件，
没有 Rust 源码。本次移除该空壳入口，改存：

- [退休记录](neutral-surfaces-retirement.md)：保留原归档说明，修正搬迁后的链接。
- [原始 manifest](neutral-surfaces-manifest.json)：字节保持不变，历史路径和 hash
  不改写为当前源码；SHA256 为
  `94402ed189d2b237b0217eb001f937bef0a602e075130718b7adfe95c5d40fd4`。

历史 plans/records 保留当时路径，不作为现行源码导航。本记录与各 owner README
说明当前退休范围；未编译源码清理本身不构成 native、provider 或持久化验收。

## 本次验证

- `cargo ck -p octarium-client -p octarium-ui-sessions -p octarium-ui-subagents --locked --offline` 通过。
- `cargo fmt --all -- --check`、`git diff --check` 通过；新建/搬迁文档链接可解析，
  退休路径已移除，历史 manifest 的 SHA256 保持不变。
- `cargo nextest run -p octarium-ui-subagents --lib --locked --offline`：22/22 通过。
- 相关包 `cargo ckt`、workspace all-target check 和完整回归被当前工作区的
  `native_drafts` 迁移测试阻塞：旧 `test_snapshot` / `without_persistence` 等接口、
  测试引用 `crate::nsh` 及 `octarium_wire` 未同步。完整回归未进入测试执行。
- workspace Clippy 被 `crates/ui-sessions/src/controller/native_drafts.rs:28`
  的 `type_complexity` 阻塞。该迁移代码不在本次清理范围，未修改。

原始验证日志保存在本地 `.pi/reference-cleanup/`，不是归档源码或通过承诺。
