# Git 外壳接入：分支、工作树与抽屉动作

面板内的引导（缺席 → 创建 → 身份 → 首次提交 → 工作树 → remote）已经合入。
剩下的问题不在面板内，而在**外壳没有消费 Git 事实**：分支不显示、工作树创建后
看不见、抽屉的关键动作退到溢出菜单、左栏的工作区条目还没有正式接入。

## 观察到的事实

- 左栏工作区条目已经能显示 `main ▸ mini-texas.local`，说明条目拿得到路径与宿主；
  分支、工作树、是否有提交这些**仓库事实**还没有进入条目模型。
- 右抽屉 header 只露出检测/刷新一类动作，新建工作树、远端、提交都收在 `…` 里。
- pane 上方没有分支提示；有 linked worktree 时也没有区分。
- 新建工作树后，除卡片里的「打开为工作区」外，外壳没有任何回执。

## 原则

1. **一个事实源**：分支、工作树、是否 unborn 只来自 Git overview 观察
   （daemon `Active::Repository`）。外壳不自己跑 `git`，不从路径猜。
2. **外壳不因 Git 失败而降级**：工具缺失、`Unusable`、读取失败一律**不显示**
   chip 或标记，不占位、不弹错。缺席是值，失败不是外壳的事。
3. **订阅有主人**：一个 root 一条观察，多个消费者共享；不为每个条目各开一条流。
4. **动作按频率分层**：header 只放高频且当前状态可用的动作，低频进 `…`。

## 工作流

### A. 左栏工作区条目正式接入（事实链路已通 `1fb3a3a7`）

- 条目增加仓库事实：当前分支（detached 显示 `HEAD@<short>`）、linked worktree 数量
  或分支名、unborn 标记（「无提交」）、remote 是否已配置。
- 点击分支文本 → 打开 Git 抽屉；点击工作树标记 → 该工作树根（待做）。
- 事实链路已有：`probe_paths` 对本机全部工作区跑一次 `git`，写入
  `model.workspace_git`；写操作（Init / Mutate / FirstCommit）之后
  `invalidate_workspace_git()` 让下一次探测重新读取，而不是等列表变化。
- 数据来源：`register_project` 时已有 root，按 root 订阅 root 级 Git 摘要
  （分支、detached、unborn、linked worktrees、remotes 是否为空），随观察推送更新。
- 未注册或读取失败 → 条目不显示 Git 行，保持现有布局高度（避免列表跳动）。

### B. 右抽屉 header 动作分层（已落地 `f9bece60`）

- 工具条按 `GitPresence::Repository` 显示：`git-branch`（工作树，unborn 时禁用）
  与 `globe`（远端）；按下打开对应表单，事实成立后表单自行关闭。
- 表单来源仍是 `start.rs` 的卡片：`SetupStep` 表示「事实推导的下一步」，
  面板级 `requested` 表示「读者要求打开的表单」，`active_step` 取二者之和。
- 其余分层按 `GitPresence` 决定：
  - `Repository`：`新建工作树`、`添加远端`（无 remote 时）、`提交`（仅 index 有内容）
  - `Absent`：`创建仓库`
  - 其余：只有溢出里的「重新探测」「诊断」
- 图标动作必须有 `label`（无障碍）与禁用态原因。
- 溢出保留：诊断、复制路径、重新探测、刷新。

### C. 上方分支 / 工作树 chip（已落地 `277e79da`）

- 位置：pane header 右侧，与 tab 的 `TAB_GAP` / `TAB_STATUS_GAP` 节奏一致。
- 三态：`<branch>`；linked worktree 时追加 `⧉ <worktree-branch>`；detached 用
  `HEAD@<short>`；unborn 显示分支名 + 次要「无提交」。
- 加载中与失败都不渲染；不显示 spinner。
- 只读：不做下拉切换（切换分支仍属面板动作）；点击打开抽屉仍待做。
- 实现：`dock/tabs.rs` 的 `PANE_HEADER`，优先读活跃 overview，回落到
  `model.workspace_git`；未观测到的分支不渲染占位。

### D. 创建工作树后的回执

- 创建成功：外壳通知（`Notifications::publish_at`）+ A 的摘要订阅推送使条目立即可见
  + 卡片内的「打开为工作区」。
- A 未完成前的兜底：至少一条一次性通知，不能静默。

## 顺序与依赖

1. **A 的摘要通道**才是一切的前提（B/C/D 都读同一份 root 级摘要）。
2. B 独立，可并行。
3. C 依赖 A 的摘要，且要和正在进行中的 tab chrome 改动协调
   （`apps/octarium-client/src/nsh/ui/dock/tabs/marks.rs` 有未提交改动）。
4. D 依赖 A。

## 契约与验证

- 复用 `GitOperation::Overview`，**不加 wire 消息**；shell 摘要订阅与面板订阅共享同一观察。
- 节流沿用 `MIN_REFRESH_INTERVAL`；缺席 root 按既有 `ABSENT_RECHECK` 复查，不额外轮询。
- 测试：
  - UI：条目在 Repository / Absent / 失败三态下的渲染；header 动作数量与禁用态；chip 三态。
  - 端到端：创建仓库 → 条目出现分支 → 新建工作树 → 条目出现工作树标记 → 打开为工作区。
- 走查：双语、Tab 顺序、Escape、深色主题下的 chip 对比度。

## 已完成

- 内容区横向滚动（`quiet_scroll_x`）与两处行内 `whitespace_nowrap`。
- Git 变更区按路径折叠成树（`view/git/changes.rs`，折叠键为路径，会话内有效）。
- 工作树 / 远端表单从工具条打开（B 的首版）。

## 待确认（编码前）

1. 左栏条目当前的数据结构，`main ▸ host` 里分支一项是路径解析还是仓库事实。
2. root 级 Git 摘要能否多消费者共享（daemon `Pool` 是否已按 root 复用）。
3. `marks.rs` 的在途改动范围，避免 C 与之冲突。
