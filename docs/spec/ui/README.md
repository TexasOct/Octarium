# UI、内容呈现与资源契约

[规范总览](../README.md) · [Shared UI and surfaces](../../code-index/surfaces/README.md) · [Conversation owners](../../code-index/conversation/README.md)

先确定共享 owner 与 feature owner，再读对应行为约束；本目录不复制模块清单或 Kit API。

| 契约 / 指南 | 使用时机 | 状态与边界 |
| --- | --- | --- |
| [UI module guidelines](ui-module-guidelines.md) | 包与模块职责、复用、retained view、window callback | 当前结构约定；reader/composition 章节保留历史增量凭据 |
| [UI component foundations](ui-component-foundations-contract.md) | 共享接口、retained selector、调用方策略与生产迁移 | 当前约定；迁移和 native appearance 的证据范围各自保留 |
| [UI style system](ui-style-system.md) | token、recipe、共享 control 和外观调整 | 当前实现指南；与[项目设计](../../../DESIGN.md)配合 |
| [生产 UI 组件清单](ui-component-inventory.md) | 实际使用点、采用状态、重复统计与 inline 提炼 | AST 静态源码口径；不等同于运行时实例或性能测量 |
| [GPUI window chrome](gpui-window-chrome.md) | 原生窗口选项、拖动区、Shell header 与控件 | 当前边界；原生输入需相应平台证据 |
| [Conversational Markdown](markdown-rendering-contract.md) | 原文、富文本选择、安全链接、文件打开与预览 | 当前契约；Message → Text、Files → Text 有不同 host |
| [Syntax resources and Files binding](syntax-resource-binding-contract.md) | 语法资源、retained highlighter、language/theme 偏好 | 已实现边界；完整语言任务验收不由该增量证明 |
| [Typed i18n keys](i18n-key-contract.md) | MessageId、双语 catalog、变量与 fallback | 当前契约；Pi/extension/file 正文不变为 UI 自有 copy |

源码和测试分别从 [Theme](../../../crates/ui-theme/README.md)、[Components](../../../crates/ui-component/README.md)、
[Message](../../../crates/ui-message/README.md)、[Text](../../../crates/ui-text/README.md)、
[Files](../../../crates/ui-files/README.md)、[Syntax](../../../crates/ui-syntax/README.md)、
[Settings](../../../crates/ui-settings/README.md)、[i18n](../../../crates/i18n/README.md)进入。
验证选择见[验证入口](../../code-index/verification.md)。

GPUI 实现按 [GPUI Kit skill](../../../.agents/skills/gpui-kit/SKILL.md)执行；
布局、样式、交互状态和 UI review 另读[设计 guides skill](../../../.agents/skills/gpui-kit-design-guides/SKILL.md)。
虚拟窗口验证只证明执行过的路径和几何断言，不能代替原生 compositor、系统输入或 accessibility 验收。
