# 交付证据（P0 / P1）

[计划](README.md) · [设计](design.md) · [实施与门禁](implement.md)

本页记录本次工作树上的实际执行结果，不是验收结论；原生交互未验收。

## 已落地

| 能力 | 位置 |
| --- | --- |
| 缺席/不可用/工具缺失作为值 | `crates/api/src/git.rs`（`GitRepositoryState`/`GitTool`/`GitProbe`） |
| 探测与创建 | `crates/git/src/lib.rs`（`GitController::probe`/`init`）、`crates/git/src/process.rs`（`PRELUDE`、`run_unprefixed`） |
| 只提交索引 | `crates/git/src/mutation.rs`（`Commit`、`SetIdentity`） |
| 协议 | `crates/wire/src/git.rs`（`Probe`/`Init`/`Probe`/`Initialized`、`WireGitProbe`）、`crates/wire/src/observe/resources.rs`（`WireGitOverview` 联合）；schema 27 → 28 |
| 缺席观察与失效 | `apps/octarium-daemon/src/backend/git/overview.rs`（`Active::{Repository,Absent}`、`Pool::invalidate`）、`apps/octarium-daemon/src/backend/git.rs`（`Probe`/`Init` 分派） |
| 面板状态与卡片 | `ui/files/src/git/reader.rs`（`GitPresence`、`setup_step`）、`ui/files/src/git/setup.rs`、`ui/files/src/view/git/start.rs` |
| toast 收口 | `ui/files/src/view/git.rs`（只有 `Failed` 与历史读取失败上浮） |
| 文案 | `ui/i18n/src/message.rs` 与两份 `.ftl`（26 个新 key） |

## 实施中发现的两处设计修正

1. `GitProbe.state` 必须为 `Option`：工具缺失时无法判断仓库，`GitTool` 才能解释原因。
2. `crates/wire/src/observe.rs` 的"同一条流不得换主体"检查必须允许**存在性转换**：否则 Absent → Repository 的更新会被拒，源失效后永远推不出新状态。现规则为：仅在两侧都解析出仓库（或都带根路径）且不一致时要求重开。已由 `git_overview_rejects_linked_worktree_swap_and_mismatched_query_scope` 与端到端用例共同覆盖。

## 执行结果

```
cargo nextest run -p octarium-git -p octarium-wire            # 156 passed
cargo nextest run -p octarium-daemon --no-fail-fast           # 185 passed / 1 failed (既有)
cargo nextest run -p octarium-ui-files --no-fail-fast         # 118 passed / 3 failed (既有)
cargo test -p octarium-git --doc                              # ok
python3 scripts/test_client_daemon.py -- cargo test -p octarium-client --lib -- git --test-threads=1
                                                              # 6 passed
```

新增用例：

- `crates/git/tests/git_controller/onboarding.rs`：缺席/裸仓库/损坏 `.git`/工具缺失/工具过旧探测；`init` 分支与本地身份、拒绝嵌套仓库与非法分支；`commit` 只取索引、空索引拒绝、hook 不执行。
- `apps/octarium-daemon/.../overview/tests.rs`：无仓库根返回缺席并在外部 `git init` 后自动提升；`Pool::invalidate` 让在线源立即重新探测。
- `crates/wire/src/git.rs` 测试：四种 presence 状态与缺席 overview 的枚举往返。
- `apps/octarium-client/src/runtime/tests.rs::git_onboarding_creates_a_repository_from_absence_without_reopening`：端到端（缺席 → 探测 → 创建 → 新文件 → 首次提交 → 身份覆盖被拒），全程不重开面板。
- `ui/files`：缺席面板渲染但不进 toast；创建按钮派发 `Init`；unborn 仓库显示首次提交卡片并按展示路径提交。

## P2 增量（独立 worktree 分支 `feat/git-worktree-onboarding`）

- 卡片：`SetupStep::Worktree` 在"已有提交且尚未存在链接工作树"时出现，目标路径由已解析的仓库根推导为同级 `<repo>-<branch>`，分支默认 `<repo>-wt`；主操作派发既有 `GitMutation::AddWorktree { NewBranch }`，"稍后"只收起卡片（`GitAction::DismissSetup`，本地处理不发任务）。
- 消失条件基于事实：一旦快照里出现非 main 工作树，卡片不再渲染。
- 用例：`ui/files view::git::tests::onboarding_offers_a_linked_worktree_only_until_one_exists`。
- 打开为工作区：`ui/files` 定义宿主上下文 `GitWorkspaceOpen`，client 在 Git 抽屉挂载处 `provide_context`（`ViewState::git_workspace_callback` → 既有 `register_project`）；卡片显示实际创建的路径并提供主操作。未提供回调时不渲染该按钮。
- 视觉：引导分组改为单层扁平表面（`ColorRole::Inset` + `shape::CONTROL`，无描边），分组靠间距分隔，与面板其余次级内容一致。
- P3：`GitMutation::AddRemote { name, url }`（不 fetch、不校验可达性、重名由 Git 拒绝且不回退 `set-url`；名称/地址本地校验）；remote 卡片在"已有提交、无 remote"时出现，添加后按事实消失；两个可选步骤各自可"稍后"（`DismissSetup(step)`），跳过工作树不会吞掉 remote。
- 未做：remote 卡片的 UI 用例、诊断详情面的等宽/复制、原生走查。

## 已存在的失败（非本次改动）

- `octarium-daemon::backend::files::create::tests::captured_root_is_not_reacquired_and_directory_creation_remains_explicitly_unsupported`
- `ui/files::view::files::tests::{resources::repeated_row_context_openings…, root_refresh_button…, toolbar::explicit_toolbar_sort_menu…}`
- `cargo clippy --workspace -D warnings` 因 `crates/domain/src/session/projection/order.rs:761`（`box_collection`）在依赖处失败，未能对本轮改动跑通 lint。

这些位置本轮均未修改；工作树中它们伴随其他在途改动。
