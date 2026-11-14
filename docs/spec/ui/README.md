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
| [Modern controls contract](ui-controls-contract.md) | 共享控件配方、状态矩阵、触控目标、输入法、覆盖层 | [`ui-theme::style`](../../../crates/ui-theme/src/style.rs) |
| [UI module guidelines](ui-module-guidelines.md) | 模块职责、可见性、文件内聚、测试位置、禁止模式 | 各 crate README + [目录结构](../architecture/directory-structure.md) |
| [File presentation](file-presentation-contract.md) | 常规高亮源码阅读／编辑；仅有独立渲染结果的文档提供源码／预览 | `ui-files` + `ui-syntax`；Markdown 渲染用 `ui-text` |
| [Conversational Markdown](markdown-rendering-contract.md) | 原文、富文本选择、安全链接、文件打开与 Markdown 渲染 | `ui-text` + NSH 阅读层 |
| [Syntax resources and Files binding](syntax-resource-binding-contract.md) | 语法资源、retained highlighter、language/theme 偏好 | `ui-syntax` |
| [Typed i18n keys](i18n-key-contract.md) | MessageId、双语 catalog、变量与 fallback | `i18n` |

Modern 规则已采用，但**未完成全端验收**：响应式、触控、IME／焦点、动态字体、
移动安全区和原生材质仍须各自接入并验收。源码存在与编译通过不关闭这些门禁。

## 已退役

GPUI 控件包与 GPUI 窗口外壳已随渲染器移除。相关契约移入
[`.archive/gpui-widget-kit/`](../../../.archive/gpui-widget-kit/archive-note.md)：
组件基础与生产采用、窗口 chrome、以及只适用于 `octarium-component` 的配方章节。
它们不是可运行的备选产品，也不再定义当前行为。

未迁移功能的状态以 NSH 实现边界为准。旧 GPUI `reference/` 源码已删除，
可从 Git 历史追溯；删除参考源码不代表功能已经迁移完成。

## 改 UI 时怎么读

1. 先确定改的是**取值**（`ui-theme::design`）、**配方**（`ui-theme::style`）、
   **几何**（`nsh/ui/shell/layout.rs`）、**材质**（`nsh/ui/shell/material.rs`）
   还是**功能内容**（feature 模块）。含义不同即 owner 不同，不要因为数值偶合而借用。
2. 只读涉及的那一条契约，再读[NSH 实现边界](../../../apps/octarium-client/src/nsh/README.md)。
3. 布局、样式、交互状态和 UI review 读[项目设计](../../../DESIGN.md)及本索引中的
   对应契约。框架文档与锁定源码入口见 NSH README；旧 GPUI skills 已不随仓库提供，
   GPUI 历史不作为当前 NSH 实施前置条件。
4. 验证看[验证入口](../../code-index/verification.md)；虚拟窗口与 headless 断言
   不覆盖原生 compositor、系统输入或 accessibility。
