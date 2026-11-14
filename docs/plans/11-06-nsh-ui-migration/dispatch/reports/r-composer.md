# r-composer：Modern 输入区局部实现交付

> 状态：**历史**证据。以下交接状态与测试结果只按所记候选、时间和平台成立；最新进展见 [当前状态](../../current-status.md)。

**状态：HANDOFF_READY（仅本波源码交接就绪；独立评审、R5 集成与真实原生视觉验收仍未完成）。**

本报告按本次任务最后指定的权威输出路径保存，不另建或覆盖旧的 dispatch 报告。范围为 Wave 4 `r-composer`，依赖已完成的 `r-foundation`；未承接其他页面、theme 修复、native custody 或后端变更。

## 1. 输入、所有权与保全证据

- 仓库：`/Users/texas/Workspace/minipi-ui`。
- 实际输入不是干净 HEAD：`d9a9b17f900eccc2cd8ffaf43122990a53a3f793` 加原始 **682** 条 dirty entries；前序波次的交付一并保留。
- 原始 index SHA256：`fde8b15074b2e7406ed7bcc32a82f37be103b9a053853c9b8ca6ef88e56fcaa7`。最终检查仍相同；原来 **630** 个 staged 路径未移除、未新增 staging。没有执行 git 写操作、reset、stash、restore、commit 或删除其他人的文件。
- 自己修改前的 12 个已有文件副本：`/tmp/octarium-modern-waves-20261112/composer-before/`；另新增一个 `panel/tests.rs`。
- 候选 13 个源码/README 文件 SHA256：`/tmp/octarium-modern-waves-20261112/r-composer-candidate-sha256.json`。最后一组检查前冻结，结束后 `candidateHashMismatches=[]`。
- 相对实际接手输入而非 HEAD 的局部 diff：`/tmp/octarium-modern-waves-20261112/r-composer-owned-delta.patch`。
- 禁改区域保全：`/tmp/octarium-modern-waves-20261112/r-composer-preservation.json`。28/28 个 native/custody/controller/manifest/lock 文件的 blob 与执行记录原始 dirty patch 相同（以 rename-aware blob 比较，不以不同路径产生的 patch 文本比较）。
- 宿主、公开签名、index 检查：`/tmp/octarium-modern-waves-20261112/r-composer-invariants.json`。
- 未启动或停止用户 UI/daemon；未终止旧 cargo 作业；未引入依赖或修改 manifests/lock；未运行全仓格式化。

## 2. 实际变更清单

1. `crates/ui-sessions/src/composer/view.rs`：更新视图边界说明，内部 i18n 别名使用 `Translations`，公开接口不变。
2. `crates/ui-sessions/src/composer/view/panel.rs`：阅读宽度居中、Modern 输入框边框/圆角/实底/focus-within、稳定的 66pt 原生宿主、模型/思考工具行、真实 Stop/Send、安静状态和诚实键位说明；短高度只改宿主尺寸，不换树。
3. `crates/ui-sessions/src/composer/view/panel/tests.rs`：新增 3 个局部回归测试。
4. `crates/ui-sessions/src/composer/view/controls.rs`：权限、Agent/连接及必要状态保留在独立受限 shelf；没有真实内容时隐藏 shelf，避免工具行下方留下空白条。
5. `crates/ui-sessions/src/composer/view/selectors.rs`：Model/Thinking 移到透明工具行，仅显示真实当前值；Thinking 使用 brain 图标；Agent/连接不冒充当前模型选择；状态/错误保留；沿用已有菜单键、快照、动作和禁用判断。
6. `crates/ui-sessions/src/composer/view/queue.rs`：真实 recovery/permission-timeout/stop 回执独立透明区域，最大占可用高度约 25%，无伪造队列条目或按钮。
7. `crates/ui-sessions/src/composer/view/attachments.rs`：保留真实附件及原有 occurrence/source/fence 删除动作，去掉覆盖共享 recipe 的重复状态皮肤。
8. `crates/ui-sessions/src/composer/view/permissions.rs`：只改表面与共享 action recipe；Cancel-first、原始选项和 admission/custody 完整保留。
9. `crates/ui-sessions/src/composer/view/completion.rs`：沿用键盘和滚动显露逻辑；Overlay 实底，共享 row 状态、正确 selected AX 状态、固定布局 focus。
10. `crates/ui-sessions/README.md`：仅更新 composer 视图段，说明 toolbar/shelf/receipts、单原生宿主及真实能力边界。
11. `crates/i18n/src/message.rs`、`crates/i18n/locales/en-US.ftl`、`crates/i18n/locales/zh-CN.ftl`：各自 `dispatch:r-composer` 标记内只新增一条 typed 双语提示。

## 3. 精确接口与集成契约

### 3.1 公开签名：保持原样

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

```rust
#[derive(Clone)]
pub struct AgentActions {
    pub disabled: Rc<dyn Fn(&SettingChoice) -> bool>,
    pub create: Rc<dyn Fn(SettingChoice)>,
}
```

没有新增公开 API、跨 crate 依赖或原生属性。内部新增/调整的视图辅助接口仅为 `pub(super)`：

```rust
pub(super) fn toolbar<M: ComposerModel>(
    state: Composer<M>, actions: AgentActions, copy: Translations,
) -> impl IntoElement

pub(super) fn settings_feedback<M: ComposerModel>(
    state: Composer<M>, copy: Translations,
) -> Memo<String>

pub(super) fn status<M: ComposerModel>(
    state: Composer<M>, available_height: Signal<f32>,
) -> impl IntoElement
```

### 3.2 生命周期、键、IME 与禁用边界

- `native(macos::NAME)` 仍只有一处，始终挂载；`proposal`、`completion`、`fontFamily` 属性及 native-event 转发在空白归一化后与接手版本完全一致。`short`/附件变化只派生高度，不重建 editor。
- `Composer`、native `macos.rs`、`binding/edits/completion/protocol/port/state`、controller 均未修改；没有更改 source/generation/request/snapshot 保护、ACK、FIFO、权限或提交时序。
- completion 保持 `(intent.menu(), intent.command.clone())` 键及 `reveal_selected` 测量逻辑。菜单保留既有目标快照、相邻分组、choice ID、source 和 captured action，不将旧菜单指向新 session。
- 真实 `send_disabled()`、`stop_disabled()`、`stop_active_work()`、权限 choice gate、附件 occurrence 删除 gate、model/thinking/agent action gate 均继续使用；没有重放命令或新增设置状态来源。
- 新键位提示只描述当前真实能力：普通 Enter 由原生编辑器换行（有效补全菜单仍按既有命令接受补全），发送需点击真实 Send。没有把计划中条件性的“Enter 发送”强加到现有行为。

### 3.3 新 i18n 键

- `MessageId::ModernComposerExplicitSendHint`
- `modern-composer-explicit-send-hint = Enter for a new line · Click Send to submit`
- `modern-composer-explicit-send-hint = Enter 换行 · 点击发送提交`

动态 agent/model/choice 标题及后端反馈仍作为外部文本处理，不创建翻译假数据。

## 4. C21–C30 层级核对

| 范围 | 本波结果 | 未冒充已完成的边界 |
| --- | --- | --- |
| C21 ComposerWrap | `READING_MAX`=780pt、`mx(auto())`；Modern top/X/bottom 10.5/12/8.25pt token；提示 5.25/8.25pt 间距 | 原生窄窗与父层可用高度仍需现场确认 |
| C22 Composer | Composer 实底，1pt ComposerBorder，13.5pt COMPOSER 圆角，focus-within 只改边色 | NSTextView 内部字体/内边距不在本 grant |
| C23 文本区 | 正常 66pt；short 模式在 COMPOSER_LINE_MIN..66pt 中预留动作栏预算 | 极短高度、真实 marked text 和光标可见需 native 验证 |
| C24 工具行 | 透明无分隔线；真实 Model → Thinking/brain → spacer → Stop → Send；30pt shared actions | 没有 attachment-picker/context 端口，不伪造图标/百分比 |
| C25 队列 | 原 recovery/timeout/stop 回执透明、Muted、小字；独立滚动、25% 高度预算 | `SessionRow` 不提供逐项队列/序号/移除/重排动作，因此不创建假队列 |
| C26 状态/提示 | 错误与真实状态保留；空行隐藏；新 typed 双语键位提示真实 | 不承诺不存在的发送快捷键 |
| C27 选择器 | 真实当前值、截断、透明胶囊 hover/open 状态；Menu 自身提供 expanded；保留 source/choice guard | 精确 popup recipe/token 缺口列于下节 |
| C28 模型列表 | 真实广告选项、组/ID/禁用/选择回调原样；无填充触发器 | 端口没有模型搜索，不能以无效搜索控件伪装预览 |
| C29 文件相关补全 | 保留已有真实附件展示和删除 | 只有 slash completion 广告，不新增无数据的 @file completion |
| C30 Slash 补全/权限卡 | completion/permission 只改外观，共享 row/action，固定 focus 布局；原键盘、选择、取消优先、禁用条件保留 | 精确 completion 尺寸以及真实 AX/IME 仍为集成/native 门禁 |

## 5. constraints §1–§3 核对

### §1 样式

- 新样式只引用 foundation 的 `ColorRole`、`dimension`、`shape`、`space`、`typography`；没有新增颜色常量或裸长度（允许的零除外）。
- Stop/Send 直接使用 `style::stop_action()` / `style::send_action()`；选择器触发器、Connect、补全行使用 `style::row()`；权限使用 `style::action()`；附件删除使用现有 `label_action()`。共享 outline focus 不改布局。
- selector popup 与 completion 使用 `modern_overlay_card()`，再映射到实际 Overlay 表面；没有新增毛玻璃或私有按钮皮肤。
- 现有 `menu_item` 的 radio/menu 键盘语义保留，不能换成新普通按钮；给既有皮肤预留透明 1pt border，focus 仅改颜色，补齐 active/disabled。其精确共享菜单 recipe 仍是 R5/theme 整合项。
- 旧布局遗留的 `max_h_24`、`max_h_64`、popup `min_w_48/max_w_80`、shelf 80/160 限值没有扩散为新局部 token；在不具备 theme 写权限时保留并明确登记，不宣称已精确匹配 CSS。
- 所有新增可见字串走 typed `MessageId` + 双语；没有 fake controls、无效箭头动作或虚构业务数据。

### §2 类型、模块、响应式、NSH API

- 新测试模块为真实 `panel/tests.rs` + `#[cfg(test)] mod tests;`；无生产 `#[path]`。
- 没有 `allow(dead_code)`、panic/unwrap 业务分支、新依赖、全局缓存或新状态机。
- 状态反馈和高度用 Memo 派生；原 editor host、键、captured source 与 composition guards 不变。
- 按执行记录已批准的 docs-tool 恢复路径，直接核对实际锁定的 registry `nsh-core-0.4.0` / `nsh-base-0.4.0` 源码，而非猜测 API。辅助 `pi-worker-docs` 的已知失败为 `ENOENT: no such file or directory, open '-e'`；没有改用其他 agent CLI。
- 已核对实际 View button-role/on_press/disabled/AX 语义以及 Menu trigger 自带 expanded 的实现；没有额外包一层可聚焦按钮。

### §3 跨波次接口

公开 `panel` 与 `AgentActions` 签名保持原样，未改 theme/settings/files/terminal/shell 接口。R5 可直接接线；本报告是依赖与缺口的交付，不是扩大本波 source grant。

## 6. 实际验证与候选冻结

所有 cargo 使用同一隔离 scratch target，避免碰原有用户 cargo 作业。命令环境：

```sh
PATH=/Users/texas/.rustup/toolchains/nightly-aarch64-apple-darwin/bin:$PATH
RUSTUP_TOOLCHAIN=nightly
CARGO_TARGET_DIR=/tmp/octarium-modern-waves-20261112/target
```

这是执行记录已批准的 compiler-path 修正：`/Users/texas/.cargo/bin/cargo` 包装器会忽略 target-dir；没有改变全局 cargo 配置。

最终 task：`b3cea9287`，持久回执：
`/Users/texas/Workspace/minipi-ui/.pi/tasks/01a1cc8c-3231-75e9-846f-fcdf36a104ec-75950/b3cea9287.output`。

| 实际命令 | 结果 | 日志 |
| --- | --- | --- |
| `rustfmt --edition 2024 --config skip_children=true crates/ui-sessions/src/composer/view/completion.rs`（最终小改后仅格式化该文件） | 0 | `logs/r-composer-frozen-format.log` |
| `cargo ck -p octarium-ui-sessions` | 0 | `logs/r-composer-frozen-ck.log` |
| `cargo ckt -p octarium-ui-sessions` | 0 | `logs/r-composer-frozen-ckt.log` |
| `cargo clippy -p octarium-ui-sessions --all-targets -- -D warnings` | 0 | `logs/r-composer-frozen-clippy.log` |
| `cargo nextest run -p octarium-ui-sessions --lib` | 0；37/37 passed，0 skipped | `logs/r-composer-frozen-nextest.log` |
| `cargo fmt -p octarium-ui-sessions -- --check` | 0 | `logs/r-composer-frozen-fmt.log` |
| `cargo nextest run -p octarium-i18n --lib --no-fail-fast` | **100；20/21 passed，1 failed，0 skipped** | `logs/r-composer-frozen-i18n.log` |

以上相对日志路径均位于 `/tmp/octarium-modern-waves-20261112/`，失败证据未丢弃或改成跳过测试。

新增三项均通过：
- `composer::view::panel::tests::normal_textarea_matches_modern_measure_with_or_without_attachments`
- `composer::view::panel::tests::short_textarea_reserves_actions_and_keeps_one_native_line`
- `composer::view::panel::tests::explicit_send_hint_has_truthful_bilingual_copy`

原有 FIFO、ACK、延迟编辑/恢复、source/custody 等回归随 37 项包测试通过。i18n 的 registry matching、matching variables、unique semantic keys、外部文本不被翻译等测试均通过。

唯一失败为执行记录早已确认、且本波未修改的 terminal fixture：

```text
catalog::tests::contract::shipping_messages_format_without_fallback
crates/i18n/src/catalog/tests/contract.rs:319:45
Failure {
    locale: "en-US",
    key: "terminal-exited-code",
    detail: "fixture case 0: unknown fixture argument code",
}
```

该项已由父执行记录分配给 R5 的最小整数 `code` fixture 修复；不越权编辑 i18n 测试或 terminal 消息。整仓验证未在本 bounded owner 内运行，最终由 integrator 依根 README 执行；不能称全仓绿色。

候选检查结果：

```text
format=0
frozenSources=13
ck=0
ckt=0
clippy=0
nextest=0
fmt=0
i18n=100
candidateHashMismatches=[]
indexUnchanged=True
nativeProposalCompletionFontAndEventsUnchanged=true
singleNativeEditorHost=true
panelPublicSignatureUnchanged=true
forbidden-files-baseline-match=28/28
```

## 7. R5 精确缺口与剩余 native 门禁

### 7.1 需要 theme/native owner 的后续项（本波未越权实现）

1. **原生文本字体与 inset**：`crates/ui-sessions/src/composer/macos.rs:151` / `crates/ui-sessions/src/composer/macos.rs:298` 使用 14pt system font，`crates/ui-sessions/src/composer/macos.rs:299` 为 8×8 textContainerInset；Modern 文本角色为 13.95pt、预览 textarea 内边距约 top 13.5 / X 15 / bottom 7.5pt，行高 1.6。现有 view 仅能传 fontFamily，不可通过虚构 native prop 修复。需要 native owner 与 renderer 能力核实，而非改 custody。
2. **选择器面板专用 recipe/tokens**：预览 model popup `min(315pt, viewport − 22.5pt)`、padding 5.25pt，thinking popup 202.5pt，菜单行/icon/check 的精确几何。当前沿用旧 rem/min/max 和 CONTROL=6pt，不能把它称为精确预览大小。
3. **Completion 专用 recipe/tokens**：预览 small radius 6.75pt、bottom margin 9.75pt、type 12.3pt、option gap/padding 9pt、option radius 4.5pt；现有 role/row/viewport 仍是旧通用值。保留行为后，需要 theme 提供语义 token 才能消除旧 `max_h_24/max_h_64` 等尺寸。
4. **回执/队列区域**：已实现 25% 的真实可用高度比例，但绝对 cap 暂用已有 PERMISSION_MAX=246pt；预览队列 cap 为 150pt，gap 5.25pt、padding 2.25/9/8.25pt。缺少专用 token，未把未经授权的裸 150 写进新样式。
5. **Agent/权限 shelf**：保留真实能力而非删掉；旧 80/160 高度预算的 token 化与权限表面精确 recipe 应在集成时统一。没有模型搜索、附件选择、上下文百分比、逐项队列或 @file completion 的广告接口时继续不显示假控件。
6. **基础 recipe 已知问题**：执行记录中的 theme F1–F4（含 Send hover renderer 兼容）归 R5 修复；本波复用 shared recipe，不复制私有 hover 算法或越权写 theme。

### 7.2 Native/视觉接受仍为 OPEN

需父方在 R5 候选冻结后用真实浏览器参考和隔离 native runner，对深/浅色 1600/1200/1000/700/500 宽度进行比较；重点核对：
- composer 边框/圆角/底色/文本 baseline/inset，短窗 Send/Stop 与真实附件的可见性；
- Model/Thinking 的 hover/open/disabled/focus、popup 几何、Menu expanded/selected AX 和键盘操作；
- Send 的 hover/focus/disabled 实际渲染，运行中 Stop 仅在真实可见状态出现；
- native editor focus-within、IME marked text、completion Enter/Up/Down/Escape、菜单 source 切换、附件删除的原有防护；
- overlay dismissal/focus restore 等前序 shell 门禁不由本波源码通过替代。

没有截图时没有暂停实现，也没有把源码检查或 browser-only 参考冒充 live native 通过。独立 reviewer 门禁仍必需。当前没有发现本波范围内待修复的编译/lint/test blocker；外部 i18n fixture、精确 theme/native 几何和视觉/AX 实测缺口如上。

## 8. 下一阶段可操作入口

1. reviewer 使用 `r-composer-candidate-sha256.json` + `r-composer-owned-delta.patch` 复核实际候选；不得以 HEAD diff 覆盖前序 dirty 输入。
2. 后续 Wave 4 owner 可继续占用单 writer grant；本波公开接口无需客户端适配。
3. R5 统一补齐上述 theme/native 能力和已授权 fixture 修复，运行 root README 全套检查并冻结集成候选。
4. 父方执行真实 native 视觉/AX/IME 证据与多模态复核；只有该门禁通过后才能声称 Modern migration 验收完成。

## 9. 结构化接受报告

`noStagedFiles=false` 仅陈述仓库仍有原先 630 个 staged 路径；本次新增 staged 文件为 0，index 摘要保持原样，不能为满足空 index 假设而清除用户输入。

```acceptance-report
{
  "criteriaSatisfied": [
    {"id":"criterion-1","status":"satisfied","evidence":"仅修改 r-composer allowlist、README composer 段与 own i18n markers；13 个候选文件冻结，28/28 个禁改区域文件与原始 dirty baseline blob 相同；公开 panel/AgentActions 和单 editor custody/event 契约不变。"},
    {"id":"criterion-2","status":"satisfied","evidence":"提供实际输入差量、13 文件候选 SHA256、原始 index/禁改区域保全证据、最终命令退出码及完整失败日志；独立 reviewer 和 native 接受门禁明确仍开放。"}
  ],
  "changedFiles": [
    "crates/ui-sessions/README.md",
    "crates/ui-sessions/src/composer/view.rs",
    "crates/ui-sessions/src/composer/view/panel.rs",
    "crates/ui-sessions/src/composer/view/panel/tests.rs",
    "crates/ui-sessions/src/composer/view/controls.rs",
    "crates/ui-sessions/src/composer/view/selectors.rs",
    "crates/ui-sessions/src/composer/view/queue.rs",
    "crates/ui-sessions/src/composer/view/attachments.rs",
    "crates/ui-sessions/src/composer/view/permissions.rs",
    "crates/ui-sessions/src/composer/view/completion.rs",
    "crates/i18n/src/message.rs",
    "crates/i18n/locales/en-US.ftl",
    "crates/i18n/locales/zh-CN.ftl",
    "/tmp/octarium-modern-waves-20261112/r-composer-result.md"
  ],
  "testsAddedOrUpdated": ["crates/ui-sessions/src/composer/view/panel/tests.rs：新增 3 项高度预算/正常尺寸/双语真实键位提示测试"],
  "commandsRun": [
    {"command":"cargo ck -p octarium-ui-sessions","result":"passed","summary":"最终冻结候选，exit 0"},
    {"command":"cargo ckt -p octarium-ui-sessions","result":"passed","summary":"exit 0"},
    {"command":"cargo clippy -p octarium-ui-sessions --all-targets -- -D warnings","result":"passed","summary":"exit 0"},
    {"command":"cargo nextest run -p octarium-ui-sessions --lib","result":"passed","summary":"37/37 passed，0 skipped"},
    {"command":"cargo fmt -p octarium-ui-sessions -- --check","result":"passed","summary":"exit 0"},
    {"command":"cargo nextest run -p octarium-i18n --lib --no-fail-fast","result":"failed","summary":"20/21 passed；既有 terminal-exited-code fixture 不认识 code，exit 100"},
    {"command":"rustfmt --edition 2024 --config skip_children=true crates/ui-sessions/src/composer/view/completion.rs","result":"passed","summary":"最终局部格式化，exit 0"}
  ],
  "validationOutput": ["frozenSources=13; candidateHashMismatches=[]; indexUnchanged=True", "singleNativeEditorHost=true; panelPublicSignatureUnchanged=true; nativeProposalCompletionFontAndEventsUnchanged=true", "28/28 forbidden baseline blobs match; 0 newly staged paths", "日志：/tmp/octarium-modern-waves-20261112/logs/r-composer-frozen-*.log"],
  "residualRisks": ["独立 reviewer 接受门禁未执行", "真实 native 深浅色/多宽度视觉、AX、IME 门禁仍开放", "精确 popup/completion/queue theme tokens 与 native font/inset 超出本波 grant，待 R5 整合", "i18n terminal fixture 失败归 R5 已授权修复；全仓最终检查未运行"],
  "noStagedFiles": false,
  "diffSummary": "Modern composer 阅读宽度/边框/工具行、真实 Model/Thinking/Stop/Send、透明回执、shared recipes、双语真实键位提示与 3 项回归；不修改 native/state/backend。",
  "reviewFindings": ["本地源码检查未见本波范围内 blocker；独立 reviewer 尚待执行", "外部 blocker：crates/i18n/src/catalog/tests/contract.rs:319:45 - terminal-exited-code fixture case 0: unknown fixture argument code"],
  "manualNotes": "HANDOFF_READY 仅指本波实现可交下一阶段，不代表 Modern 视觉接受完成。原始 630 staged 文件保留、index SHA256 未变，本次没有 git 写操作。权威报告只写本路径，未覆盖其他 dispatch 报告。"
}
```
