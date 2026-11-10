# UI、内容呈现与资源契约

[规范总览](../README.md) · [NSH 实现](../../../apps/octarium-client/src/nsh/README.md) · [Surfaces owners](../../code-index/surfaces/README.md) · [项目设计](../../../DESIGN.md)

UI 方向是 **Modern + NSH**：一个 Rust 客户端，一套设计取值，跨桌面／平板／手机。
本轮迭代把已采用的 Modern 规则从[迁移计划](../../plans/11-06-nsh-ui-migration/design.md)
提升为规范，并退役只描述 GPUI 控件包的章节。

## 当前契约

| 契约 | 约束什么 | 唯一取值来源 |
| --- | --- | --- |
| [Modern visual contract](ui-style-system.md) | 颜色角色、字号／行高、间距、圆角、边界、材质与降级 | [`octarium_ui_theme::design`](../../../crates/ui-theme/src/design.rs) |
| [Modern layout contract](ui-layout-contract.md) | 断点、面板预算、短屏、各尺寸任务路径、布局切换时的状态保留 | `design::breakpoint` / `design::dimension` |
| [Modern controls contract](ui-controls-contract.md) | 共享控件配方、状态矩阵、触控目标、输入法、覆盖层 | [`nsh/ui/shell/style.rs`](../../../apps/octarium-client/src/nsh/ui/shell/style.rs) |
| [UI module guidelines](ui-module-guidelines.md) | 模块职责、可见性、文件内聚、测试位置、禁止模式 | 各 crate README + [目录结构](../architecture/directory-structure.md) |
| [Conversational Markdown](markdown-rendering-contract.md) | 原文、富文本选择、安全链接、文件打开与预览 | `ui-text` + NSH 阅读层 |
| [Syntax resources and Files binding](syntax-resource-binding-contract.md) | 语法资源、retained highlighter、language/theme 偏好 | `ui-syntax` |
| [Typed i18n keys](i18n-key-contract.md) | MessageId、双语 catalog、变量与 fallback | `i18n` |

Modern 规则已采用，但**未完成全端验收**：响应式、触控、IME／焦点、动态字体、
移动安全区和原生材质仍须各自接入并验收。源码存在与编译通过不关闭这些门禁。

## 已退役

GPUI 控件包与 GPUI 窗口外壳已随渲染器移除。相关契约移入
[`.archive/gpui-widget-kit/`](../../../.archive/gpui-widget-kit/archive-note.md)：
组件基础与生产采用、窗口 chrome、以及只适用于 `octarium-component` 的配方章节。
它们不是可运行的备选产品，也不再定义当前行为。

未迁移的功能视图在 `apps/octarium-client/src/nsh/ui/` 中是空声明，
其 GPUI 实现放在对应 crate 的 `reference/`，作为行为迁移输入。

## 改 UI 时怎么读

1. 先确定改的是**取值**（`ui-theme::design`）、**配方**（`nsh/ui/shell/style.rs`）、
   **几何**（`nsh/ui/shell/layout.rs`）、**材质**（`nsh/ui/shell/material.rs`）
   还是**功能内容**（feature 模块）。含义不同即 owner 不同，不要因为数值偶合而借用。
2. 只读涉及的那一条契约，再读[NSH 实现边界](../../../apps/octarium-client/src/nsh/README.md)。
3. 布局、样式、交互状态和 UI review 读[设计 guides skill](../../../.agents/skills/gpui-kit-design-guides/SKILL.md)。
   [GPUI Kit skill](../../../.agents/skills/gpui-kit/SKILL.md) 只用于 `reference/` 里残留的 GPUI 源码；
   GPUI 已不在默认构建内。
4. 验证看[验证入口](../../code-index/verification.md)；虚拟窗口与 headless 断言
   不覆盖原生 compositor、系统输入或 accessibility。
