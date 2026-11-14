# P0 当前源码注册核对 — 2026-11-08

> 状态：**历史**调查。下文的版本、源码路径、结论和测试数量限于原核对日期；当前 API 与进展从 [迁移入口](../README.md) 复核。

核对时间：2026-11-08 14:50 +08:00。范围为当前工作树的生产组合与调用路径，
不是已发布版本、运行时功能验收或 NSH 实现证明。
HEAD 仍为 `574fde94d235f35cedefd5d5cf044108dbb3fa27`，当时 `git status --porcelain`
有 223 个路径，包含并行工作；没有据此制造干净或冻结构建。
[04:57 部分基线](baseline-2026-11-08.md) 的源码快照、dirty 数量与历史判断不回写。
当前实现、测试失败与门禁另见 [implement.md](../implement.md)。
目录约束仍为 `crates/<crate>/` 扁平布局；并行修改中临时出现的 `crates/client/*`／`crates/daemon/*`
不是本计划接受的新结构。该临时偏移已由负责它的并行工作纠正，下列源码路径已按恢复后的扁平布局复核。

## 1. 核对口径

- “当前接入”表示可从 production composition 追踪到实现，不表示已通过原生测试或可发布。
- C01–C70 是预览对象编号，不是 70 个独立 feature registry key。
  大多数是嵌套 renderer、控件或组合；不能用注册函数数量计算完成率。
- 预览的材质、扁平导航、卡片、尺寸、独立页面与完整行为不由对应源码自动授权。
- 本次没有启动 NSH 或执行原生／IME／性能验收，也没有新增 Git 操作。

## 2. C01–C58 的当前角色与例外

下表覆盖所有编号的生产角色；具体 NSH 复用策略仍见 [component-reuse.md](../design/component-reuse.md)。
源码对应不等于逐项原生验收，未因此勾选整个 P0。

| 编号 | 当前源码角色／边界 | 可追踪入口 |
| --- | --- | --- |
| C01–C13 | Shell、导航、pane／Dock、drawer、tabs 与状态；不承诺预览材质或布局同款 | `crates/ui-shell/src/view.rs::ShellView::render`、`crates/ui-shell/src/chrome.rs::app_window_options`；`crates/ui-app/src/hosting.rs::SelectedFeatures::new`；`crates/ui-component/src/controls.rs`、`pane_tabs.rs` |
| C14–C18、C20 | 会话阅读、消息／附件、活动与工具、代码／diff 呈现 | `crates/ui-message/src/presentation.rs`；`crates/ui-sessions/src/panel/view.rs::SessionPanel::render` |
| C19 | 已有真实 Working 对应行；不能再归为完全 preview-only，也不证明预览完整 running／stopped 结构已等价 | `crates/ui-message/src/work_time.rs::WorkTimer::render` 调用 `rows::working_row`；`crates/ui-sessions/src/panel/view.rs` 使用 `.with_work_timer(...)` |
| C21–C26 | composer、动作、model／thinking、usage、队列和附件；使用既有领域和客户端所有者 | `crates/ui-sessions/src/panel/composer.rs`、`queue.rs::render_queue_cards`、`settings/model.rs`；`crates/ui-composer` |
| C27–C31、C33 | picker／搜索／补全、dialog 和通知；不由预览脚本执行命令 | `crates/ui-sessions/src/panel/completion.rs`；`crates/ui-component/src/picker.rs`、`overlay.rs` |
| C32 | 仍为预览 scene directory，不是 production 产品路由 | `docs/previews/modern.html` 的 `scene-picker`／`renderScene`；不能把场景 URL 当 registry key |
| C34–C37 | 文件树、editor 与 source／preview 投影 | `crates/ui-files/src/navigator.rs`、`editor.rs`；当前 feature 组合见下节 |
| C38–C41 | 子代理 browser／details 与历史投影，不从展示名重建 child identity | `crates/ui-subagents/src/browser.rs`、`details.rs`；`crates/ui-app/src/hosting/subagents.rs` |
| C42–C50、C52 | 既有设置分类、搜索、页面、外观／字体／syntax／资源与重置 | `crates/ui-settings/src/view.rs` 及其子模块；不证明全窗口设置已替代当前入口 |
| C51 | 生产有快捷键定义／dispatch；预览独立快捷键页未由此成为已注册页面 | `crates/ui-component/src/shortcuts.rs::init`；独立页面仍属预览对照 |
| C53 | 预览 scene-page／Dock 组合，不新增产品场景协议 | `docs/previews/modern.html::renderScene`；生产 Dock 由 `SelectedFeatures::new` 组合 |
| C54–C56 | 工作区创建、真实结果与错误的现有角色；演示数据不是业务事实 | `crates/ui-app/src/app/creation.rs`；既有 feature 的结果／错误呈现 |
| C57 | 有 subagent 列表的呈现类比，但未据此确认独立任务列表 feature | `crates/ui-subagents/src/browser.rs`、`crates/ui-app/src/hosting/subagents.rs` |
| C58 | C25 同一队列所有者的另一种呈现，不注册第二套队列 | `crates/ui-sessions/src/panel/queue.rs::render_queue_cards` |

## 3. Git 的生产组合证据

当前源码已不能继续统一写成“C59–C70 未注册”：

1. daemon：`apps/octarium-daemon/src/backend/state.rs::DaemonState::new` 初始化 `git: GitService` 字段；
   `apps/octarium-daemon/src/ipc/dispatch.rs::answer` 路由 Git begin／run／cancel，
   `apps/octarium-daemon/src/backend/git.rs` 持有 jobs／controllers。
2. 客户端：`apps/octarium-client/src/ipc/git.rs::RemoteGit` 经认证连接提交请求；
   `apps/octarium-client/src/files/git/remote.rs::DaemonGit` 实现 Files 的 Git service。
3. 组合：`apps/octarium-client/src/windows/native.rs::NativeSelectedDescriptor::construct_selected`
   取得 workspace Git service，并调用 `FilesSurface::attach_git`。这是 daemon 适配，不是本地静默 fallback。
4. kind：`crates/ui-app/src/hosting.rs::SelectedFeatures::new` 调用 `register_file_kind` 与
   `crates/ui-files/src/git/host.rs::register_commit_kind`；commit kind 为 `git-commit.v1`。
5. Shell：`crates/ui-app/src/app/host_close.rs::AppView::sync_subagents_launcher` 同步 Git drawer／context，
   经 `crates/ui-shell/src/view.rs::ShellView::{set_git_context,set_git_drawer}` 挂载；Git 为条件入口。
6. 打开：`crates/ui-app/src/app/host_files.rs::AppView::poll_file_hosting` 消费 `FilesChange::GitCommitOpen`，
   通过 exact commit key／`CommitPage::registration` 打开或复用 Dock 页。

| 编号 | 当前状态 | 源码证据／未覆盖边界 |
| --- | --- | --- |
| C59 | 条件挂载的 Git inspector／drawer | `crates/ui-shell/src/view.rs::DrawerPane::Git`、`ShellView::render_drawer_menu` |
| C60 | status／log／branches 模式与 refresh | `crates/ui-files/src/git.rs::GitPage`、`GitPane::render`、`refresh_explicit` |
| C61 | 当前 branch／repository header | `crates/ui-files/src/git.rs::GitPane::render` |
| C62 | 分组变更 tree | `crates/ui-files/src/git/changes.rs::ChangeTree::{sync,project}` |
| C63 | 变更行与已有 stage／unstage dispatch | `crates/ui-files/src/git/changes.rs::RowPresentation::render`；`git.rs` 构造 `GitMutation::{Stage,Unstage}` |
| C64 | commit 区存在，但提交动作仍禁用 | `crates/ui-files/src/git.rs` 中 `action("git-commit").disabled(true)`；不能算已开放提交 |
| C65 | 历史列表 renderer | `crates/ui-files/src/git/details.rs::GitPane::render_log` |
| C66 | branch 列表 renderer | `crates/ui-files/src/git/details.rs::GitPane::render_branches`；不证明 checkout 可用 |
| C67 | titlebar branch／worktree context 入口 | `crates/ui-files/src/git/context.rs::GitContext::render`；不证明 worktree 创建／删除 |
| C68 | context details／popover | `crates/ui-files/src/git/context.rs::details`、`GitContext::render` |
| C69 | 已注册 commit Dock kind 及真实 open path | `crates/ui-files/src/git/host.rs::register_commit_kind`／`CommitPage::registration`；不是 commit restore factory |
| C70 | commit diff 及 side-by-side 呈现 | `crates/ui-files/src/git/diff.rs::CommitDiffWindow`；`git/diff/sides.rs::render_sides` |

`SelectedFeatures` 的 queued restore factories 覆盖 session／terminal／file，未由本次核对确认
`git-commit.v1` restore factory；kind 已注册不能替代恢复语义。已存在 stage／unstage 不授权新增提交、
切分支或 worktree 创建，也不等于其写入错误、uncertain outcome、权限和持久恢复已逐项验收。

## 4. 仍开放

- frozen build／完整源码归档、当前全部失败与 ignored 的逐项证据；本次仅核对生产源码调用链。
- C01–C70 在 NSH 中的实现／各端原生验收；T01–T10 的完整当前测试矩阵。
- C19 的完整状态与展示差距；C32／C53 不进产品导航，C51／C57 不凭类比新增页面或业务模型。
- Git enabled／disabled／unsupported 的用户可见边界、commit 页恢复及各尺寸长列表／diff／选择复制。
- IME、软键盘、辅助技术、真实终端、网络认证恢复、签名安装与性能预算。
