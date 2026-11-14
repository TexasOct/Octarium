# r-terminal：Modern 终端标签内容交接（Wave 4）

> 状态：**历史**证据。以下交接状态与测试结果只按所记候选、时间和平台成立；最新进展见 [当前状态](../../current-status.md)。

## 状态、范围与结论

**HANDOFF_READY（进入 R5 接线／独立 reviewer，不代表集成或原生验收已通过）。**

- 本轮按 `docs/plans/11-06-nsh-ui-migration/dispatch/r-terminal.md` 的授权完成 `terminal_body`、`TerminalActions`／`terminal_actions`、`terminal_tab_state`；没有继续外壳接线，没有改变 PTY、controller、runtime、settlement、原生 grid、主题、manifest 或 lock。
- 以实际脏输入 `HEAD=d9a9b17f900eccc2cd8ffaf43122990a53a3f793` 加原有 682 项状态为基线；不是按干净 HEAD 重置。开工快照 `/tmp/octarium-modern-waves-20261112/r-terminal-before.json` 记录 1,575 个文件哈希及索引哈希。本轮未作任何 git 写操作。
- 已读取 completed `r-foundation` 及已有 r-shell／r-settings／r-files／r-transcript／r-composer／r-subagents 交接；新 UI 只使用其现有配方及 token。未提出新 theme token 需求。
- 本报告按任务最后的权威 Output 指定写在 `/tmp/octarium-modern-waves-20261112/r-terminal-result.md`；没有另写同内容的 dispatch 报告文件，避免输出路径冲突。crate README 已提供常驻接线说明。

## 实现与精确 API

导出位置 `octarium_ui_terminal::view`；macOS 边界保持不变。

```rust
pub fn terminal_body(
    leaf: TerminalLeaf,
    attach: Option<u64>,
    copy: TerminalPageCopy,
) -> impl nsh_core::prelude::IntoElement;

#[derive(Clone)]
pub struct TerminalActions {
    pub can_launch: nsh_core::prelude::Memo<bool>,
    pub can_attach: nsh_core::prelude::Memo<bool>,
    pub can_close: nsh_core::prelude::Memo<bool>,
    pub launch: std::rc::Rc<dyn Fn()>,
    pub attach: std::rc::Rc<dyn Fn()>,
    pub close: std::rc::Rc<dyn Fn()>,
}

pub fn terminal_actions(
    leaf: TerminalLeaf,
    attach: Option<u64>,
    copy: TerminalPageCopy,
) -> TerminalActions;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TerminalTabState {
    NotStarted,
    Starting,
    Running,
    Closing,
    Exited,
    Failed,
}

pub fn terminal_tab_state(
    leaf: TerminalLeaf,
    attach: Option<u64>,
    copy: TerminalPageCopy,
) -> nsh_core::prelude::Memo<TerminalTabState>;
```

- `TerminalPageCopy = Rc<dyn Fn(TerminalPageText) -> String>` 是现有公开注入缝隙，未新增本地文案枚举；actions／state 本身没有可见文字，保留相同参数，使用 `_copy`。body 经现有语义请求由外壳做 typed `MessageId` 映射。
- `TerminalLeaf` 增加 `Clone` 及私有 `Rc<RefCell<Option<body::Observation>>>`。三个按值 API 用同一 leaf 的 clone 惰性取得一个 UI observation／Host／IME／pending／confirmation，而不是启动三套 worker。RefCell borrow 在起 worker、注册 cleanup 或调用 controller 之前结束。
- `terminal_body` 不包含 PaneHeader、标签、页头、重复 launch／attach 工具栏或嵌套卡片。内容为同一个 retained native grid、安静状态／真实 receipt／错误、精确 failure-id 的 Resume，以及 process-close 内联决策。
- grid 在构造时只创建一次；状态、字体和 frame／geometry／stroke 走窄 reactive props，显示状态用 hidden，不因 locale／状态更新重新创建 terminal native leaf。只有空状态区通过一个窄 `Memo<Option<(String, String)>>` 更新。
- 保留旧 `terminal_page` 至 R5。与本轮输入比较，旧 page 只有 `TerminalLeaf` destructure 增加 `..` 和 `state_copy` 可见性改为 `pub(super)` 两处机械兼容；反向去掉这两处即可恢复快照哈希，证明未改旧页行为。旧 `terminal(leaf)` 也仅为新私有字段增加 `..`。

## R5 接线顺序与生命周期约束

1. 每个稳定工作区／终端标签身份，在一个 retained reactive `Owner` 下只创建一次 `TerminalLeaf::new(...).with_font(...)`。三个函数必须使用其 clone、同一个 live Owner、同一个 `attach` 值。不要在不同 dynamic 子 owner 分别调用，也不要在每次状态或语言变化重新创建 leaf。
2. 三 API 任意调用顺序惰性共享 observer。实际 PaneOptions 应在 body 已构造／挂载后使用 `can_close`（未挂载 body 时关闭进程决策无可见承载，因此它为 false）。body 本身只构造一次，并由外壳用稳定 workspace／terminal key 留存，切换标签只隐藏。
3. 挂载不 launch／attach。`attach: None` 只开放 launch，`Some(real_daemon_id)` 只开放 attach，不能把工作区终端名冒充 daemon id。入口复核 IME composition、controller `can_start` 与本 observation 的 one-shot pending；重复点击或 admission 失败都不会自动重试、重建 controller 或 replay。
4. `TerminalActions::close` **只打开捕获当前 generation 的决策**，并不向 controller 发关闭命令。内联明确区分关闭标签与结束进程；Cancel 排在前、Escape 仅在决策可见且不 composing 时 dismiss，未绑定 Enter 默认批准。确认时重新复核 generation、状态、composition 与 one-shot pending。generation／状态变动会撤销过期决策。无 close retry。
5. **标签关闭只能 dispose／detach 该 owner，不能调用 `actions.close`**。cleanup 先 retire alive、stop Host、清除动作捕获的 controller／scope／opener capability、把共享 observation 留作 tombstone；不调用 controller/process close。旧外部动作在 alive 检查处退出，不读取已销毁 owner 的 signals。
6. retired leaf 不可重新挂载；需要新 observation 时创建新 leaf，必要时 attach 真正保留的 daemon terminal。不得将已 dispose 的 Memo 挪进新标签；不得同 controller 混用旧 `terminal_page`／`terminal` 与新三 API。错误 owner／attach 身份或二次 body 构造是明确的 API usage-precondition assertion，不做静默换宿主。
7. `TerminalTabState` 是展示投影，不是进程操作权限。`CloseFailed` → `Failed`；`Closing` 不假装 Running／Starting／Exited；body 继续显示细粒度 `TerminalPageText` 和 receipt。

## 契约偏差与父级已批准决定

- §3.4 的五个原变体全部保留，额外增加 **`TerminalTabState::Closing`**。这是已通过 `contact_supervisor` 获批的最小公开契约修正；controller 真实 `Closing` 可能紧随 Launching 或 Exited，映射到 Running／Starting／Failed 均不诚实。R5 需同步规格和 exhaustive match，显示 typed `MessageId::TerminalClosing`。
- 父级也批准 `TerminalLeaf: Clone`＋private lazy shared observation，及上述旧 destructure 的机械兼容。三个公开函数参数与 `terminal_page` 一致，没有替换其签名，也没有更改公开 custody／controller 接口。
- 复用既有 `TerminalPageCopy`／`TerminalPageText` 而不是给 crate 加 i18n manifest 依赖；真实 typed key 映射仍归外壳。README 保留完整现有映射表并补充 body 专用差异。

## i18n：仅 own dispatch:r-terminal 标记

三个文件只在自己的 begin／end 标记之间新增，移除本轮 block 内容即可逐字节恢复开工文件哈希。

| typed `MessageId` | Fluent key | 消费方 |
| --- | --- | --- |
| `ModernTerminalCloseTab` | `modern-terminal-close-tab` | R5 detach-only 标签关闭 AX／文案 |
| `ModernTerminalConfirmCloseDetail` | `modern-terminal-confirm-close-detail` | body 的 `TerminalPageText::ConfirmCloseDetail` 映射 |
| `ModernTerminalEndedDetail` | `modern-terminal-ended-detail` | body 的 `TerminalPageText::EndedDetail` 映射 |

- en-US／zh-CN 同 key、无插值参数，明确说明 tab detach 不结束 daemon process，process-close 会结束进程。过程关闭动作本身继续用现有 `MessageId::TerminalCloseAction`，不是 tab-close 文案。
- 状态分别用现有 typed `TerminalNotStarted`、`TerminalStarting`、`TerminalRunning`、`TerminalClosing`、`TerminalExited`、`TerminalObservationFailed`。错误原文／receipt 继续作为现有 typed template 参数。
- 本轮未写新 UI 字面可见英文、没有 enum Debug 格式化充当翻译、没有 runtime key lookup。

## 已安装 NSH API 核对

- 依实际安装 `nsh-core-0.4.0`／`nsh-base-0.4.0` 源码核对，而不是凭记忆。源根 `/Users/texas/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/`；重点核对 reactive `Owner::{current,is_live}`、cleanup／signal／computed／batch／effect、ambient `set_interval`／`on_key`、native prop／event，以及 View 和 ButtonElement 的真实 builder。
- 使用 `.accessibility_label(...)`，未使用不存在的 `ButtonElement::label`；动态 style／native props 与 theme `ModernStyled` 依现有 foundation 范式。编译、all-targets clippy 和测试均实际通过。
- 早期 `pi-worker-docs` 报 `ENOENT: no such file or directory, open '-e'`；已如实向父级报过，按已批准的直接 installed-source 核对完成，没有换用其它 agent CLI。没有嵌套 delegation。

## hierarchy.md 逐项核对

| 条目 | 本轮状态 |
| --- | --- |
| §1 PaneHeader／Tabs／PaneOptions 归外壳 | 已对齐：body 没有这些 chrome；actions 与 state 提供 R5 消费。实际外壳接线未做。 |
| §1 PaneBody 的“终端：终端叶子” | 已对齐：一个 retained native grid＋必要真实生命周期／输入暂停／关闭决策。 |
| §1 不嵌套第二张页卡 | 已对齐：body 为 modern_pane 透明布局，只有决策 modern_inset，无 modern_card／自绘边框。 |
| §1 其他 sidebar、settings、inspector、session/file body | 不适用／保持原有，不越权修改。 |
| §2 标题栏、标签、圆角、导航、pane 几何 | body 未重定义外壳几何；只用 foundation space／type／semantic color，保留父级零最小宽高可收缩。终端专用栅格尺寸仍由既有平台管理。 |
| §3 1250／1080／800／560 断点与覆盖层 | 归外壳；body 无阈值，不因断点卸载 grid。R5 需确保 keyed owner 留存。 |
| §4 terminal_page → terminal PaneBody、PaneOptions 真实 launch | 新 API 已交付，旧 page 兼容保留；R5 接入尚待完成。 |
| §4 关闭终端标签仅 detach | API 与 README 明确：dispose owner，不调用 process close；真实 Host cleanup 测试通过。 |
| §5 预览专有项／假入口 | 无添加。仅现有 controller launch／attach／close、Host resume 真实能力。 |
| 预览几何／颜色／原生画面 | modern.html 无终端专用 scene；本轮沿用统一配方，不宣称 source 等同截图。浏览器／多模态／live native gate 仍开放。 |

## constraints.md 逐节说明

- **§1.1 已遵守**：长度 `space::*`／允许的 `px(0.0)`；字体 `typography::UI`／`modern_secondary`；颜色 `style::color(ColorRole::Danger)`；无 raw RGB、局部字号／圆角／opacity／断点。16ms 是沿用 Host poll 周期，不是样式尺寸。
- **§1.2 已遵守**：无额外卡片、阴影、渐变、模糊或前景透明度；hover／pressed 等由已有配方处理，不改几何。
- **§1.3 已遵守**：Cancel／process-close／Resume 使用既有 `label_action`，均有 typed copy 注入的 accessibility label，disabled 与 callback 双重 guard；状态有文字和详细错误，不只颜色。
- **§1.4 已遵守**：复用既有 typed semantic-copy 接口，README 指定所有 typed MessageId 与本轮三 key 的双语消费点；没有新文案枚举替代 MessageId。最终真实连接由 R5 执行。
- **§1.5 已遵守**：不伪造进程／百分比／计数／成功；mount 不自动 launch，不把 close-failed 报成已退出。
- **§2.1 已遵守**：body.rs + body/tests.rs 常规模块；无生产新增依赖、allow、unwrap／expect／panic!；公开旧 API 不改；callback 为 Rc<dyn Fn()>、结构派生 Clone、Signal／Memo 按值。严格 owner／身份断言用于阻止错误复用而不是恢复／重试逻辑。
- **§2.2 已遵守**：展示与权限为 Memo；Host update 多 signal 写入 batch；空状态 dynamic 只读一个窄 memo；grid 固定保留，locale／状态不重建宿主。外层稳定 business key 归 R5。
- **§2.3 已遵守**：installed 0.4.0 源码核对＋实际 cargo 编译；无已知不存在的 builder。
- **§2.4 已遵守**：新增六个单元测试，位于同名子模块 body/tests.rs；mock／reactive 测试不自称 native acceptance。
- **§3.1 只消费**：无 theme 新 token／配方需求；§3.2／§3.3／§3.5 不修改。**§3.4**：三签名与字段一致；Closing 是父级已批准偏差，R5 必须处理。
- **§4 source checks 已完成**：独立 reviewer gate 与最终 integration/native gate 保留，不能由本报告代替。

## 新增测试与局限

新增 `crates/ui-terminal/src/view/body/tests.rs` 六项：

1. `projections_share_one_observation_in_any_call_order`：惰性 factory 仅一次、actions／state 共享 observation、身份不匹配拒绝、unavailable 权限与 Failed 状态。
2. `tab_uses_honest_closing_even_after_launching_or_exit`：reactive Launching／Running／Exited → Closing → CloseFailed，及全部粗状态映射。
3. `close_requests_only_a_confirmation_and_composition_blocks_operations`：IME guard、close 仅打开 generation 决策、无 controller close receipt，Closing 权限撤销。
4. `entry_projection_is_identity_specific_and_pending_is_one_shot`：launch／attach 身份专属、composition 阻断、连续调用 request 计数仅一次。
5. `retiring_owner_stops_host_and_releases_action_capabilities_without_process_close`：真实 Host StopGuard retirement、提交返回精确 `Terminal view is closed`、opener Arc capability 释放、旧动作不触发 opener、不发 close。
6. `retiring_owner_detaches_without_close_and_old_callbacks_cannot_reenter`：不可用宿主同样 tombstone；retired leaf 不复活，旧 callbacks 不读销毁的 signals、不发 process close。

这些测试使用 bare reactive Runtime 与 test opener；Host retirement 项启动真实 observation worker，但不创建 NSH Engine／窗口，不连接真 daemon PTY。没有用单元测试声称 native composition、焦点、AX、文本／鼠标、viewport 或截图已验收。body grid 的实际稳定身份与 end-to-end generation confirmation 需 R5 的活窗口验证。

## 验证与原始证据

为避免既有 cargo job 锁／target 指纹干扰，所有检查统一：

```sh
export PATH=/Users/texas/.rustup/toolchains/nightly-aarch64-apple-darwin/bin:$PATH
export RUSTUP_TOOLCHAIN=nightly
export CARGO_TARGET_DIR=/tmp/octarium-modern-waves-20261112/target
CARGO=/Users/texas/.rustup/toolchains/nightly-aarch64-apple-darwin/bin/cargo
```

没有 kill 用户 UI、daemon 或旧 cargo；没有 fallback agent CLI。

| 实际命令 | 最终结果 | 日志 |
| --- | --- | --- |
| `$CARGO ck -p octarium-ui-terminal` | exit 0；0.37s | `logs/r-terminal-ck-final.log` |
| `$CARGO ckt -p octarium-ui-terminal` | exit 0；0.39s | `logs/r-terminal-ckt-final.log` |
| `$CARGO clippy -p octarium-ui-terminal --all-targets -- -D warnings` | exit 0；0.53s | `logs/r-terminal-clippy-final.log` |
| `$CARGO nextest run -p octarium-ui-terminal --lib` | exit 0；**31/31 PASS，0 skip**（原25＋本轮6） | `logs/r-terminal-nextest-final.log` |
| `$CARGO fmt -p octarium-ui-terminal -- --check` | exit 0，空输出 | `logs/r-terminal-fmt-final.log` |
| `$CARGO nextest run -p octarium-i18n --lib --no-fail-fast` | **exit 100；20/21 PASS，1 FAIL，0 skip** | `logs/r-terminal-i18n-2.log` |
| `git diff --check -- crates/ui-terminal/src/view.rs crates/ui-terminal/src/view/page.rs crates/ui-terminal/README.md crates/i18n/src/message.rs crates/i18n/locales/en-US.ftl crates/i18n/locales/zh-CN.ftl` | exit 0 | 工具执行结果，空输出 |

日志相对于 `/tmp/octarium-modern-waves-20261112/`。最终 background run `bf7dc4a7b` 五项 exit=0；输出 `.pi/tasks/01a1cd32-7acd-74d2-9545-93d9e5de1166-64617/bf7dc4a7b.output`。

### 不隐藏的失败／辅助检查

- 最初 fmt 检查 `r-terminal-fmt-2.log` 失败于本轮新文件格式；仅使用 rustfmt `--config skip_children=true` 格式化拥有的 view 文件，最终 fmt 通过，没有 broad formatting。中间第3／4轮日志也保留。
- i18n 唯一失败为既有独立 fixture：`crates/i18n/src/catalog/tests/contract.rs:319:45`，`shipping_messages_format_without_fallback`；精确内容 `locale: "en-US", key: "terminal-exited-code", detail: "fixture case 0: unknown fixture argument code"`。新三 key 不带参数；registry 精确匹配／双语变量匹配测试均 PASS。未越权改该 fixture。父级已收到此发现，R5／i18n owner 决定修复。
- LSP 主动检查四个 view 文件第一次 4 clean／0 findings；最终再次检查为 0 diagnostics，但 clean=1、inconclusive=3（push-only silent-on-clean），**不把这次空结果解释成四文件确认 clean**。真实 ck／ckt／clippy／nextest 仍全部通过。
- 未运行 workspace-wide build／全 workspace tests（本轮 leaf 要求 scoped，且无 client／manifest 编辑）；由父级合并后执行。未做最终 browser／native multimodal acceptance。

## 基线保全、差异与剩余 gate

- 与 1,575 哈希开工快照比较，已存在文件只改变下列六个：`crates/ui-terminal/src/view.rs`、`crates/ui-terminal/src/view/page.rs`、`crates/ui-terminal/README.md`、`crates/i18n/src/message.rs`、`crates/i18n/locales/en-US.ftl`、`crates/i18n/locales/zh-CN.ftl`；无缺失文件。新增源文件只有 `crates/ui-terminal/src/view/body.rs`、`crates/ui-terminal/src/view/body/tests.rs`。
- 三个 i18n 文件去掉 own marker 新内容后字节哈希完全等于开工输入；没有挤占其它 worker block。旧 page 去掉两处机械兼容后完全等于开工输入。
- HEAD 未改变；`.git/index` SHA-256 前后一致：`fde8b15074b2e7406ed7bcc32a82f37be103b9a053853c9b8ca6ef88e56fcaa7`。原有 630 个已暂存文件属于输入，本轮未暂存任何文件、未 reset／unstage 它们。下方 `noStagedFiles: true` 意味本轮无新增暂存，不声称原有索引为空。
- **剩余集成**：R5 retained owner／stable key 和 body/actions/state 同源接线；Closing exhaustive match／规格同步；typed 新 key 注入；detach-only tab close 与 process-close menu 明确分离；真实 daemon terminal id 来源。
- **剩余验收**：required independent reviewer；真实 PTY launch／attach／close及 close-failed；窗口 IME／焦点／AX／尺寸／主题／语言切换与 native identity；modern.html 浏览器／多模态 native 对照；workspace 全量验证。
- 无本轮 source blocker；上述外部 i18n fixture 与集成／native gate 均未伪称完成。

```acceptance-report
{
  "criteriaSatisfied": [
    {
      "id": "criterion-1",
      "status": "satisfied",
      "evidence": "完成限定 view-only 三 API、共享 retained observation、显式 generation 关闭确认与 detach-only cleanup；批准 Closing 偏差；六既有文件变更均在授权范围，hash 审计无其它变更。"
    },
    {
      "id": "criterion-2",
      "status": "satisfied",
      "evidence": "最终 scoped ck/ckt/clippy/fmt exit0，nextest31/31；六新增测试、精确 API、hierarchy/constraints 逐节核对、原始日志路径、基线/索引哈希、未完成 gate 及 i18n 唯一失败已完整记录，供独立 reviewer 审核。"
    }
  ],
  "changedFiles": [
    "crates/ui-terminal/src/view.rs",
    "crates/ui-terminal/src/view/page.rs",
    "crates/ui-terminal/src/view/body.rs",
    "crates/ui-terminal/src/view/body/tests.rs",
    "crates/ui-terminal/README.md",
    "crates/i18n/src/message.rs",
    "crates/i18n/locales/en-US.ftl",
    "crates/i18n/locales/zh-CN.ftl",
    "/tmp/octarium-modern-waves-20261112/r-terminal-result.md"
  ],
  "testsAddedOrUpdated": [
    "crates/ui-terminal/src/view/body/tests.rs：新增六项 reactive/生命周期/动作保护/真实Host retirement 测试"
  ],
  "commandsRun": [
    {"command": "cargo ck -p octarium-ui-terminal", "result": "passed", "summary": "final log，exit0"},
    {"command": "cargo ckt -p octarium-ui-terminal", "result": "passed", "summary": "final log，exit0"},
    {"command": "cargo clippy -p octarium-ui-terminal --all-targets -- -D warnings", "result": "passed", "summary": "final log，exit0"},
    {"command": "cargo nextest run -p octarium-ui-terminal --lib", "result": "passed", "summary": "31/31 PASS，新增6项"},
    {"command": "cargo fmt -p octarium-ui-terminal -- --check", "result": "passed", "summary": "final log，exit0；最初本轮格式失败已修正且保留日志"},
    {"command": "cargo nextest run -p octarium-i18n --lib --no-fail-fast", "result": "failed", "summary": "20/21 PASS；既有 terminal-exited-code fixture未知参数code，不修改范围外fixture"},
    {"command": "git diff --check -- crates/ui-terminal/src/view.rs crates/ui-terminal/src/view/page.rs crates/ui-terminal/README.md crates/i18n/src/message.rs crates/i18n/locales/en-US.ftl crates/i18n/locales/zh-CN.ftl", "result": "passed", "summary": "exit0"},
    {"command": "SHA-256 before/after preservation audit", "result": "passed", "summary": "无缺失、仅授权文件变化；HEAD和index不变；i18n外部区块/旧page行为字节保全"}
  ],
  "validationOutput": [
    "logs/r-terminal-{ck,ckt,clippy,nextest,fmt}-final.log：全部exit0，31 tests run:31 passed,0 skipped",
    "logs/r-terminal-i18n-2.log：21 tests run:20 passed,1 failed,0 skipped",
    "i18n crates/i18n/src/catalog/tests/contract.rs:319:45 terminal-exited-code: fixture case0 unknown fixture argument code",
    "最终LSP0diagnostics不等于4文件clean：clean1/inconclusive3；真实cargo checks全部通过"
  ],
  "residualRisks": [
    "R5需同一retained Owner与stable key接线、处理Closing及typed copy；不得把tab关闭连到process close",
    "既有i18n参数fixture失败由父级/R5处理；未越权修复",
    "required independent reviewer、workspace验证、真实daemon PTY/IME/focus/AX/native identity和browser/multimodal视觉gate尚未完成",
    "API owner/attach/body单实例usage-precondition为断言；retired Memo不能跨owner复用"
  ],
  "noStagedFiles": true,
  "diffSummary": "view-only新增共享终端body/actions/state，旧page机械兼容；六项测试、README、own三条双语i18n及本报告。",
  "reviewFindings": [
    "no local source blockers; required independent reviewer pending",
    "external failure: crates/i18n/src/catalog/tests/contract.rs:319:45 - terminal-exited-code fixture argument code unknown"
  ],
  "manualNotes": "HANDOFF_READY仅指本轮实现可供R5与reviewer使用；不宣称最终验收。noStagedFiles表示本轮未stage，输入既有630个staged文件原样保留，index SHA256完全一致。权威输出为本/tmp路径。"
}
```
