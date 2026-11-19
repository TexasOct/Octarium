# Git 页面迁移报告

## 1. 改动范围与 Modern 对照

仅修改 Git 视图所属文件、crate README 的 Git 说明，以及三个 i18n 文件的 `dispatch:git` 块；未修改客户端、reader、共享主题、其他页面或 Cargo 清单，未执行 Git 写操作。

- `crates/ui/ui-files/src/view/git.rs`
  - 工具行使用 `ShellReadOnly`；刷新沿用 `icon_action("refresh-cw")`，无障碍名称使用 `GitRefresh`。
  - 保留 `git_panel(...)` 签名，新增可注入窗口 locale signal 的入口。
  - 历史、提交文件和差异说明改用 MessageId；提交和文件按钮补充本地化无障碍名称。
  - 保留原来的 scope、generation、repository、service 和不可变 commit/file 检查；刷新回调补充即时 disabled 检查。IME pin 和 loading 时不提交读取意图。
- `crates/ui/ui-files/src/view/git/status.rs`
  - 纯展示投影：Conflicts → Unstaged → Staged，组标题显示完整计数。
  - index/worktree 独立计算，同一路径可以同时出现在 staged/unstaged；冲突只进入冲突组。
  - 按原始路径字节排序，以原始字节作为行 key，显示转换不改变身份。
- `crates/ui/ui-files/src/view/git/presentation.rs`
  - 安静的分支名称、短 HEAD、磁盘/草稿说明与手动刷新范围说明。
  - 目录弱化、文件名使用正文层级；状态带字母，不依赖颜色，行的无障碍名包含本地化状态全称与完整路径。
  - 空组隐藏，每组最多显示 200 行，超过时明确提示，计数仍包含全部行。
  - loading、clean、保留旧快照后的失败/stale、不可用状态使用安静状态行。
  - 保留文本 patch；二进制、编码、submodule、metadata、超限情况使用本地化说明，超限使用真实字节上限而非固定 2 MiB 文案。
- `crates/ui/ui-files/src/view/git/tests.rs`、`crates/ui/ui-files/src/view/git/tests/authority.rs`
  - 覆盖分组、计数、目录/文件名、非 UTF-8 字节身份、mounted UI、Observe 意图、IME/loading 禁用、状态切换、locale 更新及不可变读取 authority 检查。
- `crates/ui/ui-files/README.md`
  - 记录入口、只读边界、分组/截断约定与 reader 状态限制。

已对齐 `docs/previews/modern.html` 的 Git 工具行、branch/HEAD 层级、分组列表、计数、弱化目录、字母状态、空组隐藏和磁盘说明。没有添加 Stage／Unstage／Commit、搜索、模式切换或其他无后端能力的入口；提交历史及已有 diff 阅读继续保留。

### 未完全对齐及原因

- `GitNotRepository` 不能安全绑定：现有 `GitView.error: Option<String>` 丢失结构化错误；当前 discovery 的 NotFound 也可能来自 Git 不支持参数，而非目录确实不是仓库。视图对该精确前缀显示谨慎的 `GitDiscoveryFailed`，不把它谎报为确定的非仓库状态。未修改 reader。
- `GitStale` 用于有保留快照且读取失败的情况；reader 无独立的磁盘已变化/stale 字段，不能凭空推断未观察到的磁盘变更。旧快照仍显示，不伪装为成功刷新。
- 兼容入口仍使用英文 locale；现有签名不提供 locale，动态语言必须由主会话接入新增入口。
- 原生窗口的宽度、滚动、焦点和无障碍效果尚未人工验收；mounted 测试不是视觉验收。

## 2. 新增 i18n key

均只加入本页的 `dispatch:git` 块，en-US、zh-CN 同步提供：

| MessageId | Fluent key | 参数 |
| --- | --- | --- |
| `GitStatusLimit` | `git-status-limit` | 无 |
| `GitStatusScope` | `git-status-scope` | 无 |
| `GitUnavailable` | `git-unavailable` | 无 |
| `GitDiscoveryFailed` | `git-discovery-failed` | 无 |
| `GitDiffLimit` | `git-diff-limit` | `count`（实际字节）、`window`（上限字节） |

其余文案复用 `ShellReadOnly`、`GitRefresh`、`GitStaged`、`GitUnstaged`、`GitConflicts`、`GitDiskOnly`、`GitLoading`、`GitStale`、`GitClean` 等已有 MessageId。仓库路径、commit subject、patch 和后端错误是原始外部内容，不作为翻译 key。

## 3. 集成需求

保留：

```rust
pub fn git_panel<M: FilesModel>(
    model: Signal<M>,
    admit: Submit,
    blocked: Memo<bool>,
    visible: Memo<bool>,
) -> impl IntoElement
```

新增：

```rust
pub type GitCopy = ReadSignal<Rc<RefCell<I18n>>>;

pub fn git_panel_localized<M: FilesModel>(
    model: Signal<M>,
    admit: Submit,
    blocked: Memo<bool>,
    visible: Memo<bool>,
    copy: GitCopy,
) -> impl IntoElement
```

主会话应把客户端原有 `git_panel(...)` 调用换成 `git_panel_localized(..., copy)`，传入 Files 使用的同一个窗口 i18n signal；locale 更改须发布 signal 更新（例如 `SignalEquals::Never` 配合 `update`），只修改 RefCell 内值而不通知 signal 不会触发重绘。继续传原有 IME pin、admission 和 visible，不增加连接或 replay 逻辑。

若需确定的 `GitNotRepository` 和磁盘变更 stale 展示，需要 reader owner 后续提供结构化状态；本次未更改其公有模型。无新增公共样式配方需求。

## 4. 验证

最终验证链已结束。Git 所属 crate 的检查、Clippy 和全部测试通过；共享 i18n 测试受其他页面的缺失 key 阻断，未标记为通过。

已执行：

- 初次 `cargo ck -p octarium-ui-files`：通过，`Finished dev profile ... in 1.05s`。
- 初次 `cargo ckt -p octarium-ui-files`：失败，测试夹具报错：
  - `error[E0599]: no associated function or constant named new found for struct ServiceId in the current scope`
  - `error[E0507]: cannot move out of an Arc`
  - 已修正为显式 fixture service identity 与克隆文本。
- 修复后 `cargo ck -p octarium-ui-files && cargo ckt -p octarium-ui-files`：通过，exit 0，分别 `Finished dev profile ... in 0.46s`、`0.43s`。
- 首轮 Clippy 同样在上述夹具错误处退出 101，后续 `&&` 测试未运行。
- 修复夹具后 `cargo clippy -p octarium-ui-files --all-targets -- -D warnings`：通过，`Finished dev profile ... in 2.24s`。
- 同轮 `cargo nextest run -p octarium-ui-files --lib`：通过，`40 tests run: 40 passed, 0 skipped`。
- 同轮 `cargo nextest run -p octarium-i18n --lib`：失败，exit 100，原始诊断：
  ```text
  thread 'catalog::tests::contract::shipping_messages_format_without_fallback' panicked at crates/i18n/src/catalog/tests/contract.rs:319:45:
  Failure {
      locale: "en-US",
      key: "git-diff-limit",
      detail: "fixture case 0: unknown fixture argument actual",
  }
  Summary: 7/21 tests run: 6 passed, 1 failed; 14/21 tests were not run
  ```
  已改用共享 fixture 已支持的 `count`／`window` 参数，并同步两语言和视图调用；未修改共享测试。
- `rustfmt --edition 2024 --check crates/ui/ui-files/src/view/git.rs`：通过（覆盖该模块注册的 owned 子模块）。没有执行会格式化同 crate 编辑器 agent 文件的整 crate fmt。
- owned Git 五个 Rust 文件的主动 LSP diagnostics：0 diagnostics。此项不替代 Cargo 验证。

### 最终重跑结果

执行：

```sh
cargo ck -p octarium-ui-files &&
cargo ckt -p octarium-ui-files &&
cargo clippy -p octarium-ui-files --all-targets -- -D warnings &&
cargo nextest run -p octarium-ui-files --lib &&
cargo nextest run -p octarium-i18n --lib
```

- `cargo ck`：通过，0.78s。
- `cargo ckt`：通过，0.41s。
- Clippy（`--all-targets -- -D warnings`）：通过，2.13s。
- ui-files nextest：`40 tests run: 40 passed, 0 skipped`，0.282s。
- i18n nextest：失败，exit 100；`5/21 tests run: 2 passed, 3 failed, 0 skipped`。共享目录此时缺少其他页面正在添加的 `conversation-*` 英文 key，原始失败为：

  ```text
  thread 'catalog::tests::contract::shipping_messages_have_matching_variables' panicked at crates/i18n/src/catalog/tests/contract.rs:286:76:
  Failure {
      locale: "en-US",
      key: "catalog",
      detail: "missing: [\"conversation-clipboard-hint\", \"conversation-copy-source\", \"conversation-empty-detail\", \"conversation-following\", \"conversation-no-selection\", \"conversation-paused\", \"conversation-select-session\"]; extra: []",
  }
  ```

  `shipping_messages_format_without_fallback`、`shipping_catalogs_exactly_match_registry` 同因失败。此轮不再报告 `git-diff-limit` 参数错误，但因共享 catalog 检查先失败，不能据此声称 i18n 全量通过。按所有权规则未修改 conversation 块，需主会话在页面合并完成后重跑 i18n 测试。

最终 `rustfmt --edition 2024 --check crates/ui/ui-files/src/view/git.rs` 通过；只检查 Git 模块树，避免整 crate 格式化改动编辑器 agent 文件。

## 5. 原生窗口检查清单

- 窄辅助卡片中目录/文件名截断与完整无障碍路径、长分支名、长 commit subject。
- Conflicts/Unstaged/Staged 的顺序、组间密度、空组不留空白、同一路径两组展示、超过 200 行的提示。
- 中英文切换后的工具行/组名/错误说明及刷新无障碍名。
- 鼠标/键盘刷新、hover/focus/disabled；IME composition 期间刷新、commit/file 选择不提交。
- 无工作区、首次读取、clean、刷新失败保留旧观察、Git 不可用、detached/unborn HEAD。
- 提交文件选择、初始/普通/merge first-parent 说明、长 patch 的滚动和 code 字体；二进制/超限/编码/submodule/metadata 提示。
- 确认没有任何 Stage／Unstage／Commit 写入口，刷新只读取磁盘/index，不暗示包含未保存编辑器草稿。
