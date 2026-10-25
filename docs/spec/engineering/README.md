# 工程规范与工作方法

[规范总览](../README.md) · [文档入口](../../README.md)

测试组织和验收边界是采用的约定；复用和跨层指南是按需阅读的方法参考。
执行检查以[根 README](../../../README.md)为准，包内测试入口从
[代码索引](../../code-index/README.md)进入。

| 文档 | 使用时机 | 状态与边界 |
| --- | --- | --- |
| [Test organization](testing-guidelines.md) | 新增或迁移单元测试、集成目标、helper、fixture | 已采用；既有布局允许等待专门迁移 |
| [Quality guidelines](quality-guidelines.md) | Rust/GPUI 验收、真实 action/frame、验证证据 | 当前约定；后附 reader/composition 次数和 PASS 属于原始版本的有限凭据 |
| [Code reuse](code-reuse-thinking-guide.md) | 提取共享逻辑或新增 helper 前 | 方法参考：先定位已有 owner |
| [Cross-layer data flow](cross-layer-thinking-guide.md) | 数据跨 producer、传输、持久化、投影、UI | 方法参考：跟踪类型、身份、错误与取消 |
| [UI style system](../ui/ui-style-system.md) | 共享 token、组件 recipe、样式验证 | 当前实现指南；归属 UI 主题 |

## 未填模板

以下页面保留原始问题清单，**没有已采用的项目规则**。不要据此推断项目使用某种
数据库、API 错误格式或日志框架，也不要将占位符当成实现要求：

- [Database guidelines](templates/database-guidelines.md)
- [Error handling](templates/error-handling.md)
- [Logging guidelines](templates/logging-guidelines.md)

## 维护方式

规范写当前 owner 的行为与边界；具体模块和测试位置留在 crate README。
历史执行结果保留其源码版本、失败、未执行项和验收限制，不改写成当前回归通过。
