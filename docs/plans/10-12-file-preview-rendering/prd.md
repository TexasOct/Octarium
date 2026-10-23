# 共享草稿的 Markdown 与 Mermaid 文件预览

## Goal

让用户直接预览当前未保存的 Markdown / Mermaid 文件，并在同页回到原有编辑状态继续修改。

## Source Requirements

父任务 [PRD](../10-12-file-preview-git/prd.md) 的 R2 为共同需求来源；本子任务覆盖 AC3、AC4、AC8、AC13、AC14，并为 AC17 提供预览侧证据。

## Requirements

- 同一文件页签提供源码 / 预览模式，读取同一份未保存草稿。
- 切换模式保留文本、撤销、光标、选择和滚动，不重建编辑器。
- 首批支持 Markdown 表格、本地图片、工作区相对文件链接及 Mermaid fence；独立 Mermaid 文件也可预览。
- 渲染离线可用，使用现成原生 Mermaid 渲染器；首批验收流程图、时序图、类图、状态图和 ER 图。
- 接受已确认的原生 / 官方 Mermaid 差异；其他图表类型逐项验证后开放，不支持输入显示原始源码与诊断。
- 自动刷新当前草稿；当前错误可见，保留的旧结果有明确旧内容标记。
- 旧渲染任务不能覆盖新草稿或其他工作区的文件。
- 首次打开默认源码；逐文件记住模式，在切换页签 / 工作区和重启后恢复。
- 会话 Markdown 保持其已有渲染、源码选择、Copy、滚动与字面回退行为。

## Acceptance Criteria

- [ ] P1 / AC3：修改未保存草稿后预览正确；反复切换不丢失撤销、光标和原始源码。
- [ ] P2 / AC4, AC14：五类 Mermaid 在独立文件与 Markdown fence 中实际渲染；表格正常显示。
- [ ] P3 / AC8：断网仍可渲染本地内容、图片并打开含相对链接的文件；错误与旧结果可辨认。
- [ ] P4 / AC13：初始源码默认值及逐文件模式恢复在页签、工作区、重启中生效。
- [ ] P5 / AC17 contribution：快速编辑 / 外观更新 / 工作区切换后的旧结果被拒绝，现有会话 Markdown 回归继续通过。

## Scope and Dependencies

- 依赖 [已归档语言资源子任务](../archive/2026-10/10-12-file-language-resources/prd.md) 的稳定资源与样式接口；本任务正在实现，前置归档不等于预览已通过验收。
- 数学公式、网络图片自动加载、其他 DSL、会话图表渲染及官方 Mermaid 完整兼容不属于本批。

## Implementation progress — 2026-10-22

- 已接入 Markdown 文件（`.md`、`.markdown`、`.mdown`、`.mkd`，扩展名大小写不敏感）的源码 / 预览切换，默认源码。预览复用 `minipi-text-ui`，读取保留编辑器中的未保存草稿；切换不替换文本或重建编辑器。
- 预览使用独立焦点，隐藏源码期间不接收文本输入或源码查找 / 替换；返回源码恢复编辑器焦点。缓存仅在需要预览时物化，并在用户修改及 policy 文本替换时失效。
- 已新增并通过 GPUI 窗口回归 `markdown_preview_retains_live_draft_selection_scroll_and_undo`，覆盖未保存草稿、Markdown 标题、反复切换、编辑器身份、选区、滚动、撤销和预览期间 reload。Files UI 44 项、Text UI 126 项、国际化 17 项库测试全部通过（187 项）。测试命令：`cargo test -p minipi-files-ui -p minipi-text-ui -p minipi-i18n --lib --no-fail-fast --locked --offline -j1 -- --test-threads=1`。
- 验证使用基于 `b2e23ce` 的临时 worktree，仅复制本轮修改文件，并隔离构建目录，避免主工作区其他并发任务的源码 / 构建产物影响结果。已复制的八个源码 / manifest / lock 文件与主工作区逐字节一致；不将隔离结果视为含其他并发修改的主工作区整体通过。
- 同一隔离源码通过 `cargo fmt --all -- --check`、`cargo check --workspace --all-targets --locked --offline -j1`，以及三个受影响包的 `cargo clippy ... --all-targets --all-features --locked --offline -j1 -- -D warnings`。这是 GPUI 虚拟窗口证据，尚未覆盖原生桌面交互验收。
- 这只是 P1 的基础实现，P1–P5 暂不勾选。Mermaid 实际渲染、本地图片、相对文件链接 host、错误 / 旧结果标记、逐文件模式持久化，以及异步渲染过期结果拒绝仍待后续实现与验收。会话 Markdown 的原有图片 / Mermaid 字面回退策略保持不变。
