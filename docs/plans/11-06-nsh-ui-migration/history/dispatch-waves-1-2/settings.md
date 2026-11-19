<!-- wave: 1 -->
# 页面计划：设置（全窗口设置，Modern C42–C46）

先读 [共同规则](../../dispatch/README.md)。i18n block 名：`settings`。

## 目标

把设置从当前"标题栏下的面板"做成 Modern 预览里的全窗口设置页：左侧分类导航，右侧内容列
（Modern 内容列宽、分组标题、说明文字），顶部标题与 Done／返回。只呈现真实可用的设置。

## 可改文件

- `crates/ui/ui-settings/src/view.rs` 与 `crates/ui/ui-settings/src/view/**`
  （`fonts`、`locale`、`panel`、`preset`、`syntax`，可新增子模块）
- `crates/ui/ui-settings/README.md`

只读参考：`crates/ui/ui-settings/src/{preferences,selection}.rs`（worker 与 selection 是唯一写入者，
不要改其行为）、`docs/previews/modern.html` 的设置部分。

## 要点

1. 页面结构：分类导航（外观／主题颜色、字体、代码高亮、语言），每项 `label_action` 加图标，
   选中态用配方自带的 selected；内容区一次显示一个分类，可滚动。分类 key 已有：
   `SettingsAppearance`、`SettingsThemeColors`、`SettingsFonts`、`SettingsCodeHighlighting`、
   `SettingsLanguage*`、`SettingsDone`、`SettingsReset`、`SettingsSearch*`。
2. 搜索：只有当你实现了真实的按分类／标签过滤时才放搜索框；否则不放。
3. 窗口材质、快捷键等没有产品化的项目**不出现**。
4. 保留现有行为：未保存状态、失败反馈与 Retry、立即生效提示、主题预览卡片、字体继承／重置。
5. `SettingsPanel` 现有公开方法（`new`、`panel`、`is_open`、`locale_preference`、`font_family`、
   `resolved_ui_font_family` 等）签名不变。若全窗口需要客户端隐藏工作区子树或调整标题栏，
   写进报告的集成需求（客户端当前在 `settings_open` 为真时隐藏工作区内容）。
6. 窄窗：分类导航变为上一级列表，选中分类后进入内容并提供返回，不用两栏硬挤。

crate：`octarium-ui-settings`。
