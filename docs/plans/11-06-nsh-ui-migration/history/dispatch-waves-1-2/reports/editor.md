# Editor 页面迁移报告

## 1. 改动与 Modern 对照

本次仅编辑 Editor dispatch 授权的视图文件、新增视图子模块、`editor` i18n block 与本报告；没有改客户端接线、行为 owner、Git 页面或 Cargo 配置。工作区中其他页面及历史迁移改动不属于本次交付；未执行 Git 写操作。

| 文件 | 改动 |
| --- | --- |
| `crates/ui/ui-files/src/view.rs` | 为 `FilesModel` 新增带默认实现的 `active_file`、`files_composing`；既有客户端实现不必立即改变即可编译。 |
| `crates/ui/ui-files/src/view/files.rs` | 保留原树投影及请求/scope 校验；保留目录层级并按主题间距缩进。目录使用 disclosure + folder/folder-open，文件使用 file-text，刷新使用 refresh-cw。采用共享按钮的 hover/selected/disabled 状态；展开空目录显示已有空文件夹文案。加载、错误、离线、未选工作区与操作的可访问名称改用 typed copy。 |
| `crates/ui/ui-files/src/view/editor.rs` | 空文件页使用 `style::empty_state`；头部弱化目录、强调文件名，显示保存状态；Source/Preview 使用 code/eye 的 `icon_action` + selected；Save、Check disk、Retry、Close 使用真实既有 actor intent。冲突、删除和待关闭提示显示既有提示文案，保留确认动作。页脚显示语法检测语言、保存状态和可编辑性。 |
| `crates/ui/ui-files/src/view/files/modern_tests.rs` | 补充扁平树深度、展开空目录、折叠、过期 scope 过滤与 trait 默认值测试。 |
| `crates/ui/ui-files/src/view/editor/modern_tests.rs` | 补充 Markdown/Code/Plain 预览选择、保存状态优先级，以及 Source/Preview 往返保留同一个原生 input 节点与缓冲文本、组合输入阻止关闭的 mounted 测试。 |
| `crates/i18n/src/message.rs`、`crates/i18n/locales/en-US.ftl`、`crates/i18n/locales/zh-CN.ftl` | 仅在 `dispatch:editor` block 内追加 15 个 typed copy 条目。 |

### 已对齐

- 带 disclosure、文件夹/文件图标和层级缩进的树；共享主题控件的悬停底色、选中底色，无位移动画。
- 编辑器路径层次、保存状态、真实 Save/Close、Source/Preview 选中态和无文件空状态。
- UI 使用现有 `ui-theme` 图标族、配方、颜色角色与间距/尺寸 token；没有引入 atom-material-icons 或新公共配方。
- 保留以 workspace/file/incarnation 为 key 的文档和原生 input。切换预览只改变显示状态，不替换 input；本地 pending edit/actor acknowledgment 桥接保持不变。
- `follow_syntax` 与 `ui-syntax` 接线保持不变。点击 Preview 时，Markdown 文件选择 Markdown，已检测语法的文件选择 Code，其余为 Plain，读取同一份当前文本。
- actor 的英文诊断状态不再直接作为状态文案展示；保存中、冲突、删除、失败、未保存/已保存由 flags 映射到 `FileStatus*`。非 editable 不是可靠的 loading 标志，使用只读源文件提示，避免只读文档永久显示加载中。

### 未对齐或需说明

- 文件树当前文件的持久选中态以及组合输入时的即时 disabled 外观，需要客户端提供下面两个新增 model 投影；默认实现不显示选中态、不新增禁用状态，但现有 admission-side 导航拒绝仍在。
- 保留生产已有的 Check disk、Retry、冲突 Reload/Overwrite、删除后 Recreate、关闭确认操作，没有为了贴合静态预览而删去真实工作流。没有增加新建文件、演示文件、只读切换或无后端支持的菜单。
- 目录只作弱化路径与强调文件名展示，不伪装成可点击的路径导航；没有添加尚不存在的路径导航 owner。
- Markdown 链接保持 inactive；代码高亮仍依赖客户端实际注入的语法目录，不提供虚假的语言标签。
- 没有在真实原生窗口中进行视觉、焦点、屏幕阅读器或 IME 人工验收；mounted 测试不等价于这些验收。

## 2. 新增 i18n key

以下条目在 MessageId 与 en-US/zh-CN 中成对追加：

- `FileEditorEmptyTitle` / `file-editor-empty-title`
- `FileEditorEmptyHint` / `file-editor-empty-hint`
- `FileBrowserNotReady` / `file-browser-not-ready`
- `FileToggleDirectory` / `file-toggle-directory`（`path`）
- `FileRefreshDirectory` / `file-refresh-directory`（`path`）
- `FileOpenPath` / `file-open-path`（`path`）
- `FileActivatePath` / `file-activate-path`（`path`）
- `FileContentsPath` / `file-contents-path`（`path`）
- `FileCheckDisk` / `file-check-disk`
- `FileRetryOpen` / `file-retry-open`
- `FileSaveAndClose` / `file-save-and-close`
- `FileKeepOpen` / `file-keep-open`
- `FilePreviewReadOnly` / `file-preview-read-only`
- `FileSourceEditable` / `file-source-editable`
- `FileSourceReadOnly` / `file-source-read-only`

继续复用现有 `FileStatus*`、`FileShowSource`、`FileShowPreview`、`FileSave`、`FileClose`、冲突/删除/关闭提示与目录状态 keys。后台返回的文件名、路径和错误诊断保留为数据，不伪造翻译 key。

## 3. 集成需求

既有 `files_panel(...)`、`editor_panel(...)` 签名不变；没有新 panel 入口。客户端应在 `FilesModel` 实现中覆写：

```rust
fn active_file(&self) -> Option<&octarium_domain::workspace::WorkspaceFileId>;
fn files_composing(&self) -> bool;
```

- `active_file` 返回**当前选中 workspace** 的 editor projection 中的 active canonical file；不能返回其他 workspace 或过期 request 的活动文件。视图比较其 canonical 相对路径，并使用共享按钮的 selected 样式。
- `files_composing` 投影客户端现有 file composition pin，与传给 `editor_panel` 的 `composing: Signal<bool>` 表达同一状态，并随 model 发布。不要另造 composition owner。
- `files_panel` 的 `open`/`submit` 仍由 App 拥有，继续执行原有 scope/admission/组合输入校验；这两个新方法不是替代后端和导航 admission 的权限检查。
- `editor_panel` 仍接收 `current: Current`、`syntax: Option<SyntaxService>`、`visible: Memo<bool>`、`composing: Signal<bool>`、本地化 `copy`。无需改变客户端现有 editor/syntax owner。

未修改 `apps/octarium-client/**`，集成由主会话完成。

## 4. 验证

全部验证任务已结束。包含新增原生 input 保持测试的最终重跑 `b57538f12`：`cargo ck` exit 0，`cargo ckt`、nextest、Clippy 均 exit 101，仍被并发 Git 测试编译阻塞；没有执行成功的测试结果，不将新增测试记为通过。

最终重跑错误位置：

```text
crates/ui/ui-files/src/view/git/tests/authority.rs:46:74: error[E0599]: no associated function or constant named `new` found for struct `octarium_api::ServiceId` in the current scope
crates/ui/ui-files/src/view/git/tests.rs:81:37: error[E0599]: no associated function or constant named `new` found for struct `octarium_api::ServiceId` in the current scope
crates/ui/ui-files/src/view/git/tests.rs:172:47: error[E0507]: cannot move out of an `Arc`
```

前一次完整 scoped 验证 `bee98bd75`（含 i18n）结果如下：

| 命令 | exit | 当次真实结果 |
| --- | --- | --- |
| `cargo ck -p octarium-ui-files` | 0 | 通过。 |
| `cargo ckt -p octarium-ui-files` | 101 | Git agent 测试编译失败，见下。 |
| `cargo clippy -p octarium-ui-files --all-targets -- -D warnings` | 101 | 同一 Git 测试编译失败。 |
| `cargo nextest run -p octarium-ui-files --lib` | 101 | 同一 Git 测试编译失败，未运行测试。 |
| `cargo nextest run -p octarium-i18n --lib` | 100 | 7/21 已运行：6 passed、1 failed；其余 14 未运行。失败为 Git 新 key 的 fixture 参数，与 editor block 无关。 |

```text
crates/ui/ui-files/src/view/git/tests.rs:26:199: error[E0599]: no associated function or constant named `new` found for struct `ServiceId` in the current scope
crates/ui/ui-files/src/view/git/tests.rs:57:73: error[E0507]: cannot move out of an `Arc`
FAIL octarium-i18n catalog::tests::contract::shipping_messages_format_without_fallback
locale: "en-US", key: "git-diff-limit", detail: "fixture case 0: unknown fixture argument actual"
```

以上均未越权修复；由 Git owner/集成会话处理。

已完成的辅助检查：

- `lens_diagnostics` 对编辑器、树和新测试文件的主动 LSP 检查：0 diagnostics；不替代 cargo 检查。
- 对 5 个授权 Rust 文件执行 `rustfmt --edition 2024 --config skip_children=true ...`，随后同文件 `rustfmt --check`：exit 0。使用 `skip_children` 避免顺带改写 Git agent 的子模块。
- `cargo fmt -p octarium-ui-files -- --check`：exit 1。当次输出是 Git agent 的 `crates/ui/ui-files/src/view/git/presentation.rs` 等并发文件格式差异，共 975 行；未替其他 agent 格式化这些文件。
- 较早编译发现并已修复本次视图中的不受支持 `.label(...)` / `.h_auto()` builder 调用，分别改用 `.accessibility_label(...)` 与现有 row 配方。修复后的 `bc5cea71a` 检查：`cargo ck` exit 0；`cargo ckt` exit 101，阻塞在并发 Git 测试：`crates/ui/ui-files/src/view/git/tests.rs:30:60: error: no rules expected \`>\`: no rules expected this token in macro call`。更早快照还报告过 Git 页面临时缺少 `for_each`、`mod tests` 文件；未越界修改 Git 文件。

## 5. 原生窗口待检查

1. Editor 页面和辅助卡片 Files 段在窄/宽窗口、长路径、中英文本及浅/深主题下的层级、截断、换行与按钮密度。
2. 目录折叠/展开/刷新、空目录、加载、错误和过期请求后行状态；客户端接线后的当前文件选中态和 IME 导航禁用态。
3. Source/Preview 往返后的原生选择区、滚动位置、焦点和中文 IME marked text；组合输入期间切页、关闭及树操作必须保留原有保护。
4. Save、磁盘变更冲突、文件删除 Recreate、Save-and-close/Discard/Keep-open 的完整真实流程，包括异步失败。
5. Source/Preview、Save/Close、树行和刷新按钮的键盘 Tab 顺序、可见 focus、Enter/Space 激活以及屏幕阅读器名称/状态。
6. Markdown、已识别代码、未知文本和语法目录更新后的预览；确认没有重复注册高亮器、没有把未识别内容冒充高亮。
