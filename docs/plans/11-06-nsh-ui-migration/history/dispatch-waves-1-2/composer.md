<!-- wave: 1 -->
# 页面计划：输入区（composer）

先读 [共同规则](../../dispatch/README.md)。i18n block 名：`composer`。

## 目标

让阅读列底部的输入区符合 Modern 预览：有边界的输入框、工具行（agent／模型／思考选择器、附件、
补全菜单）、显式主操作 Send／Stop、权限卡片与队列卡片，短屏下仍保留输入行。

## 可改文件

- `crates/ui/ui-sessions/src/composer/view.rs` 与 `crates/ui/ui-sessions/src/composer/view/**`
  （`panel`、`controls`、`selectors`、`permissions`、`queue`、`attachments`、`completion`）
- `crates/ui/ui-sessions/README.md` 中 composer 视图段落

只读，**不得修改**：`composer/{binding,edits,completion,protocol,port,state,macos}.rs` 与
`controller/**`。这些是 adoption、EditAck FIFO、权限与队列 custody 的 owner，任何时序改动都可能
造成重复发送或丢失编辑。

## 要点

1. 只改呈现：样式、布局、图标、文案；回调、禁用条件、提交顺序保持原样。
2. Send 是唯一主操作（`style::primary_action` 语义）；Stop 仅在运行中可用；二者都保持原有的
   frozen-send／exact-lease 语义。
3. 选择器（agent／Model／Thinking）只列 Backend 广告的选项，不支持的隐藏；agent 选择仍会新建会话，
   说明文字沿用 `SessionAgentNewSession`。
4. 权限卡片：Cancel 在所有选项之前，没有默认批准；状态不只靠颜色。
5. 补全菜单、附件托盘：保持现有键盘行为（上下、Tab／Return、Escape），只调样式。
6. `view::panel(...)` 与 `AgentActions` 的签名不变（client `conversation.rs` 挂载它）。

验证：`cargo ck -p octarium-ui-sessions`、clippy、`cargo nextest run -p octarium-ui-sessions --lib`。
