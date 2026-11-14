<!-- wave: 4 -->
# 重构计划：整窗设置（C42–C52）

> 状态：**历史**任务底稿。继续执行先读 [当前派发导航](README.md)，重新绑定当前 owner、API、授权与验收；下文不是新的完成声明。

先读 [共同规则](README.md)、[目标层级](hierarchy.md) 与 `dispatch/reports/r-foundation.md`。
i18n block 名：`r-settings`。

## 可改文件

- `crates/ui-settings/src/view.rs` 与 `view/**`、`crates/ui-settings/README.md`；按 README §3 的例外为
  `ui-settings` 加 `octarium-i18n`，并把第 1 波自造的 `SettingsText` 换回 `MessageId`

`preferences.rs`、`selection.rs` 只读（唯一写入者）。

## 任务（对照预览 `#settings-sidebar` 与 `#settings-page`）

1. 拆成外壳可分别挂载的三部分，全部新增 `pub` 方法（`panel()` 暂时保留）：
   - `SettingsPanel::sidebar()`：标题"设置"、搜索（只过滤分类名，C43）、分组导航（界面：外观／字体／代码高亮；
     另一组：语言）、底部"返回工作区"（关闭设置）。
   - `SettingsPanel::page()`：单滚动区、内容 ≤ 720pt（48rem）、分类介绍、分组与行（C45/C46，无横线）、
     本页恢复默认（C52）。
   - `SettingsPanel::title() -> Memo<MessageId>`：当前分类标题的 key，标题栏面包屑按当前语言渲染。
   确切签名见 [constraints.md §3.2](constraints.md)。
2. 外观 C47：三张模式卡（浅／深／系统）选中带勾；预设色板若已有则保留。字体 C48、代码高亮 C49/C50 保持现有行为。
3. 若可在不改 worker 的前提下提交外观选择，新增 `SettingsPanel::toggle_dark()`（浅↔深的显式选择）与
   `is_dark() -> Memo<bool>`，供标题栏主题按钮使用；做不到就写进报告。
4. 不出现预览专有项（界面字号、窗口材质、减少动态效果、阅读页、快捷键页）。

验证：`cargo ck -p octarium-ui-settings`、clippy、`cargo nextest run -p octarium-ui-settings --lib`。
