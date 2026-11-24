# Git 仓库引导：设计

[计划](README.md) · [实施与门禁](implement.md)

**状态：提案（待评审）。本文件描述目标契约，不代表已实施。**

## 1. 问题

用户在不是 Git 仓库的普通项目文件夹里打开 Git 面板，得到全局错误 toast：

```
no supported Git worktree at workspace root: fatal: not a git repository
(or any of the parent directories): .git
```

这条信息同时犯了四个错：

1. **把常态当故障**：没有 `.git` 是合法项目状态，不是读取失败。
2. **泄漏内部诊断**：`NotFound:` 前缀是 `BackendError` 的 `Display`，stderr 来自 Git，两者都不该是用户主文案。
3. **位置错误**：它进入窗口级 toast（`ui/files/src/view/git.rs:134` → `ui/files/src/view.rs:29`），脱离触发它的面板；每次刷新再弹一次。
4. **没有出路**：面板只读，控制器拒绝打开，应用内没有任何"创建仓库"能力。用户只能切到终端。

目标：**（a）** 没有仓库时面板显示引导而不是错误；**（b）** 在面板内完成 `init → 首个提交 →（可选）remote →（可选）工作树`；**（c）** 每步都有类型化状态，可解释、可重试、不误报。

## 2. 现状链路

| 层 | 位置 | 现状 |
| --- | --- | --- |
| 控制器 | `crates/git/src/lib.rs:324` `discover` | 任何非零退出都折叠成 `NotFound` + 原始 stderr；缺失 Git 可执行文件在 `crates/git/src/process.rs:215` 也是 `NotFound`。两者不可区分 |
| API | `crates/api/src/git.rs:10` `GitRepository` | 只有"仓库存在"这一种形态；不存在无法被观测，只能失败 |
| Daemon job | `apps/octarium-daemon/src/backend/git.rs:274` | 懒打开；失败只留下 `None` 槽（下次 job 会重试，job 路径本身没有负缓存） |
| Daemon 观察 | `apps/octarium-daemon/src/backend/git/overview.rs:143` | 打开失败被缓存进该 root 的 `Source`，对所有订阅者持续失败，直到最后一个订阅者释放 |
| 流 | `apps/octarium-daemon/src/ipc/streams/git_overview.rs:258` | 失败以终止 `Resync{reason}` 下发；客户端变成 `RemoteError::Closed(reason)`，错误码丢失 |
| Client | `apps/octarium-client/src/runtime/files/git.rs:64` | 把错误文本写进 `GitView.overview_error` / `error` 两个无类型字符串 |
| 面板 | `ui/files/src/view/git.rs:134` | `observe_error` 把所有 `overview_error`/`error` 送全局 toast |
| 面板正文 | `ui/files/src/view/git.rs:196` | 只有"加载中 / 状态 / 历史"；没有缺失分支 |
| 文案 | `ui/i18n/locales/*.ftl` | 无相关 key；当前是 verbatim 显示后端字符串 |
| 反例（可复用） | `apps/octarium-client/src/runtime/files/git.rs:186` `probe_git_summary` | 侧栏摘要用 `Option` 安静表达"没有 Git"，`sidebar/presentation.rs:311` 显示 `–`。同一事实在应用里已有两套表达 |

结论：问题不在文案，而在**模型**。缺的是"仓库是否存在"这个值，以及由此派生的动作。改文案只能掩盖第 1、2 条。

## 3. 设计原则

- **缺席是状态，失败是错误**。只有无法引导的失败才允许 toast。
- **类型化原因，不传 stderr 给人看**。stderr 只进可展开的详情。
- **单一权威**：仓库是否存在由 daemon 探测，面板提问，不在 UI 进程里跑 Git。客户端现有 `probe_git_summary` 仅保留为侧栏展示提示，不作授权。
- **一步一个动作**：每个引导步骤只有一个主操作，可选步骤可跳过；不把四件事塞进一个"一键初始化"。
- **不写全局配置、不隐式联网、不强制**：沿用既有 `octarium-git` 的 refuse-instead-of-force 边界。

## 4. 契约扩展

### 4.1 仓库状态（`crates/api/src/git.rs`）

```rust
pub enum GitRepositoryState {
    Repository(GitRepository),
    /// 没有 .git，且父目录链上也没有（Git 自己已确认过）。
    Absent { root: PathBuf },
    /// 有 .git 但不能作为工作区控制器使用。
    Unusable { root: PathBuf, reason: GitUnusable },
}

pub enum GitUnusable {
    BareRepository,
    /// 例如 worktree 元数据损坏、format version 高于本机 Git。
    Metadata,
    OutsideWorktreeRoot,
}

pub struct GitProbe {
    /// None when the installed tool cannot answer; `tool` explains why.
    pub state: Option<GitRepositoryState>,
    pub tool: GitTool,
    /// 只读读取，取 `git config --get user.name/user.email`（local 优先，其次 global）。
    pub identity: Option<GitIdentity>,
    /// `init.defaultBranch`，缺省回落 `main`。
    pub default_branch: String,
}

pub enum GitTool {
    Available { version: String },
    Missing,
    TooOld { version: String, requirement: &'static str },
}
```

`GitTool::Missing` 和 `TooOld` 也必须以**成功探测**返回：安装 Git 属于宿主环境问题，同样需要引导文案（"需要 Git ≥ 2.42"），并且不能与"仓库缺失"混为一谈。

### 4.2 新 mutation（`crates/api/src/git.rs:240` 之后追加）

```rust
/// 只在 root 内创建 .git；父目录链已有仓库时拒绝。
Init {
    initial_branch: String,
    /// 仅在本地配置尚未设置时写入 `--local`，从不覆盖已有值。
    identity: Option<GitIdentity>,
},
/// 提交当前 index（不隐式 stage、不 --all、不 --amend）。
Commit { message: String },
/// 只写配置，不 fetch、不校验可达性。
AddRemote { name: String, url: String },
/// repo 已存在但缺少身份时使用；作用域仅 Local。
SetIdentity { identity: GitIdentity },
```

`Commit` 不接收 pathspec：暂存语义继续由既有 `Stage` 独占，避免一个 mutation 有两种含义。面板在提交前先 `Stage` 显式路径，再 `Commit`。index 为空时由面板禁用按钮，控制器再拒绝一次（`Rejected`，文案"没有可提交的更改"）。

`Init` 的 identity 用 `git config --local` 写入，不写 global；`Commit` 不再需要 `-c user.name/-c user.email`。这样从面板创建过的仓库对命令行工具同样可用——这是用户对"创建仓库"的合理预期。

### 4.3 探测入口

`octarium-git` 增加与 `GitController` 无关的静态探测（不分配 service、不做 Busy 准入）：

```rust
impl GitController {
    pub fn probe(
        root: impl AsRef<Path>,
        options: GitOptions,
        cancel: &GitCancellation,
    ) -> Result<GitProbe, BackendError>;
}
```

探测只读、可重复、无副作用，顺序为：`--version` → `rev-parse --is-inside-work-tree` → `--is-bare-repository` → `config --get`。真实失败（超时、输出超限、root 不存在）才返回 `Err`。

## 5. Wire 与 daemon 生命周期

1. `WireGitOperation` 增加 `Probe`；`WireGitResult` 增加 `Probe(WireGitProbe)`。探测仍走既有 job 预留/取消路径（`apps/octarium-daemon/src/backend/git.rs:69,274`），因此取消与 origin 归属无需新增机制。
2. 实时观察载荷改为状态联合：

```rust
pub enum WireGitOverview {
    Repository(WireGitOverviewData),
    Absent { root: WirePath },
    Unusable { root: WirePath, reason: WireGitUnusable },
    Unavailable { tool: WireGitTool },
}
```

3. `overview.rs`：`Source::start()` 的 `Absent`/`Unusable` 成为**正常值**并参与缓存；`Active::Err` 只保留给真实读取失败。缺席结果无需负缓存策略——探测本身是两次廉价子进程。
4. `ipc/streams/git_overview.rs`：只在真实失败或源被替换时下发 `Resync`。缺席下发一次状态值。
5. **失效**：新增 `Pool::invalidate(root)`；`Init` 成功后调用它。源被移出池并被唤醒，缺席源会把下次采样提前到当前时刻重新探测，因此在线订阅者无需重开即可看到新仓库（实施时确认这条路径已足够，未引入额外的客户端代次递增）。
6. 观测身份：已有仓库沿用 `service + workspace + repository + revision`。缺席态没有 controller，因此也没有 `ServiceId`；标识为 `workspace + root + source_revision`，其中 revision 由该 root 的观察源自己递增（与 `DirectoryIdentity` 校验一起变化）。它仍受 `WorkspaceKey` 授权，不引入新路径权限；把缺席包成"有 service 的观察"会伪造一个不存在的 controller 实例。

## 6. 客户端状态机

`ui/files/src/git/reader.rs:40` 的 `GitView` 用两个无类型字符串表达失败。替换为：

```rust
pub enum GitPresence {
    Unknown,                              // 尚无需求
    Repository,
    Absent { root: PathBuf },             // 可引导
    Unusable { reason: GitUnusable },     // 只解释，不引导（或有限引导）
    Unavailable { code: ErrorCode },      // 传输/工具失败：行内重试，用户动作失败才 toast
}

pub struct GitSetup {
    pub step: SetupStep,
    pub draft: SetupDraft,                // branch / message / identity / remote / worktree 路径
    pub busy: Option<SetupStep>,
    pub refusal: Option<(SetupStep, String)>,
    pub diagnostics: Option<String>,      // 原始 detail，仅展开时显示
}

pub enum SetupStep { Init, Identity, FirstCommit, Remote, Worktree }
```

规则：

- 步骤由**事实推导**，不存"用户看过引导"标记：`tool` 不可用 → 只显示环境说明；`Absent` → `Init`；`Init` 后 `identity == None` → `Identity`；`status.paths` 非空 → `FirstCommit`；存在 HEAD → `Worktree`；`remotes` 为空 → `Remote`。
- `GitIntent` 增加 `Probe` 与 `Setup(SetupIntent)`，复用 reader 的单在途、取消与 scope 校验（`ui/files/src/git/reader.rs:245`）。
- **scope 在缺席态也必须存在**：`GitScope` 只依赖 `workspace/request/incarnation`，与仓库无关。这修掉当前 `ui/files/src/view/git.rs:151` "无 scope 时刷新禁用"的死角。
- 面板不再把 `presence != Repository` 的文本交给 `observe_error`。

## 7. 面板交互规格

工具栏：读状态时禁用刷新；右侧 `…` 菜单提供"复制诊断"。原 `ShellReadOnly` 标签在引导态下不再成立，改为 `GitLocal`（"本地"）。

正文（`ui/files/src/view/git.rs:196` 处分支）：

| presence | 正文 |
| --- | --- |
| `Unknown` / 加载中 | 现有 `GitLoading` |
| `Repository` | 现有状态 + 历史（不变） |
| `Absent` | 引导卡片，见下 |
| `Unusable(BareRepository)` | 标题"这是 bare 仓库"，说明其不能作为工作区，无主操作 |
| `Unusable(Metadata)` / `Unavailable(Unsupported)` | 标题"需要更新的 Git"，列出最低版本，主操作=重新检测 |
| `Unavailable(other)` | "暂时无法读取 Git 状态" + 重试 + 展开详情 |

`Absent` 引导（按序出现，完成一步才显示下一步）：

1. **创建仓库**：分支字段（默认 `default_branch`），主操作"创建仓库"。
2. **提交身份**（仅当 `identity == None`）：姓名/邮箱，主操作"保存到本仓库"；说明"只写入此仓库的 `--local` 配置"。
3. **首次提交**：消息字段（默认 `Initial commit`）；若工作区为空则只显示"没有可提交的文件"，主操作禁用。提交前内部执行 `Stage(全部已列变更)` → `Commit`。
4. **Remote（可选）**：名称（默认 `origin`）、URL，主操作"添加"，ghost"稍后"仅收起卡片。
5. **工作树（可选）**：目标路径（默认 `../<仓库名>-<分支>`，必须是尚不存在的绝对路径）、分支名（默认新分支）、起点（默认 HEAD）；主操作"创建工作树"。成功后出现次操作"打开为工作区"，走既有项目注册流程（`apps/octarium-client/src/runtime/workspace.rs:931`）后打开 workspace draft。**创建与打开是两件事**：打开失败不回滚创建，各自报各自的结果。

文案约束：主行是用户语言（"此文件夹还不是 Git 仓库"），stderr 只在"详情"里，等宽、可复制。所有 key 进 `ui/i18n/src/message.rs` 与两份 `.ftl`，遵守 [i18n key 契约](../../spec/ui/i18n-key-contract.md)。

判据（[DESIGN](../../../DESIGN.md) §7）：每个控件具备静止/悬停/按下/聚焦/选中/禁用/加载/失败表现；错误说明"发生了什么 + 怎么恢复"；键盘路径与视觉顺序一致；创建类操作用结果动词，不添加省略号。

## 8. 状态映射

| 后端结果 | presence | 正文 | toast |
| --- | --- | --- | --- |
| `NotFound` "not a git repository" | `Absent` | 引导 | 否 |
| `NotFound` "workspace is outside discovered Git worktree" | `Unusable(OutsideWorktreeRoot)` | 解释 + 详情 | 否 |
| `NotFound` "Git executable unavailable" | `Unavailable` | 安装说明，无重试主操作 | 用户动作时 |
| `Unsupported` 版本/能力不足 | `Unavailable(tool)` | 最低版本 + 重新检测 | 否 |
| `InvalidInput`/`Rejected`（引导步骤内） | 保留当前 step | 字段旁 | 否 |
| `Busy`/`QueueFull`/`DeadlineExceeded`/`Cancelled` | 保留当前 presence | 行内重试行 | 用户动作时 |
| `ChangedDuringOperation`/`StaleService` | 静默重新探测 | — | 否 |
| 其它读取失败 | `Unavailable` | 重试 + 详情 | 用户动作时 |

"用户动作时"指由按钮触发；后台轮询或自动刷新失败一律不上浮 toast。

## 9. 安全与边界

- `Init` 在 root 内执行；root 已 canonicalize。父目录链已是仓库时拒绝（不造嵌套仓库）。
- 拒绝 bare 仓库、`.git` 已存在但不可用、目标为工作区之外的工作树路径。全部沿用既有路径校验（`crates/git/src/mutation.rs`）。
- `Commit` 不 wrapper hook：控制器已用 `core.hooksPath=/dev/null` 关闭 hooks（`crates/git/src/process.rs:183`），因此引导提交不会触发仓库自带钩子。
- 只写本地配置；不读写凭据，不 fetch/push/pull，不做可达性校验。URL 只做语法与"名称未被占用"校验。
- 非事务：`Init` 可能在失败前已创建 `.git`。不自动回滚、不删除；重新探测显示真实状态并继续引导。
- Unix-only 维持现状；远端 workspace 走同一 job 通道，无需特殊分支（客户端 `maybe_probe_workspace_git` 仍只对本地 daemon 跑侧栏摘要，展示提示不等于授权）。

## 10. 非目标

不做：graph 分页、自动刷新策略调整、push/pull/fetch、凭据存储、`--amend`/`--force`/`reset`/`clean`、批量提交策略、在 UI 进程执行安装级 Git、把工作树创建与 workspace 注册合并成一次事务、跨仓库批量初始化。

## 11. 风险与待确认

1. **wire schema 27 → 28**：`MIN_WIRE_SCHEMA_VERSION == WIRE_SCHEMA_VERSION`（`crates/wire/src/lib.rs:53,74`），因此本次必须成对升级并在同一提交内切换，没有兼容窗口。建议只在 P0 做一次 bump。
2. **既有测试是当前契约**：`ui/files/src/view/git/tests/authority.rs:71` 断言该 `NotFound` 文本会 verbatim 进 toast。本设计**有意推翻**它，需在 P0 改写为"不进 toast、进正文"。
3. **工作树与首次提交**：Git ≥ 2.42 允许在无提交的仓库上创建 orphan 工作树，旧版本直接拒绝（同一功能在不同版本行为不同）。建议控制器统一拒绝 unborn HEAD 上的 `AddWorktree`，面板据此把工作树卡片放在首次提交之后——这样文案与行为跨版本一致，也避免"分支没有任何提交"的解释成本。
4. **工作树目标路径输入**：`AddWorktree` 要求"尚不存在的绝对路径"，系统目录选择器难以表达"新建"。首选文本字段 + 同级目录默认值；如需选择器则接受"选择父目录 + 名称"。
5. **侧栏是否提示"未初始化 Git"**：本设计主张不加 badge，Git 抽屉是唯一入口，避免把可选能力做成常驻噪音。若产品要求可见性，再单独评估。
6. **`SetIdentity` 是否需要独立 mutation**：`Init` 已覆盖"应用内创建"；仅当用户把外部创建、缺身份的仓库拖进来时才需要。建议 P2 实现，P0/P1 不阻塞。
