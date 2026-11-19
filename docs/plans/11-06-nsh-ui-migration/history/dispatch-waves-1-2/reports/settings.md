# Settings 页面迁移报告

## 实现范围与 Modern 对照

- `crates/ui/ui-settings/src/view.rs`：注册 `navigation`、`copy` 展示模块。
- `crates/ui/ui-settings/src/view/navigation.rs`：全窗口目的地；顶部标题、Done，左侧带图标及 selected 状态的五个分类（外观、主题颜色、字体、代码高亮、语言）。右侧单分类滚动内容列，使用 Modern pane、阅读列宽与共享间距。小于共享 medium 断点时改为分类列表→详情→返回，不强塞两栏。
- `crates/ui/ui-settings/src/view/panel.rs`：保留现有公开方法签名；新增 `set_copy`。外观卡片保留小型预览和显式勾选；加载、不可用、未保存、失败与持久化状态、分类 Retry 使用 MessageId。提交与重试仍委托原有 Selection/Preferences。
- `crates/ui/ui-settings/src/view/fonts.rs`：四类真实字体偏好、继承／系统默认、输入并应用、重置及实时样例；明确说明字体 fallback 与终端尚未挂载，不伪造字体枚举或实际字体验收。分类切换、窄窗返回、关闭重开不卸载输入草稿。
- `crates/ui/ui-settings/src/view/preset.rs`：八种真实主题色、selected 状态、主题预览与当前选择说明，采用共享样式 token。
- `crates/ui/ui-settings/src/view/locale.rs`：系统／英语／简体中文偏好，移除旧的“语言目录未挂载”说明；保存行为不变。
- `crates/ui/ui-settings/src/view/syntax.rs`：真实主题 ID、缺失主题／未接目录提示、资源状态与诊断、可用时的导入／刷新；只调整呈现和 IME guard，保留 owner/request/admission/published 的关联与旧回执规则。
- `crates/ui/ui-settings/src/view/copy.rs`：直接使用 `octarium_i18n::message::MessageId` 与 I18n 目录，没有自造文案枚举或英文 fallback 表。
- `crates/ui/ui-settings/src/view/panel/tests.rs`：补充 retained 草稿、窄窗列表／详情、组合输入阻止导航与 Done、响应式语言切换不重建输入测试。
- `crates/ui/ui-settings/README.md`：模块边界、响应式布局、locale 接线和原生验收限制。
- 按更新后的共同规则，仅给 `crates/ui/ui-settings/Cargo.toml` 增加 `octarium-i18n.workspace = true`，并在 `apps/octarium-client/tests/ui_architecture.rs` 的本 crate 允许列表增加同一依赖。未修改其他页面代码、ui-theme、worker、selection 或客户端集成实现；未执行 git 写操作。Cargo 解析会产生本 crate 新依赖的 lockfile 边，交由集成统一处理。

已对齐 `docs/previews/modern.html` 的设置导航、选中项、圆角内容面板、克制标题／说明层级、分组间距和可滚动内容列。使用共享 `ModernStyled`、`label_action`、space/shape/dimension/typography；图标来自现有资源。

有意未复制：搜索框（没有真实过滤）、窗口材质和快捷键等未产品化入口、演示数据。增加真实的主题颜色与语言分类。使用共享 token 最接近的尺寸而不新增 raw CSS 值；尚未做原生像素对照，不能宣称截图级一致。

## i18n 新增 key

只在 `dispatch:settings` block 内添加，英中两种语言参数一致；已有分类、外观、字体、预设、语言和语法 key 直接复用。

- 导航／输入：`settings-back`、`settings-retry-save`、`settings-category-retry`、`settings-font-entry`、`settings-font-entry-hint`、`settings-terminal-hint`、`settings-preset-hint`。
- 偏好状态：`settings-preferences-loading`、`settings-preferences-unavailable`、`settings-preferences-pending`、`settings-preferences-persisted`、`settings-preferences-failed`。
- 字体／主题：`settings-font-requested`、`settings-selected-accent`、`settings-font-resolution`。
- 语法资源：`settings-syntax-resources-none`、`settings-syntax-resources-count`、`settings-resource-diagnostics`、`settings-syntax-option`、`settings-syntax-stored`、`settings-syntax-stored-detail`。
- 操作 custody 呈现：`settings-operation-not-started`、`settings-operation-unconfirmed`、`settings-operation-running`、`settings-operation-admitted`、`settings-operation-completed`、`settings-operation-failed`、`settings-previous-owner`、`settings-external-running`、`settings-external-completed`、`settings-external-failed`。

## 集成需求

### 窗口 locale 接线（必须）

新增 API：

```rust
pub fn set_copy(&self, copy: view::copy::SettingsCopy)
pub type SettingsCopy =
    Rc<dyn Fn(MessageId, &[(&'static str, String)]) -> String>;
```

客户端创建 SettingsPanel 后，在组件上下文内调用一次。回调读取现有窗口的响应式 locale/I18n authority，并将每个参数转成 `UiValue::Text` 后调用 `I18n::tr(id, &args)`。例如现有 `ReadSignal<Rc<RefCell<I18n>>>` 可在回调中 `with` 读取。不要创建第二套 locale 偏好或 preference writer。回调必须读取 signal，不能只捕获初始化时的语言快照。

尚未接线的调用者仍通过 MessageId 目录使用英语；**未完成该接线时，选择简体中文不会让设置页随窗口语言切换**。本页面代理不修改客户端集成文件。

### 全窗口／资源

- 保持客户端现有 `settings_open` 隐藏工作区内容的行为；设置自身 `panel()` 负责可见性与 Done。不要为分类切换卸载／重建 SettingsPanel 或其他工作区 owner。
- 原有 syntax resource owner 仍通过现有 attach API 接 catalog/actions；本次不新增资源服务、文件选择器或虚假操作。
- 终端字体仍仅存偏好与样例，不代表 live terminal 字体已经接入。

## 验证

最终命令（后台任务 `b229299fd`）按顺序执行：

```sh
cargo fmt -p octarium-ui-settings
cargo ck -p octarium-ui-settings
cargo clippy -p octarium-ui-settings --all-targets -- -D warnings
cargo nextest run -p octarium-ui-settings --lib
cargo nextest run -p octarium-i18n --lib
```

最终 `b229299fd` 结果：

| 命令 | 真实结果 |
| --- | --- |
| `cargo fmt -p octarium-ui-settings` | 通过 |
| `cargo ck -p octarium-ui-settings` | 通过 |
| `cargo clippy -p octarium-ui-settings --all-targets -- -D warnings` | 通过 |
| `cargo nextest run -p octarium-ui-settings --lib` | **29/29 通过** |
| `cargo nextest run -p octarium-i18n --lib` | **失败，7 通过／1 失败，13 未执行**；失败不在 settings key |

```text
Failure {
    locale: "en-US",
    key: "terminal-exited-code",
    detail: "fixture case 0: unknown fixture argument code",
}
```

这是终端页面 key 的共享 fixture 问题，不在本页所有权内，未修改。英中注册表／变量一致性校验已通过。另起 `bea94c6ef` 运行 `cargo nextest run -p octarium-i18n --lib --no-fail-fast`：**21 项全部执行，20 通过、1 失败**，唯一失败仍是上述 `terminal-exited-code` fixture。不能宣称 i18n 全部通过。

上一轮 `bc64d3d8b`：fmt、check、clippy 均通过；settings 29 项中 28 通过、1 失败，失败输出：

```text
assertion failed: ui.inputs.contains_key(&input)
```

空输入不保证产生 `InputValue` 挂载消息，已将该测试改为比较中文翻译后的同一输入节点 ID，不依赖空值的冗余挂载通知。该失败中断了命令链，所以上一轮未执行 i18n；最终重跑包含 i18n。

`b35d97a85`：fmt、check、clippy 通过，settings **29/29 通过**；i18n 的注册表／英中变量一致性通过，但格式 fixture 校验报错：

```text
Failure {
    locale: "en-US",
    key: "settings-external-completed",
    detail: "fixture case 0: unknown fixture argument request",
}
```

未修改共享 fixture，改为使用其已有参数名，并同步英中 settings block 与本页调用：请求号 `id`、旧 owner 说明 `summary`、字体请求／生效 `setting`／`value`、目录修订 `used`／`window`、模式 `state`、详情 `reason`。`b229299fd` 重跑验证此修复。自动诊断提及其他页面 `crates/ui/ui-sessions/src/composer/view/controls.rs` 的旧错误，按所有权规则未修改。

开发中曾出现测试编译错误，已修复：

```text
error[E0599]: no variant, associated function, or constant named `Change` found for enum `nsh_core::EventKind` in the current scope
```

实际 API 为 `EventKind::ChangeText`，payload 使用 `EventPayload::Text { text, count }`。另修正 Composition 的公开导入路径为 `nsh_core::element::Composition`。生产源 LSP 检查未发现错误；测试组件的 PascalCase 是 `#[component]` 宏入口风格，不能替代 clippy/测试结论。

按照共同规则只跑本 crate 与 i18n，不运行全工作区验证；并发其他页面错误不越界修复。

## 需要原生窗口检查

1. 宽窗／窄窗断点、标题／Done／返回、长内容滚动、深浅主题及主题色 selected 可辨识。
2. 中文长文案、长字体名、长诊断和资源 ID 不挤压／溢出；键盘 Tab 顺序、焦点环、VoiceOver 名称和隐藏分类不可交互。
3. 系统 IME 实际组合输入期间切换分类、Done、重置／应用、资源操作应被阻止；结束后恢复。近似引擎注入事件测试不构成 AppKit IME 证明。
4. 设置反复打开、窄宽互换保留草稿；客户端工作区只隐藏不重建，会话／终端／编辑器状态不丢失。
5. 接好窗口 locale 回调后，切换英语／中文即时更新标题、分类、状态、无障碍名称，不重建输入、不改变 custody。
6. 未保存／失败／Retry 的真实存储回执；语法 owner 更换与旧请求迟到；字体实际 fallback、终端尚未接入的说明。
