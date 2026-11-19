<!-- wave: 1 -->
# 页面计划：Git（辅助卡片的 Git 段，只读）

先读 [共同规则](../../dispatch/README.md)。i18n block 名：`git`。

## 目标

让辅助卡片的 Git 段符合 Modern 预览：工具行、按 Staged／Unstaged／Conflicts 分组并带计数的
变更列表、状态与空状态，以及已有的提交 diff 阅读。保持**只读**。

## 可改文件

- `crates/ui/ui-files/src/view/git.rs`，可新增 `crates/ui/ui-files/src/view/git/` 子模块
- `crates/ui/ui-files/README.md` 中 Git 视图相关段落

不要改 `view.rs`、`view/files.rs`、`view/editor.rs`（编辑器 agent 负责），也不要改
`git/reader.rs`（只读 owner：只支持 Observe／CommitChanges／CommitDiff）。

## 要点

1. 工具行：把当前硬编码的 "Read only" 换成 i18n（可用已有的 `MessageId::ShellReadOnly`），
   刷新用 `icon_action("refresh-cw")`，无障碍名 `GitRefresh`。
2. 分组标题用 `GitStaged`／`GitUnstaged`／`GitConflicts`（带 `$count`）；行显示路径
   （目录弱化、文件名强调）与状态字母／图标，不只靠颜色。
3. 状态：`GitLoading`、`GitNotRepository`、`GitStale`、`GitClean` 用 `style::empty_state`
   或安静的状态行；`GitDiskOnly` 作为说明文字。
4. **不出现** Stage／Unstage／Commit 按钮：reader 不支持写操作，放了就是假入口。
5. `git_panel(...)` 现有签名不变；新增需求写进报告。

crate：`octarium-ui-files`（与编辑器 agent 同 crate，`cargo` 会互相等锁，属正常现象）。
