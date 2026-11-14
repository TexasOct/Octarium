# R4 / r-subagents：Modern 检查器子代理段交接

> 状态：**历史**证据。以下交接状态与测试结果只按所记候选、时间和平台成立；最新进展见 [当前状态](../../current-status.md)。

**HANDOFF_READY：限定 view 实现已就绪，可进入 R5 集成与独立 review；不是最终视觉／原生验收通过。**

权威交付位置为本文件。遵从本次任务的 Output 覆盖指令，没有另写 `dispatch/reports/r-subagents.md`；父级可在集成阶段发布本报告。独立 reviewer gate 与 browser／multimodal live native gate 仍开放。

## 1. 所有权、输入与保全

- 实际输入 HEAD：`d9a9b17f900eccc2cd8ffaf43122990a53a3f793`，不是 clean HEAD。全流程原始 682 项脏输入及前序 owner 变更均保留；本 lane 开工时 status 为 737 项。
- 已读取 execution、portable owner/protocol、项目与 crate 文档、UI／子代理相关契约、DESIGN、dispatch README/constraints/hierarchy/r-subagents、完整实际 design guide 及 references/design-guides，以及 foundation 与前序 shell/transcript/composer/files handoff。
- 只改 `crates/ui-subagents/README.md`、`crates/ui-subagents/src/view/panel.rs`、`crates/ui-subagents/src/view/details.rs`、`crates/ui-subagents/src/view/panel/tests.rs`，以及三个 i18n 文件内既有 `dispatch:r-subagents` 空块。没有修改 inventory/controller、依赖、manifest、lock、theme 或其他 owner 源码。
- 没有嵌套代理，没有 git 写操作，没有停止用户 UI、daemon 或旧 cargo。构建统一使用已批准的真实 nightly 工具链与 scratch target，未改全局配置。
- 输入与最终 index SHA256 均为 `fde8b15074b2e7406ed7bcc32a82f37be103b9a053853c9b8ca6ef88e56fcaa7`。**已有 630 个 staged entries 原样保留，零新增 staging；因此 acceptance 的 `noStagedFiles` 如实为 false，而非声称仓库无暂存。**
- `crates/ui-subagents/src/view.rs`、`crates/ui-subagents/src/view/copy.rs`、`crates/ui-subagents/src/view/reading.rs` SHA256 与 lane 输入一致。

## 2. 实现与 public API

公开签名保持不变，无新增调用方能力或字段：

```rust
pub struct Scope {
    pub request: u64,
    pub runtime: Option<u64>,
    pub service: Option<ServiceId>,
    pub session: SessionKey,
    pub incarnation: Option<u64>,
}
pub struct Source {
    pub scope: Scope,
    pub view: SubagentsView,
    pub connected: bool,
}
pub type Inspect = Rc<dyn Fn(u64, InspectionIntent) -> Result<(), String>>;
pub fn subagents_panel(
    source: Memo<Option<Source>>,
    visible: Memo<bool>,
    composing: Memo<bool>,
    inspect: Inspect,
) -> impl IntoElement;
pub fn subagents_panel_localized(
    source: Memo<Option<Source>>,
    visible: Memo<bool>,
    composing: Memo<bool>,
    inspect: Inspect,
    copy: SubagentsCopy,
) -> impl IntoElement;
```

- `crates/ui-subagents/src/view/panel.rs:303`：只构建 InspectorToolbar + 单个纵向 InspectorBody；外壳继续拥有卡片、heading 与 segment。移除旧详情半屏布局，不创建第二层卡片／标题栏。
- `crates/ui-subagents/src/view/panel.rs:354`：紧凑层级行，真实名称、状态图标与文字、freshness、选中态及层级缩进。树与事实沿用同一个 `inventory_rows`，没有另一套 reducer。原有诊断摘要保存在可访问 hint。
- 分支 disclosure 与选择行为是两个并列的单一 press/focus host。分支是真实 AX `expanded: Some(bool)`；行是真实 AX `selected`，不用 selected 冒充展开。两个 chevron 保持挂载，仅按状态隐藏。
- `crates/ui-subagents/src/view/panel.rs:472`：覆盖率／省略／历史错误仍在本地“观测详情”披露中，默认收拢，不用大段诊断替代 compact list。
- `crates/ui-subagents/src/view/details.rs:51`：详情只匹配同 Scope、同 row key、同完整 ObservationTarget；任务进度仅取真实 Step/HostStep 后代，显示 producer 状态，AX 名含步骤名与状态。没有伪造固定三步骤。
- 六事实为角色、来源、模型、提供方、思考强度、上下文。角色来自实际 node kind；来源为精确 observation `provider_id`。DTO 没有结构化 runtime 元数据，其余项明确显示“暂无数据”。不解析 opaque `ChildEvidence.facts`，不借用父代理模型。
- Inspect/Refresh 是真实原有回调；可见但在无可检查目标／断线／不匹配 custody／composing 时禁用，触发时再验证。没有假“全部／当前对话”、Open Agent、复制任务或活动数据。
- 原有 details/task/transcript/output/raw 证据保留。canonical child reader 继续通过 shared `message_row` 渲染，tab 切换只 hidden，不重建 reader；raw/task/output 继续遵守 16,384 Unicode 字符上限、原错误／保存证据语义。

## 3. hierarchy 与 constraints 清单

| 项目 | 结果与边界 |
| --- | --- |
| C38 列表 | 名称、状态 icon/text、选中、层级；共享 keyed reducer |
| C39 详情 | 任务名与真实状态；无真实 OpenAgent callback，因此不放伪按钮 |
| C40 六事实 | 六行双语 typed label，缺失明确无数据；实际 producer ID 原样显示 |
| C41 进度 | 仅真实 Step/HostStep；状态含读屏文本；无步骤有独立文案 |
| C11 空状态 | `style::empty_state("bot", …)`，两行 typed 文案 |
| 卡片／标题 | 由 shell 提供；本 pane 不重叠 surface/header |
| 设计 tokens | 字体、行距、留白使用已有 AGENT_* / INSPECTOR_TOOLBAR_*；未加本地颜色、未改 theme |
| 交互 recipe | 使用共享 row/label_action/segment；不局部重写 recipe 的 hover/selected/focus/disabled |
| i18n | 仅自己 dispatch marker 内 12 个 MessageId 与 en-US/zh-CN 匹配 key；真实 payload 仍原样 |
| retained identity | 列表 key=(Scope+row key+完整 target, disclosure generation)；步骤 key=(owner Identity, step key)；状态／名称／语言变化保留同 NodeId |
| IME | composing 时禁用并在 press 回调复核；未触碰原生编辑节点／timing |
| custody/no-replay | Inspect 原 request、lease scope、incarnation、target epoch、generation 原样；选中／展开／locale／mount 不发请求 |
| public API | 签名不变；原有 SubagentsCopy alias 保留，未为统一局部命名改 public API |

视觉几何依据 `docs/previews/modern.html:466–474`、`docs/previews/modern.html:557–563`；真实内容边界对照 `docs/previews/modern.html:1884–1909`。安装包为 Cargo.lock 对应 registry `nsh-core-0.4.0`，已核对 Accessible／View state、Styled::selected、text_right、items_baseline 等真实实现，不引用发现的其他 git 版本。

## 4. 新增／更新测试

均在 `crates/ui-subagents/src/view/panel/tests.rs`，headless Core 实际 mount/event，不是 native acceptance：

- 更新 `tree_disclosure_and_locale_change_are_view_only`：双行新空状态与 locale、树展开／收拢不发 intent。
- 更新 `explicit_inspection_preserves_exact_custody_and_ime_disconnect_gates`：真实 request=7、runtime=3、incarnation=5、generation=11、完整 target；IME/断线禁用；证据 tab 与 16,384 字符边界；scope 改变后 retained toolbar 禁用而不是发新请求。
- 新增 `compact_disclosures_and_selected_identity_are_retained_without_replay`：AX expanded 与 selected 分离；改名／状态／折叠仍同 row/disclosure NodeId；composing 冻结。
- 新增 `inspector_uses_actual_steps_and_typed_bilingual_missing_facts`：六事实、实际步骤、producer source、无虚假入口；步骤状态更新同 NodeId；切中文同 fact NodeId；缺失与无步骤文案。
- 新增 `rotated_epoch_replaces_target_and_withdraws_inspection_without_replay`：epoch 旋转撤销旧 selection/capability、替换目标 NodeId、被动更新不 replay；显式重选后新 epoch 才可检查。
- 既有全部 state/kind 双语测试保留。测试 harness 追踪 MountItem::ViewProps 的 AX state，而不只检查文字。

## 5. 实际验证结果

所有 cargo 使用：

```sh
export PATH=/Users/texas/.rustup/toolchains/nightly-aarch64-apple-darwin/bin:$PATH
export RUSTUP_TOOLCHAIN=nightly
export CARGO_TARGET_DIR=/tmp/octarium-modern-waves-20261112/target
```

最终日志根目录 `/tmp/octarium-modern-waves-20261112/logs`：

| 实际命令 | 结果 | 日志 |
| --- | --- | --- |
| `cargo ck -p octarium-ui-subagents` | exit 0 | r-subagents-final-ck.log |
| `cargo ckt -p octarium-ui-subagents` | exit 0 | r-subagents-final-ckt.log |
| `cargo clippy -p octarium-ui-subagents --all-targets -- -D warnings` | exit 0 | r-subagents-final-clippy.log |
| `cargo nextest run -p octarium-ui-subagents --lib` | **30/30 passed，0 skipped** | r-subagents-final-nextest.log |
| `rustfmt --check --edition 2024 --config skip_children=true` + 三个改动 Rust 文件 | exit 0 | r-subagents-final-fmt.log |
| `cargo nextest run -p octarium-i18n --lib --no-fail-fast` | **20/21 passed，1 failed，0 skipped；exit 100** | r-subagents-final-i18n.log |
| `git diff --check --` + 本 lane source/README/i18n 路径 | exit 0 | r-subagents-diff-check.log |
| changed-path LSP probe（3 view Rust + MessageId） | 4 clean，0 diagnostics | 本次实际 lens_diagnostics source=lsp 结果 |

i18n 失败与本 lane 新 key 无关，但没有删测试／跳过／宣称全绿：

```text
catalog::tests::contract::shipping_messages_format_without_fallback
key: "terminal-exited-code"
detail: "fixture case 0: unknown fixture argument code"
```

该既有 fixture 缺陷已在 execution 的 R5 范围内，由 R5 修复并重跑；本 owner 未越界修改。

最初 ck 的编译失败保留于 `r-subagents-ck-initial.log`：`cannot find type TextAlign in this scope`、私有 kind_label/state_label、`no method named text_align`。已按真实 NSH API 改为 `text_right()` 与 crate 内可见 helper，最终上述检查均通过；没有抹掉初次失败证据。

全 workspace、client 集成、release build、浏览器／真实 native／multimodal／真实 AX 和 IME 未在本 lane 运行，留给父级 R5 与独立 reviewer。

## 6. 供独立审查的持久证据

- 输入 hash manifest：`/tmp/octarium-modern-waves-20261112/r-subagents-baseline.json`。
- 最终 source/README/i18n SHA256、index 保全、实际命令状态：`/tmp/octarium-modern-waves-20261112/r-subagents-final-candidate.json`。
- 相对真实脏输入的增量 diff：`/tmp/octarium-modern-waves-20261112/r-subagents-incremental.patch`。**目前覆盖已恢复的 9/10 输入文件；panel/tests.rs 的原始 SHA256 有保存，但其精确 byte copy 没有成功恢复，不能把该 patch 当作完整测试 diff。** 当前测试源与最终 hash 已完整提供，独立 reviewer 可直接检查新增/更新用例。
- hash 验证的原始 9 文件：`/tmp/octarium-modern-waves-20261112/subagents-before/`；重建时只读 HEAD 与已保存 baseline patch，所有写入只到 scratch。
- 三个 i18n 文件去除 marker 内新增内容后，SHA256 与输入逐字节相等：marker 外零变化。marker 与每侧 12 个 key 唯一。
- 最终状态文件：`/tmp/octarium-modern-waves-20261112/logs/r-subagents-final-status.txt`。

## 7. R5 集成需求与未关闭的 native gate

1. **共享 theme refinement 必需**：`modern.html` agent row 的 hover／selected 是 Chrome；现有 `style::row()` 的 hover=Hover、selected=Raised（且 SELECTED/HOVER 优先级有 foundation 已知问题）。遵守 constraints§1.3 与本 lane 禁写 theme，未加局部 override。R5 应提供共享 agent-row recipe／语义 token，并在此 consumer 精确接入；这是已报告视觉残差，不是最终对齐通过。
2. `modern.html` step icon 为 .9rem=13.5，而当前用既有 DISCLOSURE_ICON token（14）；标题／事实 wrap-anywhere 等需 500px 原生实测。若需要精确新 token，只能由 theme owner 统一添加。
3. 未有 OpenAgent callback、结构化 child model/provider/thinking/context DTO。本轮如实省略入口与显示无数据；若产品要真实值／打开会话，需另行 additive source/controller API，不能在 view 中猜测 opaque 字符串。
4. 外壳需使用现有 localized pane、真实 Source 与 composition gate；view 不改变 custody。真实 inspect/error/native retained identity、AX expanded/selected/disabled、长 label/窄窗、滚动、空与非空场景、浅深主题、IME、动态语言，均待 R5/父级原生验证。
5. i18n fixture 故障由 R5 修复后全量复测。独立 reviewer 仍需审查 source 与上述记录；此报告没有替 reviewer 给接受结论。

```acceptance-report
{
  "criteriaSatisfied": [
    {
      "id": "criterion-1",
      "status": "satisfied",
      "evidence": "限定 view/README 与 own i18n markers 已实现 compact inspector、真实状态/六事实/步骤/空状态；公开 API 与 inventory/controller/custody 保持不变。theme parity 与 native gate 明确交给后续 R5，不冒称最终 Modern 验收。"
    },
    {
      "id": "criterion-2",
      "status": "satisfied",
      "evidence": "保存输入/最终 SHA256 manifest、index 保全、真实最终与初始失败日志、30/30 tests、i18n 20/21 的精确失败、9/10 原始文件增量 patch 及缺失测试 before-copy 限制；独立 review gate 保持开放。"
    }
  ],
  "changedFiles": [
    "crates/ui-subagents/README.md",
    "crates/ui-subagents/src/view/panel.rs",
    "crates/ui-subagents/src/view/details.rs",
    "crates/ui-subagents/src/view/panel/tests.rs",
    "crates/i18n/src/message.rs",
    "crates/i18n/locales/en-US.ftl",
    "crates/i18n/locales/zh-CN.ftl"
  ],
  "testsAddedOrUpdated": ["crates/ui-subagents/src/view/panel/tests.rs"],
  "commandsRun": [
    {"command":"cargo ck -p octarium-ui-subagents","result":"passed","summary":"final exit 0"},
    {"command":"cargo ckt -p octarium-ui-subagents","result":"passed","summary":"final exit 0"},
    {"command":"cargo clippy -p octarium-ui-subagents --all-targets -- -D warnings","result":"passed","summary":"final exit 0"},
    {"command":"cargo nextest run -p octarium-ui-subagents --lib","result":"passed","summary":"30 passed, 0 skipped"},
    {"command":"rustfmt --check --edition 2024 --config skip_children=true crates/ui-subagents/src/view/panel.rs crates/ui-subagents/src/view/details.rs crates/ui-subagents/src/view/panel/tests.rs","result":"passed","summary":"final exit 0, only owned changed Rust files"},
    {"command":"cargo nextest run -p octarium-i18n --lib --no-fail-fast","result":"failed","summary":"20/21 passed; known terminal-exited-code fixture unknown argument code; R5 owns repair"},
    {"command":"git diff --check -- crates/ui-subagents/README.md crates/ui-subagents/src/view crates/i18n/src/message.rs crates/i18n/locales/en-US.ftl crates/i18n/locales/zh-CN.ftl","result":"passed","summary":"exit 0"}
  ],
  "validationOutput": ["30 tests run: 30 passed, 0 skipped", "i18n 21 tests run: 20 passed, 1 failed, 0 skipped", "Changed-path LSP: 4 clean, 0 diagnostics", "index SHA256 unchanged; 630 existing staged entries preserved; no new staging"],
  "residualRisks": ["Shared agent-row Chrome hover/selected recipe and exact step icon token require R5 theme integration", "No structured runtime metadata or real OpenAgent callback; no-data/omission is intentional", "Known unrelated i18n terminal fixture failure remains", "Independent review and actual browser/native/multimodal/IME/AX acceptance remain open", "Incremental patch covers 9/10 originals; original panel/tests.rs byte copy not recovered, input and final hashes available"],
  "noStagedFiles": false,
  "diffSummary": "Modern compact retained subagents toolbar/body, true AX disclosure and selection, actual six facts/steps, bounded evidence, bilingual empty state and regression tests; no controller/theme/API changes.",
  "reviewFindings": ["No newly identified owned-source blocker after scoped checks; independent reviewer has not accepted", "Integration gap: shared row recipe differs from Modern agent Chrome hover/selection"],
  "manualNotes": "HANDOFF_READY for R5 integration only. Authoritative report path overrides repository dispatch report destination. Existing staged entries are preserved, not introduced by this lane."
}
```
