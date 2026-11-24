# Git 仓库引导：实施与门禁

[计划](README.md) · [设计](design.md)

**状态：P0、P1 已实施；P2–P4 未实施。门禁只以本文件为准。**

实施记录（当前工作树）：
- P0 完成，含 wire schema 27→28。`crates/git` 新增 `probe`/`init`；daemon 缺席作为载荷并新增 `Pool::invalidate`；面板按 presence 分支；toast 只对 `Failed` 与历史读取失败触发。
- P1 完成：`GitMutation::Commit`、`GitMutation::SetIdentity`、`GitInitRequest`；面板三张卡片（创建仓库/提交身份/首次提交），首提交由 reader 串行 `Stage`→`Commit`。
- 与提案的差异：`GitProbe.state` 为 `Option`（工具缺失时无法判断）；新增 `SetIdentity`（提案原列 P3）；`GitPresence::ToolTooOld` 携带 `version` 以便文案同时给出当前版本与要求。
- 未做：P0a 热修（不需要，P0b 已完成后同一问题已修复）、P2/P3 卡片、原生验收。

## 阶段划分与理由

P0 必须独立可用：只做"把错误变成引导入口"，不提供任何写入能力，就能消除用户报告的体验问题。后续阶段按"用户能走多远"递进，每阶段结束时面板都是自洽的，不存在半步能力。

---

## P0 — 缺席即状态（无写入）

目标：非 Git 项目打开面板显示引导说明，不再 toast；仓库缺失不再被负缓存。

### P0a 热修（仅当需要在 schema 28 就绪前先发一版）

不动 wire：在 `ui/files/src/view/git.rs` 的 `observe_error` 前加一层客户端分类，`GitView` 增加最小字段 `absent: bool`，把 `NotFound` 且 detail 匹配 `not a git repository`/`Git executable unavailable` 的情况转为正文提示。代价：仍靠字符串匹配、仍会持续重探测、无法引导动作，只能算止血。需在 `ui/files/src/view/git/tests/authority.rs` 增加"不弹 toast"的定向断言。定稿仍走 P0b。

### P0b 定稿

**契约与控制器**（`crates/api`、`crates/git`、`crates/wire`）

- `crates/api/src/git.rs`：新增 `GitRepositoryState`、`GitUnusable`、`GitTool`、`GitProbe`、`GitIdentity`（design §4.1）。
- `crates/git/src/lib.rs`：新增 `GitController::probe`；`discover` 保留 `NotFound`，但探测路径先把"缺失/不可用/工具缺失"分类，不再把三条原因折叠成一条消息。
- `crates/git/src/parse.rs`：`--is-inside-work-tree` / `--is-bare-repository` / `config --get` 的解析（空输出即未设置）。
- `crates/wire/src/git.rs`：`WireGitOperation::Probe`、`WireGitResult::Probe`、`WireGitOverview` 状态联合与转换。
- `crates/wire/src/lib.rs`：`MIN/MAX_WIRE_SCHEMA_VERSION` 27 → 28，**client 与 daemon 同一提交成对升级**，无兼容窗口。

**Daemon**（`apps/octarium-daemon`）

- `backend/git.rs`：`run` 分派 `Probe`（复用 job 预留/取消/容量）。
- `backend/git/overview.rs`：`Source` 把 `Absent`/`Unusable` 作为正常值缓存；新增 `Pool::invalidate(root)`。
- `ipc/streams/git_overview.rs`：只在真实失败或换源时 `Resync`；缺席下发状态值。

**Client**（`apps/octarium-client`、`ui/files`）

- `ipc/git/service.rs`、`runtime/files/git.rs`：接收 `Probe` 与状态载荷，写 `GitView.presence`。
- `ui/files/src/git/reader.rs`：`GitPresence` 替代 `error`/`overview_error` 两个无类型字符串；`GitIntent::Probe`；缺席态也生成合法 `GitScope`。
- `ui/files/src/view/git.rs`：按 presence 分支渲染；**缺席/不可用不进入 `observe_error`**。
- `ui/i18n`：新增 `git-setup-*` 首组 key（标题、说明、详情、重试），双语齐全。

**门禁**

```sh
cargo ck -p octarium-git && cargo ckt -p octarium-git
cargo ck -p octarium-wire   && cargo ckt -p octarium-wire
cargo ck -p octarium-daemon && cargo ckt -p octarium-daemon
cargo ck -p octarium-client && cargo ckt -p octarium-client
cargo ck -p octarium-ui-files && cargo ckt -p octarium-ui-files
cargo nextest run -p octarium-git -p octarium-wire -p octarium-daemon -p octarium-ui-files
cargo test -p octarium-git --doc
```

**验收**

- 非 Git 文件夹：打开 Git 抽屉 → 正文出现引导说明，**窗口无 toast**；刷新不再弹。
- 目录被替换为仓库（外部 `git init`）后重新订阅：显示正常状态。
- `ui/files/src/view/git/tests/authority.rs:71` 改写：原 `NotFound` 文本不进 toast，进正文/详情。
- schema 27 客户端连 schema 28 daemon 被拒（既有 bootstrap 断言覆盖）。

---

## P1 — 创建仓库与首次提交

**契约**：`GitMutation::Init`、`GitMutation::Commit`（design §4.2）。

**控制器**（`crates/git/src/mutation.rs`）

- `Init`：拒绝父目录链已是仓库、拒绝 `.git` 已存在；`--initial-branch` 校验（`git check-ref-format`）；identity 仅在与本地配置冲突时拒绝（绝不覆盖）。
- `Commit`：`commit -F -`（消息走 stdin，复用既有有界 stdin），不 `--all`/`--amend`/`--no-verify`；index 为空 → `Rejected`；消息为空白或超限 → `InvalidInput`。
- 二者都走既有 Busy 准入与 revision 递增，不引入重试。

**Daemon**：`Mutate` 分派扩展；`Init` 成功 → `overviews.invalidate(root)` + 该 workspace controller 置 `None`。

**Client/UI**

- `GitSetup` 状态机（design §6）与步骤推导；`SetupIntent::{Init, SaveIdentity, StageAllAndCommit}`。
- 面板卡片 1–3；提交前 `Stage` 全部已列变更（沿用 `Stage` 的显式路径语义，不新增批量 API）。
- 成功后递增 `git_demand` 代次重开流，面板原地从引导切到状态，无需关闭。

**门禁**：P0 全部 + 

```sh
cargo nextest run -p octarium-git --lib
cargo nextest run -p octarium-daemon
cargo nextest run -p octarium-ui-files
cargo clippy -p octarium-git -p octarium-daemon -p octarium-ui-files --all-targets --all-features --locked --offline -- -D warnings
```

**验收**

- 空文件夹：创建仓库 → 身份 → 首次提交，三步后看到分支与历史，抽屉未关闭、未刷新页面。
- 父目录已是仓库：`Init` 被拒，文案说明原因，无 toast。
- 仓库已有 `--local user.name`：引导跳过身份步，且调试日志可证未写配置。
- 提交后磁盘状态与命令行 `git log` 一致；`git status` 干净（除未跟踪项）。
- 两份 `.ftl` 键集一致（i18n 严格覆盖测试）。

---

## P2 — 工作树

**控制器**：`AddWorktree` 在 unborn HEAD 上拒绝（`Rejected`，"需要至少一次提交"），给定 design §11.3 的跨版本理由。

**Client/UI**

- 卡片 4：路径（默认同级）、分支、起点；路径校验（绝对、不存在、父目录存在）与既有 `AddWorktree` 规则一致。
- 成功后 `Worktree` step 变为完成态，出现"打开为工作区"次操作 → `apps/octarium-client/src/runtime/workspace.rs:931` 注册项目 → 打开 draft。
- 打开失败不回滚工作树创建；两条结果分别呈现。

**门禁**：P1 全部 + 工作树定向回归：

```sh
cargo nextest run -p octarium-git
cargo nextest run -p octarium-client --lib
```

**验收**：非 Git 文件夹 → 引导 → 创建仓库 → 提交 → 创建工作树 → 工作区打开后侧栏出现 worktree 标识（`sidebar/presentation.rs:311`）；已有仓库直接被引导创建工作树时，若尚无提交则显示"需要至少一次提交"而非 Git 原文。

---

## P3 — Remote 与细节收口

- `GitMutation::AddRemote`（不 fetch、拒绝重名、URL 语法校验）与卡片 5。
- `GitMutation::SetIdentity`（仅 Local），覆盖"外部创建、缺身份的仓库"。
- 侧栏摘要与面板统一：`probe_git_summary` 明确标注为展示提示，不参与授权。
- 诊断详情面：等宽、可复制、不进入主行；`Unavailable` 只保留行内重试。

**门禁**：P2 全部；`cargo nextest run -p octarium-client`；原生走查（下方清单）。

---

## P4 — 文档与全库验证

同步更新（不新增重复来源）：

- `crates/git/README.md` 模块表与 `crates/git/docs/git-controller.md`：能力表、`Init/Commit/AddRemote/SetIdentity`、探测语义、unborn worktree 拒绝、"absence 不是错误"。
- `docs/code-index/core/README.md`（若路线变化）、`docs/spec/ui/README.md` 下相关契约（新增引导态属于 UI 行为契约，见 [UI 索引](../../spec/ui/README.md)）。
- [目录结构](../../spec/architecture/directory-structure.md)：若 `ui/files/src/view/git/setup/` 新增模块，按"模块名等于文件名"登记。
- 本目录 `README.md` 状态行；`docs/plans/README.md` 行。

全库验证（根 [README](../../../README.md)）：

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings
python3 scripts/test_client_daemon.py -- cargo test --workspace --all-targets --locked --offline -- --test-threads=1
```

## 原生验收清单

1. 非 Git 文件夹：面板引导，无 toast；切换工作区再回来，状态不闪错误。
2. 引导三/五步逐帧检查：主操作唯一、加载态禁止重复提交、字段校验发生在提交前。
3. 键盘：Tab 顺序 = 视觉顺序；Escape 关闭最上层表面；焦点回到触发器。
4. 双语：zh-CN / en-US 文本自然、无 `NotFound:` 泄漏、无 `…` 误用。
5. 减少动态效果偏好下无动画回退问题。
6. 可重复：初始化成功后反复打开/关闭抽屉，不重复触发探测风暴（观察 job 计数）。

## 回滚

- schema 28 一旦发布即无兼容窗口，回滚需 client 与 daemon 成对回退。
- `Init`/`Commit` 无撤销：回滚代码不回滚用户磁盘；任何"撤销创建"都不在本计划范围。
