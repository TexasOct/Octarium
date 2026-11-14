# r-files：Modern 第 4 波文件与只读 Git 交接

> 状态：**历史**证据。以下交接状态与测试结果只按所记候选、时间和平台成立；最新进展见 [当前状态](../../current-status.md)。

状态：**HANDOFF_READY，进入 R5 整合／独立 reviewer**。这是获准边界内的源码交接，不是最终 Modern 视觉、浏览器／多模态或原生验收通过。C36 同步行号与精确源码字型仍未完成，已通过实际父会话确认可诚实交接；没有以假行号、假控件或另一个文本渲染器冒充完成。

本报告按照本次 Output 的唯一权威路径写入 `/tmp/octarium-modern-waves-20261112/r-files-result.md`，没有另写同名仓库报告。父可据此整合 dispatch 记录。

## 0. 边界、输入与依赖

- 唯一实现范围：`crates/ui-files/src/view/**`、`crates/ui-files/README.md`，以及 i18n 三文件内 `dispatch:r-files` 区块的精确单项插入。没有修改 `FilesModel`：其 `active_file`／`files_composing` 默认接口已经存在于实际输入。
- 已读取 execution、portable owner/protocol、项目与 crate 文档、UI/设计契约、实际历史 design guide 全文、dispatch README/constraints/hierarchy/r-files 和已完成的 r-foundation 及前序交接。以 `docs/previews/modern.html` 的几何／颜色为最高视觉来源；没有恢复旧 GPUI 实现。
- 实际输入：HEAD `d9a9b17f900eccc2cd8ffaf43122990a53a3f793`，以及父交付的 682 项脏输入，不是干净 HEAD。
- 开工证据：`/tmp/octarium-modern-waves-20261112/r-files-input.json`、`/tmp/octarium-modern-waves-20261112/r-files-input-status.z`、`/tmp/octarium-modern-waves-20261112/r-files-input-tracked.patch`，授权文件输入副本在 `/tmp/octarium-modern-waves-20261112/r-files-input/`。
- 最终增量供独立审查：`/tmp/octarium-modern-waves-20261112/r-files-incremental.patch`；保全结果：`/tmp/octarium-modern-waves-20261112/r-files-preservation-final.json`。
- HEAD 未变；输入中已跟踪文件无删除，范围外文件哈希无变化。三个 i18n 文件各区块之外逐字未变。
- **没有 git 写操作／暂存／提交。** 输入本来已有 **630 个 staged paths**，所以不能声称仓库无暂存文件；`.git/index` SHA-256 始终为 `fde8b15074b2e7406ed7bcc32a82f37be103b9a053853c9b8ca6ef88e56fcaa7`。报告 JSON 的 `noStagedFiles:false` 如实表达现状，不代表本轮新增暂存。
- 未改 theme、manifest、lock、client、行为 owner 或其他 feature；未删除他人文件，未终止既有用户 UI、daemon 或旧 cargo 作业，未启动嵌套 agent。

## 1. 交付与精确 API（constraints §3.3）

从 `octarium_ui_files::view::editor` 导出，实现在 `crates/ui-files/src/view/editor/body.rs`：

```rust
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FileTabLabel {
    pub name: String,
    pub directory: String,
    pub dirty: bool,
}

pub fn editor_tab_label(current: Current) -> Memo<Option<FileTabLabel>>;

pub fn editor_body(
    current: Current,
    syntax: Option<SyntaxService>,
    visible: Memo<bool>,
    composing: Signal<bool>,
    copy: ReadSignal<Rc<std::cell::RefCell<octarium_i18n::I18n>>>,
) -> impl IntoElement;
```

`Current` 保持已有 `Rc<dyn Fn() -> Option<Editor>>`。参数与既有 `editor_panel` 一致；旧入口、`files_panel`、`git_panel`、`git_panel_localized` 的公开签名不变。旧 `editor_panel` 继续使用旧头部／标签路径；共享私有 `document_surface(..., modern)` 复用原输入与行为管线，现代分支不渲染第二个页头、文档标签条或卡片。

- `editor_tab_label` 按当前 actor 的活动 canonical document 投影文件名、相对目录和脏状态；没有文档时为 `None`，不另建打开文件集合。与现有入口一致按 16ms 采样，只有标签实际变化才更新其 signal，再由窄 `Memo` 对外暴露。
- `editor_body`：FileMode → 原生输入／既有预览 → 页脚。FileMode 提供源文件／预览、当前保存／只读状态与真实 Save／CheckDisk／RetryLoad／Close 流程；冲突、删除、关闭确认仍在原有管线。页脚显示检测到的语言（或本地化纯文本）与 UTF-8。
- 文档 keyed identity 仍为 `(workspace, file, incarnation)`。Source／Preview 只改变样式；原 `Input`、local text、pending EditAck、composition ownership 和 actor 版本屏障没有换成另一套状态。
- 文件树移除依赖整行快照的 `dynamic`；`each` 以 `(FilesScope, TreeProjectionKey)` 稳定持有节点，文本／展开／选中／disabled 状态响应更新。目录真实 `AccessibilityState.expanded`，不借 selected 冒充展开。文件打开仍发送捕获 scope 与真实 `WorkspaceFileId`，不依赖 session 选择；scope/request/workspace/composition 的双重 admission 不被绕过。
- 刷新使用既有 `icon_action`。只有真实目录提供 refresh AX label；隐藏 Sentinel 不再冒充同 path 目录的刷新动作。严格回归同时检查 label 唯一、NodeId 不变和 latest Collapse action。
- Git 不新增写能力：工具行／刷新、分组计数、状态字母在文件名前、真实变更颜色。保留 index/worktree/conflict 独立投影、原始 byte-path identity、历史固定目标与 immutable diff 权限 fence；没有暂存、提交、构造计数或假状态。

### R5 最小接线

1. 将文件标签 PaneBody 从兼容入口切到 `editor_body`；同 workspace 持有原 `Current` 与 composition pin，以 `visible` 隐藏而非卸载。
2. PaneHeader 读取 `editor_tab_label(current.clone())`，把名字／目录／dirty 接到已有文件标签；标签 identity 仍来自 shell 的 workspace/file，不用 label 做 key。
3. Files Inspector 用已有 `open` callback 接 PaneItem::File，当前文件与 composition 接既有 `FilesModel` seams。
4. 保留旧入口直至消费者全部切换；内部 actor Close 与外部 presentation-tab close 的生命周期一致性是已知 shell/R5 接线项，不在本轮 client 越权修复。

## 2. constraints §1 样式／产品约束

### §1.1 值来源

新代码只用 theme 的 `space`／`dimension`／`typography`／`ColorRole`，透明底只用允许的 `AdaptiveColor::TRANSPARENT`；没有新增原始色值、尺寸 token、依赖或 breakpoint。

实际应用了 foundation 的 FILE_TREE_INSET_X、FILE_ROW_INSET、FILE_ROW_GAP、FILE_TREE_INDENT、FILE_MODE_*、FILE_SOURCE_*、FILE_FOOTER_*。例如 tree inset 12.75pt、row inset 9pt/gap 7.5pt、mode inset 15×8.25pt、footer 18×9.75pt。文件树行由 FILE_ROW 行高加 padding 形成约 36pt，接近任务的约 34pt；实际原生字体几何仍须对照。

**未伪称精确：** 现有 `typography::CODE` 是 13pt/20pt，而预览源码 `.86rem/1.95` 为 12.9pt/25.155pt。不能在本 feature 直接写字号／行高，也没有改 theme；建议 R5 增加专用 FILE_SOURCE type role 后再接入。

### §1.2 表面／层级

现代 body 不调用 modern_pane／modern_card，不增加标题或嵌套卡片；只在 mode/footer 用既有 soft-border 分隔。Files 与 Git 只提供 InspectorBody 内容；Pane/Inspector 卡片与 Header 归 shell。选中与 hover 只改背景／前景，不改变布局尺寸；无新增阴影、模糊或渐变。

### §1.3 控件

模式与目录主行使用既有 `row` 配方，其 control_feedback 保留 rest/hover/pressed/focus/disabled。文件行与模式选中态覆盖为预览 inset，选中 hover 不倒退为 Raised；图标刷新与真实命令沿用既有 icon_action／动作配方。目录为单一可聚焦 button-role View，真实 expanded；文件选中 state 与 composition-disabled 不重建节点。所有图标命令有本地化 AX 名，状态同时有文字／状态字母。OS 键盘激活、焦点环和 native AX 未以 mounted 测试冒充验收。

### §1.4 i18n

仅新增 `MessageId::ModernFileUtf8 => "modern-file-utf8"`，en-US、zh-CN 同为 `UTF-8`、无参数，均在 own `dispatch:r-files` markers 内。其余可见固定文案与 AX 名复用已有 typed MessageId，真实文件名、路径、错误和 Git 状态是模型内容；无本地文案枚举或不匹配的双语参数。

### §1.5 产品诚实

只有 actor 支持的动作；不增加 Wrap、未经支持的 Git 操作或演示数据。明确不绘制不能与真实 source selection／滚动同步的假行号；未把源码检查称作 live native acceptance。

## 3. constraints §2 类型／响应式／NSH／测试

### §2.1 类型

新模块 `body.rs` 由 `mod body;` 注册；未新增 `#[path]` 生产模块、依赖、allow(dead_code/unused)、生产 panic/expect/unwrap 或公开签名破坏。i18n 句柄完整、signal 按值传递；Mode 只是即时传参对象，不存新的回调权威。

### §2.2 响应式与保留身份

派生 directory/file/selected/available/empty-copy 用 Memo。新增 `dynamic` 只读取窄 locale-derived empty-copy Memo，不观察整个 Model。原生编辑器始终 keyed by workspace/file/incarnation；tree keyed by scope/key，不以名称／下标重建。文件切换／预览隐藏不改变输入 custody；异步 snapshot 只有在无 composition 且满足 pending 编辑版本时才能同步本地文本，命令仍带 scope/incarnation，不重放旧请求。

### §2.3 NSH 0.4 验证

使用实际安装源码 `/Users/texas/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/nsh-core-0.4.0/`、`nsh-base-0.4.0/` 核对 builder、AX、Input 与按钮实现；未猜不存在的 ButtonElement::label 或 View::h_auto。辅助 docs 工具前序故障经父批准直接核对源码；没有改用其他 agent CLI。

C36 能力缺口：原生 multiline Input 没有同步 gutter／source-scroll binding，Input 也不实现 Scrollable（见该版本 `src/element/host.rs`、`src/element/scrollable.rs`）。在当前源写权限内无法安全增加真实联动行号而不破坏 selection/IME/native custody；已通知实际父会话。尚需框架／集成能力与独立验证，不是本报告取消了 C36。

### §2.4 测试

新增／更新：

- `crates/ui-files/src/view/editor/modern_tests.rs`：通过公开 `editor_body` 挂载，中文 pending text 经四次 Preview/Source 切换保持同一 native Input NodeId，IME composition 拦截 Close；原兼容入口回归仍在。纯 tab-label 测试覆盖 canonical 文件名、含中文目录、dirty 和无活动文件。
- `crates/ui-files/src/view/files/tests.rs`：同业务目录 display-name/expanded 改变时主行和 refresh 保留 NodeId、AX expanded false→true→false、点击发最新 Collapse；aux Sentinel 不得提供冒充目录的同名刷新 label。
- `crates/ui-files/src/view/files/tests/open.rs`：selected/composition 状态改变时文件节点不重建，真实 disabled 语义与拦截点击，解除 composition 后复用节点；保留原 exact-scope/workspace 的打开与过期防护回归。
- 既有保存、冲突、删除、ABA、dirty close、no-replay、Git 固定目标和 scope 权限测试全部保留；没有通过修改行为 owner 来迁就视图。

## 4. hierarchy.md 逐项清单

| 目标 | 本轮结果 | 未完成／归属 |
| --- | --- | --- |
| WorkspaceArea → Pane → PaneHeader Tabs | 仅供 additive label API；不复制第二个头 | R5 shell 接线与最终 header/close 生命周期验证 |
| PaneBody 文件 → C35 FileMode | 已对齐：文本 Source/Preview、右侧真实状态与已有动作、token 分隔 | 实际窄宽布局／控件 native 状态仍需视觉/AX验收 |
| C36 源码 | 保留同一原生 Input；现代分支 monospace、source token inset | **未对齐：真实同步行号、12.9/25.155 精确字型；框架/theme/R5 后续** |
| C36 预览 | 复用真实 Markdown/code/plain 路径、READING_MAX=780 阅读宽度与原 scroll | 原生滚动、长文件、高 DPI、locale/主题对照开放 |
| C37 页脚 | language · localized UTF-8、quiet/type/inset、soft-border | 后端只接受文本，UTF-8 非演示选择器；最终几何开放 |
| Inspector → Header/Toolbar/Body | feature 不新增 header/card；Files/Git 在 body 内 | Shell 负责 segmented/header、卡片/overlay/breakpoints |
| C34 文件树 | 稳定 keyed 行、真实 disclosure/图标、selected inset、hover、真实 open | 最终约34pt的原生测量、滚动/键盘/AX开放 |
| C60–C63 只读 Git | 模式说明+真实刷新，分组计数，状态字母在文件名前 | 无任何 write Git 入口；native长路径/双语/主题开放 |
| §3 断点／设置／多 Pane | 不越权改布局，不卸载已有 editor | R5 560/800/1080/1250、overlay、设置切换 native 验证 |
| §5 预览专有项 | 无场景目录、假耗时、假控制或构造数据 | 无 |

## 5. 实际验证（没有静默抹掉失败）

所有 cargo 均使用实际 nightly toolchain，避免项目 wrapper 丢掉 scratch target：

```sh
export PATH=/Users/texas/.rustup/toolchains/nightly-aarch64-apple-darwin/bin:$PATH
export RUSTUP_TOOLCHAIN=nightly
export CARGO_TARGET_DIR=/tmp/octarium-modern-waves-20261112/target
CARGO=/Users/texas/.rustup/toolchains/nightly-aarch64-apple-darwin/bin/cargo
```

长任务均 bg_run，scratch target 全程相同。最终源码轮次日志：

| 命令（`$CARGO`） | 最终结果 | 日志 `/tmp/octarium-modern-waves-20261112/logs/` |
| --- | --- | --- |
| `ck -p octarium-ui-files` | exit 0，0.29s | `r-files-check-final4.log` |
| `ckt -p octarium-ui-files` | exit 0，0.34s | `r-files-check-tests-final4.log` |
| `clippy -p octarium-ui-files --all-targets -- -D warnings` | exit 0，0.46s | `r-files-clippy-final4.log` |
| `nextest run -p octarium-ui-files --lib --no-fail-fast` | **43/43 pass，0 skipped** | `r-files-nextest-final4.log` |
| `fmt -p octarium-ui-files -- --check` | exit 0，无差异 | `r-files-fmt-final4.log` |
| `nextest run -p octarium-ui-files --lib -E 'test(same_identity_directory_updates_expanded_semantics_without_remounting)' --no-fail-fast` | 5 次独立执行全部 pass，其他42项各次为过滤跳过 | `r-files-disclosure-repeat-1.log` … `r-files-disclosure-repeat-5.log` |
| `nextest run -p octarium-i18n --lib --no-fail-fast` | **21 run，20 pass，1 fail**（范围外既有 fixture，下述） | `r-files-i18n-final.log` |

使用 rustfmt 只格式化本轮修改的七个 owned Rust view 文件，`--edition 2024 --config skip_children=true`，没有 broad formatting。i18n 新 enum 行没有触发额外格式变更。LSP 对八个改动路径报告 0 diagnostics，但仅2个确认 clean、6个 inconclusive，不能当作八文件皆 clean 的证据；以上 cargo 检查为实际验证依据。

### 范围外 i18n 失败（R5 已知）

`crates/i18n/src/catalog/tests/contract.rs:319:45`：

```text
Failure {
    locale: "en-US",
    key: "terminal-exited-code",
    detail: "fixture case 0: unknown fixture argument code",
}
```

这是既有 terminal message 的 fixture 缺 `code` 分支，不是新增 `modern-file-utf8`（无参数）的错误。父已知 R5 负责最小修复；本 worker 没有越权修改 i18n contract tests，仍保留真实失败。其余20项通过，包括 key 集与双语形状验证。

### 过程中发现且已修复的问题

- check2 `ColorRole::Transparent` E0599：改为规范允许的 `AdaptiveColor::TRANSPARENT`；check3 available closure moved E0382：改为窄 Copy Memo；clippy unnecessary to_path_buf：按 canonical path 借用。最终全部通过，原日志保留。
- 新严格 identity 回归曾在 final/final3 失败：Refresh directory src 同名节点75/103，先前误判 Button 重建。实际是隐藏 Sentinel 沿用了同目录 path 和 refresh AX label，HashMap 取错节点，非真实目录自身 remount。已仅真实目录提供 refresh label、恢复 canonical icon_action，并新增 label 唯一断言；最终全套与五次重复验证通过。失败日志保留在 `r-files-nextest-final.log`、`r-files-nextest-final3.log`、`r-files-disclosure-debug2.log`。
- i18n 编辑前 read-coverage guard 曾拒绝 ctx_execute-only 的读取覆盖；按父指示用普通 read 短读 own marker 后恢复成功。没有重复失败、provider切换或CLI替代。

## 6. 必须保留的集成／原生开放项

1. **C36 真 gutter/source-scroll 与精确 typography 未完成。** 当前纯 Input 无对应能力。R5 必须安排真实能力、theme FILE_SOURCE token 及 selection/IME/scroll 联动验收；不能通过静态画行号隐藏问题。
2. client 接线尚未在本轮范围内进行；R5 用 additive API 切换 PaneBody／PaneHeader，检查内部文件关闭与外部展示标签生命周期。
3. i18n terminal fixture 需授权 owner 最小修复，之后重跑21项。
4. 必需 reviewer gate 尚未执行。最终 workspace 验证与 browser/native/multimodal live acceptance 由父整合后进行。
5. 没有本轮截图、浏览器对照、真实 native UI 输入、OS AX/keyboard、真实中文 IME、undo/selection/caret、长文件滚动、主题／双语／宽窄／短窗／overlay 与 backend 实测证据。Mounted NodeId 和文字回归只能说明 harness 中的保留行为，不能代替这些验收。

## 7. 结构化验收记录

```acceptance-report
{
  "criteriaSatisfied": [
    {
      "id": "criterion-1",
      "status": "satisfied",
      "evidence": "已在r-files授权view/README/i18n markers内交付additive APIs、保留输入/文件树与只读Git；最终43/43和ck/ckt/clippy/fmt通过。父批准C36框架/精确字型缺口诚实交接，未声称其完成或最终native验收通过。"
    },
    {
      "id": "criterion-2",
      "status": "satisfied",
      "evidence": "输入/最终哈希与index保全、相对于实际脏输入的增量patch、全部最终/失败日志和逐项hierarchy/constraints清单齐备；独立review gate仍开放。"
    }
  ],
  "changedFiles": [
    "crates/ui-files/src/view/editor/body.rs",
    "crates/ui-files/src/view/editor.rs",
    "crates/ui-files/src/view/editor/modern_tests.rs",
    "crates/ui-files/src/view/files.rs",
    "crates/ui-files/src/view/files/tests.rs",
    "crates/ui-files/src/view/files/tests/open.rs",
    "crates/ui-files/src/view/git/presentation.rs",
    "crates/ui-files/README.md",
    "crates/i18n/src/message.rs",
    "crates/i18n/locales/en-US.ftl",
    "crates/i18n/locales/zh-CN.ftl",
    "/tmp/octarium-modern-waves-20261112/r-files-result.md"
  ],
  "testsAddedOrUpdated": [
    "crates/ui-files/src/view/editor/modern_tests.rs: 公开modern body保留native input/pending中文文本/IME admission与canonical tab label",
    "crates/ui-files/src/view/files/tests.rs: 同身份目录真实expanded、稳定NodeId/latest action和唯一refresh AX label",
    "crates/ui-files/src/view/files/tests/open.rs: selected/composition反应更新、稳定文件节点与禁用行为"
  ],
  "commandsRun": [
    {"command":"cargo ck -p octarium-ui-files","result":"passed","summary":"final4 exit 0"},
    {"command":"cargo ckt -p octarium-ui-files","result":"passed","summary":"final4 exit 0"},
    {"command":"cargo clippy -p octarium-ui-files --all-targets -- -D warnings","result":"passed","summary":"final4 exit 0"},
    {"command":"cargo nextest run -p octarium-ui-files --lib --no-fail-fast","result":"passed","summary":"final4 43/43 passed, 0 skipped"},
    {"command":"cargo fmt -p octarium-ui-files -- --check","result":"passed","summary":"final4 exit 0"},
    {"command":"cargo nextest run -p octarium-ui-files --lib -E 'test(same_identity_directory_updates_expanded_semantics_without_remounting)' --no-fail-fast (5 executions)","result":"passed","summary":"每次1 passed, 42 filtered skipped"},
    {"command":"cargo nextest run -p octarium-i18n --lib --no-fail-fast","result":"failed","summary":"21 run:20 pass; terminal-exited-code fixture case 0: unknown fixture argument code；范围外既有R5项"},
    {"command":"final input/index/marker preservation audit","result":"passed","summary":"HEAD/index unchanged; no baseline deletions or outside-scope changes; i18n marker exteriors byte-identical"}
  ],
  "validationOutput": [
    "/tmp/octarium-modern-waves-20261112/logs/r-files-*-final4.log",
    "/tmp/octarium-modern-waves-20261112/logs/r-files-i18n-final.log",
    "/tmp/octarium-modern-waves-20261112/r-files-incremental.patch",
    "/tmp/octarium-modern-waves-20261112/r-files-preservation-final.json"
  ],
  "residualRisks": [
    "C36真实同步行号和12.9/25.155源码字型未完成；需框架/theme/R5后续，未伪造gutter",
    "R5 client切换与文件tab close生命周期尚未接线验收",
    "i18n范围外terminal fixture仍失败，需授权owner修复后重跑",
    "required independent reviewer、workspace与browser/multimodal/live native acceptance均开放"
  ],
  "noStagedFiles": false,
  "diffSummary": "仅r-files视图/README与own三处i18n marker；新增header-free body/tab-label，保持native输入与身份权威，稳定树行与真实AX，Git只读排版。",
  "reviewFindings": [
    "无未修复的本lane编译/lint/测试阻塞；C36缺口由父批准诚实交接，不等于视觉契约豁免",
    "范围外既有i18n fixture阻塞catalog全绿；独立review gate未执行"
  ],
  "manualNotes": "输入已有630 staged paths，本轮无git写操作，index SHA-256 fde8b15074b2e7406ed7bcc32a82f37be103b9a053853c9b8ca6ef88e56fcaa7保持不变。HANDOFF_READY仅指下一阶段源码交接。"
}
```
