# 子页面并发派发：共同规则

> 状态：历史迁移批次的派发提示词与报告，不是当前通用 NSH 构建指南。
> 下文保留当时的所有权、波次、`0.4.0` API 与验证范围；当前 workspace 为
> registry NSH `0.5.0`，源文件分组也已变化。复用任务前，按当前
> [NSH README](../../../../../apps/octarium-client/src/nsh/README.md)、crate README 和
> [UI 契约](../../../../spec/ui/README.md) 重新确定版本、路径、授权与验收。
> 仓库本地 GPUI skills 已移除，旧提示词的 skill 路径仅为历史依赖。
> 本轮整理不将这些批次提示词升级为新的产品交互设计规范。

每个页面一个 agent，可以同时运行。所有 agent 与主会话共享**同一个未提交的工作树**，
因此下面的所有权规则是硬约束，不是建议。各页面计划见同目录的 `<page>.md`，
当时的启动脚本 [dispatch.sh](dispatch.sh) 随本目录保留为历史材料，不作为当前批次启动入口。
下文共享脏工作树的并发规则也仅属历史；当前须遵守 [Wave 3–5 导航](../../dispatch/README.md) 的 writer 隔离边界。

计划分两波：第 1 波是页面（settings、editor、git、subagents、terminal、sessions、
conversation、composer），可同时运行；第 2 波只有 `integration`，在第 1 波全部结束后单独运行，
负责客户端集成文件与各报告的"集成需求"。计划首行的 `<!-- wave: N -->` 标出所属波次。

**按 Modern 预览重构**（`r-*` 计划）另有三波：第 3 波 `r-foundation`（主题层，单独）；第 4 波
`r-shell`、`r-transcript`、`r-composer`、`r-files`、`r-subagents`、`r-settings`、`r-terminal`（并行）；
第 5 波 `r-integration`（单独）。`r-*` 计划必须同时遵守 [目标层级](../../dispatch/hierarchy.md) 与
[样式与类型约束](../../dispatch/constraints.md)；三者冲突时：本 README 的所有权规则 > constraints.md > hierarchy.md。

NSH API 以源码为准（`~/.cargo/registry/src/*/nsh-core-0.4.0/`、`nsh-base-0.4.0/`）：
不要凭印象调用方法。已见过的误用：`ButtonElement` 没有 `.label(...)`（文字用 `.child(text(...))`，
无障碍名用 `.accessibility_label(...)`），`View` 没有 `.h_auto()`。

## 1. 开工前必读

1. 仓库根 `AGENTS.md`（模块名等于文件名；`#[path]` 只用于测试模块）。
2. 你负责的 crate 的 `README.md`（与 `Cargo.toml` 同目录）。
3. UI 契约：`docs/spec/ui/README.md`、`DESIGN.md`。当时引用的
   `.agents/skills/gpui-kit-design-guides/SKILL.md` 已移除，不是当前必读依赖。**视觉以 `docs/previews/modern.html` 为最高依据**：在其中找到你负责的页面，
   逐项对比当前实现。
4. 样式只从 `octarium_ui_theme::style` 取：`ModernStyled`（`modern_type`/`modern_secondary`/
   `modern_pane`/`modern_inset`/`modern_reading`）、`color(ColorRole)`、`space`/`shape`/
   `dimension`/`typography`，以及配方 `icon(name)`、`icon_action(name)`、`label_action(name)`、
   `empty_state(icon, title, detail)`、`row()`、`action()`、`primary_action()`。
   不写 raw 颜色、圆角或间距数值；需要新的公共配方时写进报告，不要改 `ui-theme`。
5. 图标名必须是 `crates/ui/ui-theme/resources/icons/` 下已有文件的 stem；守卫测试会扫描
   `icon("…")`／`icon_action("…")`／`label_action("…")` 字面量。

## 2. 文件所有权（硬约束）

- **只改**你的计划里"可改文件"列出的文件，以及在其目录下新增的子模块文件。
- **不得修改**：`apps/octarium-client/**` 中你的计划没有点名的文件（`app.rs`、`layout.rs`、
  `state.rs`、`connection.rs`、`model.rs` 等集成文件只归 `integration` 计划）、`crates/ui/ui-theme/**`、
  `Cargo.toml`／`Cargo.lock`、其他页面的文件、任何 `README.md` 以外的文档
  （你自己 crate 的 README 可以更新）。
- 不得改变本 crate 中已被其他 crate 调用的 `pub` 签名。需要新能力就**新增** API；
  确实需要客户端改接线时，写进报告的"集成需求"一节，由主会话接入。
- 不执行任何 git 写操作（不 add、commit、stash、checkout、reset、restore）。
  不删除你没有创建的文件。

## 3. i18n（所有用户可见文案）

**唯一获准的 manifest 改动**：你的 crate 没有 `octarium-i18n` 依赖时，可以做且只做这两处：

1. 在你的 crate 的 `Cargo.toml` 的 `[dependencies]` 加一行 `octarium-i18n.workspace = true`
   （按已有的字母序与对齐）；
2. 在 `apps/octarium-client/tests/ui_architecture.rs` 的依赖允许列表中，给你的 crate 那一项加
   `"octarium-i18n"`（编辑前重新读取该文件，只做这一处插入）。

不要另造文案枚举代替 `MessageId`；已经造了的，改回 `MessageId`。

用户可见文案和无障碍名称一律走 `octarium_i18n::message::MessageId`，不写英文字面量。
先复用已有 key（`crates/i18n/locales/en-US.ftl` 里搜）。需要新增时：

- `crates/i18n/src/message.rs`：只在 `// dispatch:<page> begin` 与 `// dispatch:<page> end`
  两行之间加变体。
- `crates/i18n/locales/en-US.ftl` 与 `zh-CN.ftl`：只在各自的 `## dispatch:<page> begin`／
  `## dispatch:<page> end` 之间加同名 key。key 由变体名转换而来：`GitReadOnlyHint` → `git-read-only-hint`。
  两种语言都必须给出，参数名一致。
- 这三个文件同时被多个 agent 编辑：**每次编辑前重新读取文件**，一次只做一处小插入，
  不要整文件重写，不要格式化这三个文件。

## 4. 产品规则

- 不放假入口：没有后端能力的按钮、搜索框、开关不出现；不做演示数据。
- 状态不能只靠颜色：成功／警告／错误要有文字或图标。
- 原始回执、请求 custody、no-replay 规则保持不变；视图只读模型、提交意图。
- 组合输入（IME）期间禁用会改变选择或焦点的动作，沿用现有 `disabled` 条件。

## 5. 验证（只跑你自己的 crate）

```sh
cargo ck -p <crate>
cargo clippy -p <crate> --all-targets -- -D warnings
cargo nextest run -p <crate> --lib
cargo fmt -p <crate>          # 只格式化你的 crate
```

改过 i18n 时另跑 `cargo nextest run -p octarium-i18n --lib`。其他 agent 并发编辑可能让
别的 crate 暂时编译失败：只要失败不在你的文件里，记录下来，不要去修。

## 6. 报告

完成后写 `docs/plans/11-06-nsh-ui-migration/dispatch/reports/<page>.md`（中文）：

1. 改了什么（按文件）、对照 modern.html 已对齐的项与未对齐的项及原因；
2. 新增的 i18n key；
3. 集成需求（客户端需要怎么接线，给出函数签名）；
4. 验证命令与真实结果（失败就贴输出，不要写"应该能过"）；
5. 需要原生窗口检查的点。
