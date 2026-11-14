<!-- wave: 1 -->
# 页面计划：会话标签与会话列表（Modern C12–C13）

先读 [共同规则](../../dispatch/README.md)。i18n block 名：`sessions`。

## 目标

桌面宽度下，在阅读列上方显示会话标签（C12–C13）：打开过的会话各一张标签，当前会话选中，
可切换、可关闭标签，末尾一个"新建会话"。窄窗保持现有的会话列表页。对照
`docs/previews/modern.html` 的会话标签部分。

## 可改文件

- 新增 `apps/octarium-client/src/nsh/ui/sessions/tabs.rs`
- `apps/octarium-client/src/nsh/ui/sessions.rs`（只加 `mod tabs;` 与必要的 `pub(crate) use`）
- `apps/octarium-client/src/nsh/ui/sessions/list.rs`
- `apps/octarium-client/src/nsh/ui/app.rs`：**只**改布局容器里挂载会话列表／阅读列的那几行，
  用来挂上标签条；不要动 App 的其它部分

只读：`ui/state.rs`（`select_session`、`create_session`、`creating_blocked`、`selected`、`page`）、
`ui/shell/layout.rs`（`desktop`、`sessions_visible` 等）、`model.rs`、`ui/sessions/conversation.rs`
（conversation agent 负责）。

## 要点

1. 标签集合是**视图状态**：放在 `tabs.rs` 里自己持有的信号中（打开过的 `SessionKey` 有序列表），
   不新增 `ViewState` 字段，不改 `state.rs`。选中会话时加入集合；会话从 `model.sessions` 消失时移除。
2. 关闭标签只是从集合移除，**不是**结束会话（不发任何 Backend 命令）。关闭当前标签时选中相邻标签；
   没有标签时回到会话列表页。
3. 切换标签走 `state.select_session(key)`，新建走 `state.create_session()`，禁用条件沿用
   `creating_blocked()` 与组合输入（`composing`／`file_composing`）。
4. 标签内容：会话标题、运行状态（图标 + 文字，不只靠颜色）、关闭按钮（`icon_action("close")`，
   无障碍名带会话标题）。选中标签用 `shape` 里标签的圆角角色。宽度不够时可横向滚动，不截断成不可读。
5. `list.rs` 里本轮已有空状态与"创建会话"，保持其行为。
6. 键盘：标签可聚焦，Enter／Space 激活；不另造全局快捷键。

验证：`cargo ck -p octarium-client`，`cargo clippy -p octarium-client --all-targets -- -D warnings`，
`cargo nextest run -p octarium-client --test ui_architecture`。
