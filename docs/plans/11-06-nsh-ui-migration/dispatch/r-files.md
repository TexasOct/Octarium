<!-- wave: 4 -->
# 重构计划：文件（检查器文件树、文件标签内容）与 Git 段

> 状态：**历史**任务底稿。继续执行先读 [当前派发导航](README.md)，重新绑定当前 owner、API、授权与验收；下文不是新的完成声明。

先读 [共同规则](README.md)、[目标层级](hierarchy.md) 与 `dispatch/reports/r-foundation.md`。
i18n block 名：`r-files`。

## 可改文件

- `crates/ui-files/src/view.rs`（`FilesModel` 只可新增带默认实现的方法）、`crates/ui-files/src/view/**`、
  `crates/ui-files/README.md`

行为 owner（`browser.rs`、`editor.rs`、`editor/**`、`git/**`）只读。

## 任务

1. **文件标签内容**（C35–C37，对照预览 `template#scene-files`）：新增 `pub fn editor_body(...)`——
   不含页头与标题（标签在 PaneHeader），自上而下：FileMode 条（源文件／预览分段 + 右侧状态：保存状态或
   只读）、源码（行号、等宽）或预览（阅读宽度）、页脚（语言 · 编码）。保存、冲突、删除等提示与动作保持
   现有流程，放在 FileMode 条右侧或内容上方。保留 `editor_panel` 不动，供第 5 波切换前使用。
   另提供 `editor_tab_label` 与 `FileTabLabel` 给 PaneHeader 显示文件名与脏标记。
   确切签名见 [constraints.md §3.3](constraints.md)。
2. **检查器文件树**（C34）：`files_panel` 只做 InspectorBody：行高约 34pt、悬停浅底、选中 inset 底，
   文件夹折叠箭头与图标；点击文件调用已有 `open` 回调（第 5 波把它接到"打开文件标签"）。
3. **Git 段**（C60–C63 样式，只读）：工具行（模式说明 + 刷新），分组标题带计数，变更行状态字母 + 文件名；
   无暂存／提交按钮。

验证：`cargo ck -p octarium-ui-files`、clippy、`cargo nextest run -p octarium-ui-files --lib`。
