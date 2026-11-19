<!-- wave: 1 -->
# 页面计划：工作区编辑器（文件树 + 编辑器 + 预览）

先读 [共同规则](../../dispatch/README.md)。i18n block 名：`editor`。

## 目标

让 Editor 页面（标题栏 `code` 图标进入）和辅助卡片里的 Files 段符合 Modern 预览：
带图标的文件树、编辑器头部（路径面包屑、保存状态、Source／Preview 切换）、无文件时的空状态。

## 可改文件

- `crates/ui/ui-files/src/view.rs`（`FilesModel` trait：只可**新增**方法，且新增方法要有默认实现，
  因为客户端的 `Model` 实现了它）
- `crates/ui/ui-files/src/view/files.rs`、`crates/ui/ui-files/src/view/editor.rs`，可新增
  `view/` 下的子模块
- `crates/ui/ui-files/README.md`

不要改 `view/git.rs`（Git 页 agent 负责）、`browser.rs`、`editor.rs`、`editor/**`、
`git/**`（行为 owner）。

## 要点

1. 文件树行：文件夹 `folder`／`folder-open` 加 `chevron-right`／`chevron-down`，文件 `file`
   或 `file-text`；缩进按层级；选中行同侧栏样式（悬停底、选中底、不位移）。加载中、空文件夹、
   读取失败用已有 key（`FileLoadingFolder`、`FileEmptyFolder`、`FileFolderUnreadable` 等）。
   `crates/ui/ui-files/resources/atom-material-icons/` 有文件类型图标，但守卫只接受 ui-theme 图标族；
   要用它们，写进报告，不要自行接入。
2. 编辑器头部：路径（目录弱化、文件名强调）、状态文本（`FileStatus*`）、Save（真实保存动作）、
   Source／Preview 切换（`FileShowSource`／`FileShowPreview`，`icon_action` + selected）、Close。
3. 无打开文件时用 `style::empty_state`；冲突／删除／关闭提示保留现有确认流程（`FileConflictPrompt` 等）。
4. `files_panel(...)`、`editor_panel(...)` 现有签名不变；需要新参数时新增函数，并写进集成需求。
5. 语法高亮继续经 `ui-syntax`（`follow_syntax`），不另造高亮路径。

crate：`octarium-ui-files`（与 Git agent 同 crate，`cargo` 会互相等锁，属正常现象）。
