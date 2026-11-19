<!-- wave: 1 -->
# 页面计划：会话阅读列（会话头 + 转录）

先读 [共同规则](../../dispatch/README.md)。i18n block 名：`conversation`。

## 目标

让阅读列符合 Modern 预览：会话头（标题、状态、agent／模型等真实信息）、转录区（用户气泡右对齐、
助手正文无装饰卡片、工具与代码使用局部 inset、分组可折叠）、阅读宽度上限与跟随／暂停／回到最新。

## 可改文件

- `apps/octarium-client/src/nsh/ui/sessions/conversation.rs`
- `crates/ui/ui-message/src/view.rs`，可新增 `crates/ui/ui-message/src/view/` 子模块
- `crates/ui/ui-message/README.md`

只读：`crates/ui/ui-message/src/{rows,transcripts,presentation,groups,content}*`（投影 owner，
不改行为）、`crates/ui/ui-text`（富文本／代码渲染）、`crates/ui/ui-sessions/src/composer/**`
（composer agent 负责，conversation.rs 只挂载 `view::panel`，不改其参数）。

## 要点

1. 唯一行渲染器仍是 `ui-message::view::message_row`（子代理阅读也用它）：改样式就改这里，
   `RowStyle::{Session, Child}` 都要保持可用，不另写第二个渲染器。
2. 用户消息：右对齐气泡，宽屏最大约 84% 列宽；助手正文直排；Markdown／代码／终端内容继续经
   `ui-text`。工具载荷、代码使用 `modern_inset`。
3. 分组（activity groups）与工具详情：默认折叠、标题是事实摘要，展开状态沿用现有 owner。
4. 会话头：只显示模型里真实存在的信息；没有的不放占位。
5. 无选中会话时的空状态用 `style::empty_state`（文案走 i18n）。
6. 复制、跟随最新等已有交互保持语义（Copy 捕获 canonical key 与原始文本）。

验证：`cargo ck -p octarium-ui-message -p octarium-client`、两者的 clippy、
`cargo nextest run -p octarium-ui-message --lib`。
