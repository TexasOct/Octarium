# Composer 页面迁移报告

## 范围与状态

只修改 composer 计划拥有的视图文件、`crates/ui/ui-sessions/README.md` 的 composer 视图段落，以及三个 i18n 文件的 `dispatch:composer` block。未修改原生 editor、binding、edits、completion 状态机、controller、客户端、主题或 manifest；未执行 Git 写操作。

呈现改造已完成；自动验证被其他页面的编译错误及 i18n fixture 错误阻塞，尚不能声明构建和测试通过。未启动原生窗口，因此不把源码审查或 LSP 结果当作实际视觉、键盘或 IME 验收。

## 按文件说明

- `crates/ui/ui-sessions/src/composer/view.rs`：新增私有 locale 信号别名和 `tr` 辅助函数，读取客户端已有的 I18n，不新建 locale owner。公开 `panel` 与 `AgentActions` 签名不变。
- `crates/ui/ui-sessions/src/composer/view/panel.rs`：输入框改用 `ComposerBorder`，边距、边框继续来自 Modern token；附件托盘位于编辑器下、固定操作行上。Stop/Send 用现有 `square` / `arrow-up` SVG 配方代替文字图形，保持圆形和可访问名称。仅 Send 使用 `primary_action` 对应的 Accent/OnAccent 语义；Stop 使用安静的危险色。保留原来的 disabled 条件、回调、原生 proposal/completion 属性和事件转发、输入高度预算与短屏下限。
- `crates/ui/ui-sessions/src/composer/view/controls.rs`：保留独立滚动 shelf、原隐藏条件及 20% 高度预算，统一 Modern 间距，向私有子视图传递已有 locale 信号。
- `crates/ui/ui-sessions/src/composer/view/selectors.rs`：Agent/Model/Thinking/Connect 的触发器、菜单、分组标题、描述、tooltip、hover/focus 使用 Modern 色彩与字级；选择指示与下拉箭头使用现有 SVG。Agent 菜单沿用 `SessionAgentNewSession` 说明。仍只显示广告的 controls / choices，菜单原始 source、提交 gates、选择顺序和 create-session 行为未变。
- `crates/ui/ui-sessions/src/composer/view/permissions.rs`：请求卡片改用低对比 inset、边框和 Modern 字级；Cancel 仍在所有广告选项之前，没有默认批准。保留 request/source 比对、提交序号、pending/immediate custody 及回执处理，仅本地说明文字走 I18n。
- `crates/ui/ui-sessions/src/composer/view/queue.rs`：实际 recovery / permission timeout / stop 状态放入安静的 inset 状态卡；无状态时不留空卡。不创造 queue 数据或控制入口，不改变原始状态文字。
- `crates/ui/ui-sessions/src/composer/view/attachments.rs`：保留逐 occurrence 虚拟化、不可变 source 捕获、移除 gate 及回调；移除按钮使用真实 `circle-x` 图标，本地元数据、说明与可访问名称本地化。
- `crates/ui/ui-sessions/src/composer/view/completion.rs`：补全菜单使用 Modern Raised 表面、边框、字级、间距、最小行高和焦点色；保留原有 completion rows、选中语义、accept 回调及 `reveal_selected` 测量滚动逻辑。
- `crates/ui/ui-sessions/README.md`：仅更新 composer 视图表格段落，说明 Modern 呈现、既有 locale 信号、真实能力边界。

## 对照 `docs/previews/modern.html`

已对齐：有边界的 Composer 表面、原生编辑区下的附件元数据、圆形 SVG Stop/Send、Send 唯一强调色、紧凑选择器和菜单、低对比权限与队列状态卡、Modern 字级/间距/焦点状态。

有意保留的差异：

1. 选择器仍在输入框外的有界 shelf，而非将所有项挤进 Send 所在的固定行。当前 shelf 同时承载权限和原始状态，保留其高度预算和 source 生命周期，避免短屏和窄窗压缩原生编辑器与固定操作按钮。
2. 预览的附件新增文件选择器、上下文用量环没有对应的 composer 视图能力；未放置假的 paperclip 入口或模拟百分比。这里只呈现真实已有附件并允许受 gate 保护的移除。
3. 原生 NSTextView 的 placeholder、Enter/Shift+Enter 行为及协议由只读 native/state owner 管理；未为追随静态预览而更改这些规则，也未新增未经验证的键盘提示。
4. Backend / worker 返回的工具名、选项、状态及错误保持原样，不将动态原始回执误当 MessageId。本地呈现文案已本地化，上游硬编码状态的迁移须由其 owner 处理。

## 新增 i18n key

以下 17 个 key 只追加在 composer block，两种语言均有定义：

- `composer-select-session`
- `composer-attachment-metadata`（`name`, `type`, `count`）
- `composer-attachment-source-unavailable`
- `composer-attachment-removal-unavailable`
- `composer-remove`
- `composer-permission-metadata`（`name`, `id`）
- `composer-permission-response`（`number`, `reason`）
- `composer-permission-queued`
- `composer-permission-sequence-exhausted`
- `composer-agent-value`（`value`）
- `composer-model-value`（`value`）
- `composer-thinking-value`（`value`）
- `composer-retry-connection`
- `composer-waiting-connection`
- `composer-loading-choices`
- `composer-source-not-adopted`
- `composer-unavailable`

复用既有 `SessionSendAccessibility`、`SessionStopAccessibility`、`SessionCancel`、`SessionImageRemove`、`SessionAgentSelect`、`SessionAgentNewSession`、`SessionModelSelect`、`SessionThinkingSelect`、`SessionSettingsConnect`。

首次 i18n 测试暴露 fixture 不认识 `bytes` 参数；已在自有 block 和调用点改用既有 fixture 支持的参数名，未修改共享测试。

## 集成需求

现有挂载无需改接线，公开签名保持不变：

```rust
pub fn panel<M: ComposerModel>(
    state: Composer<M>,
    agent: AgentActions,
    available_height: Signal<f32>,
    short: Memo<bool>,
    ui_font_family: Memo<Option<String>>,
    copy: ReadSignal<std::rc::Rc<std::cell::RefCell<octarium_i18n::I18n>>>,
) -> impl IntoElement
```

`AgentActions` 仍为原来的 `disabled: Rc<dyn Fn(&SettingChoice) -> bool>` 与 `create: Rc<dyn Fn(SettingChoice)>`。现有 `copy` 现在被私有 composer 子视图复用，不需要第二个信号或 locale owner。

后续能力需求，不属于本次视图迁移：真实附件导入需原始 draft/IO owner 提供受 custody 与 IME gate 保护的 API；真实 context ring 需发布可靠 usage 模型；任何工具行合并应由集成阶段用真实窄窗/短屏验证后再做。当前没有新增这些 API，不能以展示数据代替。

## 验证

### 初次验证

- `cargo ck -p octarium-ui-sessions`：退出 101，阻塞在其他页面依赖，不修改其文件：

  ```text
  crates/ui/ui-message/src/view.rs:48:23: error[E0277]: can't compare `Rc<RefCell<I18n>>` with `Rc<RefCell<I18n>>`: no implementation for `Rc<RefCell<I18n>> == Rc<RefCell<I18n>>`
  error: could not compile `octarium-ui-message` (lib) due to 1 previous error
  ```

- `cargo fmt -p octarium-ui-sessions --check`：通过。
- `cargo clippy -p octarium-ui-sessions --all-targets -- -D warnings`：同一 `ui-message` 编译错误，退出 101。
- `cargo nextest run -p octarium-ui-sessions --lib`：同一依赖错误，未运行测试。
- `cargo nextest run -p octarium-i18n --lib`：首次 5 passed / 1 failed，15 未运行；失败为 `shipping_messages_format_without_fallback`，`fixture case 0: unknown fixture argument bytes`。已修正本页参数名并重跑。

### 最终重跑

- `cargo fmt -p octarium-ui-sessions`：退出 0。
- `cargo ck -p octarium-ui-sessions`：退出 101；前次 `ui-message` 错误已不再出现，当前阻塞在另一页面的四个错误：

  ```text
  crates/ui/ui-subagents/src/view/details.rs:124:39: error[E0507]: cannot move out of `inspect`, a captured variable in an `Fn` closure: `inspect` is moved here
  crates/ui/ui-subagents/src/view/panel.rs:354:53: error[E0507]: cannot move out of `collapsed`, a captured variable in an `Fn` closure: `collapsed` is moved here
  crates/ui/ui-subagents/src/view/panel.rs:393:59: error[E0382]: use of partially moved value: `identity`: value used here after partial move
  crates/ui/ui-subagents/src/view/panel.rs:622:23: error[E0277]: can't compare `Rc<RefCell<I18n>>` with `Rc<RefCell<I18n>>`: no implementation for `Rc<RefCell<I18n>> == Rc<RefCell<I18n>>`
  error: could not compile `octarium-ui-subagents` (lib) due to 4 previous errors
  ```

- `cargo clippy -p octarium-ui-sessions --all-targets -- -D warnings`：退出 101，同一组 `ui-subagents` 错误。
- `cargo nextest run -p octarium-ui-sessions --lib`：退出 101，因同一依赖编译错误而未运行测试。
- `cargo nextest run -p octarium-i18n --lib`：退出 100，7 passed / 1 failed / 13 未运行。Composer 参数错误已不再出现，当前失败位于其他页面的消息：

  ```text
  thread 'catalog::tests::contract::shipping_messages_format_without_fallback' panicked at crates/i18n/src/catalog/tests/contract.rs:319:45:
  Failure {
      locale: "en-US",
      key: "settings-external-completed",
      detail: "fixture case 0: unknown fixture argument request",
  }
  ```

这些路径 / key 不属于 composer，未尝试修改。

补充运行 `cargo nextest run -p octarium-i18n --lib --no-fail-fast`：退出 100，21 tests run，18 passed / 3 failed。失败项为 `shipping_catalogs_exactly_match_registry`、`shipping_messages_format_without_fallback`、`shipping_messages_have_matching_variables`；三者本次均被共享树中的 settings 中文 key 注册不匹配阻塞：

```text
Failure {
    locale: "zh-CN",
    key: "catalog",
    detail: "missing: []; extra: [\"settings-category-retry\", \"settings-syntax-stored-detail\"]",
}
```

并行 agent 仍在编辑共享 locale，因此两次 i18n 运行的首个错误不同；以上是各次运行的实际结果，不宣称 composer 端到端测试通过。主会话合并各页改动后需要重跑这些检查。

验证日志：`/tmp/composer-check-final.log`、`/tmp/composer-clippy-final.log`、`/tmp/composer-tests-final.log`、`/tmp/composer-i18n-final.log`、`/tmp/composer-i18n-all.log`。

### 静态检查

- 对照 Git index 确认 `panel`、`AgentActions` 公开签名完全一致。
- 自有视图 diff 中 `.disabled`、`.on_press`、`.on_select`、`.on_native_event`、`.prop`、`.keys` 等行为声明未改变。
- 检查所有新增图标 stem 均实际存在：`arrow-up`、`square`、`chevron-down`、`check`、`circle-x`。
- 两种 locale 的 17 个 composer key 与参数集合一致；最终三组元数据/回执调用参数也与 catalog 一致。
- 自有路径 `git diff --check`：退出 0。
- 活动 LSP 批量 probe：8 个路径、0 diagnostics；其中仅 2 个得到 clean 确认，6 个 inconclusive，不能视为整体编译通过。

## 原生窗口待检查

1. 明/暗主题、系统增加对比度设置下输入边框、图标与禁用态的可见性。
2. 长中英文/长模型名、窄窗与短屏：shelf 独立滚动，至少一行输入保留，Stop/Send 不被附件和权限挤走。
3. IME marked text、adoption / FIFO 未完成、冻结发送和旧 lease 场景：原禁用行为保持；点击不会造成重复发送或误移除。
4. Enter/Shift+Enter、补全上下/Tab/Return/Escape 与选中项滚动，以及鼠标激活；本页未改键盘策略，仍需实际 NSTextView 验证。
5. Agent 创建新会话说明、广告选项分组/tooltip、checked 状态、键盘 focus、菜单开着时切换会话的 source fence。
6. 权限 Cancel 优先、无默认批准、pending/unknown 回执可见；长队列状态与附件托盘逐 occurrence 移除。
7. 中英文运行时切换及 VoiceOver 可访问名称，确保图标不替代动作名称。
