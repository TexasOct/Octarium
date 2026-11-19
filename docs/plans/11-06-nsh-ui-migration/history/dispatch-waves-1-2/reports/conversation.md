# Conversation 页面迁移报告

## 修改范围与 Modern 对照

仅编辑本计划拥有的实现文件、`ui-message` README、conversation 的三个 i18n block，以及本报告；未修改投影 owner、composer、集成文件、theme、manifest 或 lockfile，未执行 Git 写操作。

- `apps/octarium-client/src/nsh/ui/sessions/conversation.rs`
  - 会话头显示真实标题、运行状态，以及模型中存在的 agent／模型值；缺少的信息直接隐藏，不造占位或入口。运行状态复用已有 `SessionRuntime*` 文案；未知未来状态保留模型原值，不推断状态。
  - 无选中会话、已选会话但暂无消息分别使用 `style::empty_state`，文案随应用 locale signal 更新。
  - 转录保持居中、共享阅读宽度上限与响应式 inset，调整阅读间距。
  - 显式展示“跟随最新消息／已暂停跟随”，暂停时提供带图标和无障碍名称的回到最新操作；保持完整 reading source 复核、每个 source 的跟随意图与内容尺寸变化不暂停跟随的原逻辑。
  - 保留 composer 的挂载方式及 `panel` 全部参数；未改变输入、IME、焦点或提交语义。
- `crates/ui/ui-message/src/view.rs`
  - 保持同一递归行渲染树及 `RowStyle::{Session, Child}`。Session 用户气泡右对齐、内容宽度、自适应上限 84%，使用共享 message surface、边框、圆角和间距；Child 保持原来的满宽阅读策略。
  - 助手正文不加装饰卡片，工具／代码使用 `modern_inset`，富文本、代码、图片和终端内容继续由原来的 `ui-text` 路径呈现。
  - 折叠使用公共操作配方及现有事实标题；默认关闭、source RowId 状态归属、隐藏而不销毁后代均保留。非折叠标题为普通文本，不伪装成禁用按钮。
  - 原文复制入口与无障碍名使用 i18n；仍捕获 canonical section key 和未格式化原文，按当前树同时复核 key 和字节内容后才提交。没有“复制成功”或平台已确认写入的声明，页脚明确说明结果未确认。
  - 保持原 `message_row` 公开签名，新增接受应用 locale signal 的入口，二者共用一个实现。
- `crates/ui/ui-message/src/view/tests.rs`
  - 新增原文复制复核测试：原始字节、格式化文本差异、原文替换、source／namespace 替换、删除以及分组后代中的 section。
  - 这些是复核逻辑测试，不是原生剪贴板或挂载后控件测试。
- `crates/ui/ui-message/README.md`
  - 记录共享 renderer、新的 locale 接入方式、Modern 行样式及测试边界。
- `crates/i18n/src/message.rs`、`crates/i18n/locales/en-US.ftl`、`crates/i18n/locales/zh-CN.ftl`
  - 仅追加 conversation block 的枚举与中英文文案，没有格式化这三个共享文件。

### 未逐像素复刻及原因

- 阅读宽度、padding、行高等采用 `octarium_ui_theme::style` 的共享角色，不把 HTML 的 CSS rem 数值硬编码进 Rust；共享 theme 不在本计划所有权内。
- 预览的 activity glyph／hover 时切换方向图标未完全复刻：目前使用共享 `label_action("chevron-right")` 和展开 selected 状态，仍能折叠且展开内容可见，但方向图标本身不随展开变化。若要求该细节完全一致，需要共享动态 disclosure 配方。
- 不增加预览里没有真实模型或后端能力支持的菜单、附件演示或假信息。
- 投影提供的行标题／摘要／状态没有另造本地翻译器；投影 owner 及其 locale 接线为只读边界，见下节。

## 新增 i18n key

以下 key 均已补齐 `en-US` 与 `zh-CN`，均无参数：

| MessageId | Fluent key |
| --- | --- |
| `ConversationNoSelection` | `conversation-no-selection` |
| `ConversationSelectSession` | `conversation-select-session` |
| `ConversationEmptyDetail` | `conversation-empty-detail` |
| `ConversationCopySource` | `conversation-copy-source` |
| `ConversationClipboardHint` | `conversation-clipboard-hint` |
| `ConversationFollowing` | `conversation-following` |
| `ConversationPaused` | `conversation-paused` |

已有文案复用 `SessionNoConversation`、`SessionJumpLatest`、`SessionRuntime*`。

## 集成需求

### 已在拥有文件内接好的部分

`conversation` 原来已有应用的 locale signal，现在将它传入新入口；不要求调用方改变 `conversation` 的签名。原公开 API 未改签名：

```rust
pub fn message_row(
    row: ReadSignal<TranscriptRow>,
    disclosures: Disclosures,
    current: Memo<Vec<TranscriptRow>>,
    style_kind: RowStyle,
) -> AnyElement
```

新增 API：

```rust
pub type ViewCopy = ReadSignal<std::rc::Rc<std::cell::RefCell<I18n>>>;

pub fn message_row_localized(
    row: ReadSignal<TranscriptRow>,
    disclosures: Disclosures,
    current: Memo<Vec<TranscriptRow>>,
    style_kind: RowStyle,
    copy: ViewCopy,
) -> AnyElement
```

旧入口使用默认语言并调用同一实现；递归子行直接继承传入的 signal。Child 当前没有原文复制入口，继续走旧 API 不会出现新增的英文按钮。未来需要随应用 locale 的其他调用方，可改用新增入口。

### 需 integration／共享 owner 后续处理

1. 当前会话与子代理投影的 `SessionLocale` 初始化仍使用固定 `EnUs`。若要求投影产生的行标题、摘要、状态也随应用切换，应由拥有投影／客户端接线的 owner 将设置 locale 接入并刷新相应投影；不要在 renderer 翻译已生成的文本或改变事实摘要。此项没有越权修改。
2. 如需与 Modern 的 activity glyph、展开方向、hover 精确一致，请在 `ui-theme::style` 提供共享 disclosure 操作配方（响应展开状态，并保留按钮的键盘和焦点语义），再供行 renderer 使用。本页没有修改共享 theme。

## 验证

- 首次 `cargo ck -p octarium-ui-message` 失败，定位在本页拥有文件：

  ```text
  crates/ui/ui-message/src/view.rs:48:23: error[E0277]: can't compare `Rc<RefCell<I18n>>` with `Rc<RefCell<I18n>>`: no implementation for `Rc<RefCell<I18n>> == Rc<RefCell<I18n>>`
  error: could not compile `octarium-ui-message` (lib) due to 1 previous error
  ```

  修复前启动的合并 `cargo ck`、两包 Clippy 和 ui-message nextest 也被同一错误阻断。已改为 NSH 0.4.0 的 `signal_with(..., SignalEquals::Never)`，避免要求 `I18n: PartialEq`。修复后的 ui-message 编译、Clippy 与测试均已通过；client 被其他页面阻断，具体结果如下。
- 首轮 `cargo nextest run -p octarium-i18n --lib`：失败，8/21 tests run，7 passed、1 failed，13 未执行；失败在 composer 文案 fixture，不属于 conversation block，没有越权修改。精确输出：

  ```text
  thread 'catalog::tests::contract::shipping_messages_format_without_fallback' panicked at crates/i18n/src/catalog/tests/contract.rs:319:45:
  Failure {
      locale: "en-US",
      key: "composer-attachment-metadata",
      detail: "fixture case 0: unknown fixture argument bytes",
  }
  ```

  `--no-fail-fast` 重跑结果：21 tests run，19 passed、2 failed。仍均为其他页面 block：

  ```text
  crates/i18n/src/catalog/tests/contract.rs:310:66:
  composer-attachment-metadata: variable mismatch: en-US {"count", "name", "type"}; zh-CN Some({"bytes", "name", "type"})
  composer-permission-metadata: variable mismatch: en-US {"id", "name"}; zh-CN Some({"request", "tool"})
  composer-permission-response: variable mismatch: en-US {"number", "reason"}; zh-CN Some({"error", "number"})
  crates/i18n/src/catalog/tests/contract.rs:319:45:
  Failure {
      locale: "en-US",
      key: "settings-external-completed",
      detail: "fixture case 0: unknown fixture argument request",
  }
  ```
- 修复后的 `cargo ck -p octarium-ui-message -p octarium-client`：ui-message 已编译，整体被并发页面的以下错误阻断（exit 101），未越权修复：

  ```text
  crates/ui/ui-subagents/src/view/details.rs:124:39: error[E0507]: cannot move out of `inspect`, a captured variable in an `Fn` closure: `inspect` is moved here
  crates/ui/ui-subagents/src/view/panel.rs:352:53: error[E0507]: cannot move out of `collapsed`, a captured variable in an `Fn` closure: `collapsed` is moved here
  crates/ui/ui-subagents/src/view/panel.rs:391:59: error[E0382]: use of partially moved value: `identity`: value used here after partial move
  crates/ui/ui-subagents/src/view/panel.rs:620:23: error[E0277]: can't compare `Rc<RefCell<I18n>>` with `Rc<RefCell<I18n>>`: no implementation for `Rc<RefCell<I18n>> == Rc<RefCell<I18n>>`
  error: could not compile `octarium-ui-subagents` (lib) due to 4 previous errors
  ```

- 修复后的 `cargo clippy -p octarium-ui-message -p octarium-client --all-targets -- -D warnings`：exit 101，同上四处 ui-subagents 错误阻断 client。
- 首轮可运行的 `cargo nextest run -p octarium-ui-message --lib`：90 tests run，89 passed、1 failed。本页新增测试的 parent／child fixture 误用了相同 `DisplayKey(1)`，导致 `find_row` 按设计先命中父行；并非生产逻辑故障。精确断言位置：

  ```text
  thread 'view::tests::copy_revalidates_sections_inside_collapsed_group_children' panicked at crates/ui/ui-message/src/view/tests.rs:83:5:
  assertion failed: copy_source_is_current(std::slice::from_ref(&group), section.key, &section.text)
  ```

  已将 fixture 的 display key 改为 `DisplayKey(source)` 保持行身份唯一，未改变生产查找逻辑。重跑 `cargo ckt -p octarium-ui-message`：通过，exit 0；`cargo nextest run -p octarium-ui-message --lib`：90 tests run，90 passed、0 skipped，exit 0，包含新增的两个复制复核测试。
- 独立 `cargo ck -p octarium-ui-message`：通过，exit 0。
- 独立 `cargo clippy -p octarium-ui-message --all-targets -- -D warnings`：通过，exit 0。
- `cargo fmt -p octarium-ui-message --check`：通过。
- `rustfmt --edition 2024 --check apps/octarium-client/src/nsh/ui/sessions/conversation.rs`：通过。没有格式化整个 client，避免触碰其他页面。
- LSP 主动检查三个修改的 Rust 文件：3/3 clean、0 diagnostics；这不能代替 Cargo 校验。

## 原生窗口检查（未执行，不能由编译代替）

1. 中英文切换：空状态、复制入口、复制提示、运行状态及跟随状态；同时确认投影 locale 的已知接线缺口。
2. 宽／窄窗口：用户气泡实际为内容宽度且不超过约 84%，长 URL、代码、图片、长 agent／模型值不撑开阅读列；助手正文无装饰卡片，工具／代码 inset 的对比度正确。
3. 展开／收起父分组后，独立打开的子详情仍保留；键盘和焦点环可见；事实标题、错误文字与内容一致。
4. 滚离底部暂停，新增内容／尺寸变化不强制恢复；回到最新恢复；切换会话、重启 incarnation、namespace 更换及返回暂停会话无旧回调串源。
5. 富文本／代码／终端原生选择、链接路由与复制原文（非格式化文本）；系统剪贴板写入与读回需人工验证，不把提交等同于成功。
6. 无选中、空 transcript、长 transcript 和 composer IME 输入期间：不重建 composer，不改变输入焦点或原有可用条件。
7. 明暗主题、高对比度、缩放与 reduced motion；本次未运行原生窗口或截屏验收。
