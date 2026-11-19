# Subagents 页面迁移报告

## 改动与 Modern 对照

- `crates/ui/ui-subagents/src/view.rs`：保留原入口，导出新增的本地化入口与 `SubagentsCopy`。
- `crates/ui/ui-subagents/src/view/copy.rs`：窗口 locale 的只读 reactive copy，以及基于 `MessageId` 的格式化；不引入请求或运行时权限。
- `crates/ui/ui-subagents/src/view/panel.rs`：共享 Modern `label_action` / `icon_action` 运行行、层级缩进、展开/折叠箭头、selected、名称/状态/种类层级、状态图标加文字、覆盖/省略/断连/历史错误事实、`empty_state`。沿用 `inventory_rows` 的排序与过滤，不把内部 job 冒充可观察子会话。选择与 disclosure 回调验证完整 scope、generation 和 observation target；IME 冻结动作。
- `crates/ui/ui-subagents/src/view/details.rs`：名称与显式 Inspect/Refresh，反馈按 target 隔离；详情、Task、Transcript、Output、Raw 分段 selected。请求回调保留 request、lease、incarnation、target、generation，不自动检查、不新增 steering。canonical/live 阅读与 bounded evidence 区分；每个证据字段显示上限为 16,384 个 Unicode 字符，截断有本地化提示。切换分段不卸载子会话阅读器。
- `crates/ui/ui-subagents/src/view/reading.rs`：阅读状态说明本地化；保留共享 `message_row(..., RowStyle::Child)`、原 row identity 与 disclosure 裁剪，不另造行渲染器。
- `crates/ui/ui-subagents/src/view/panel/tests.rs`：无窗口 NSH 测试覆盖树展开/折叠、locale、空状态、IME/断连 gate、显式检查的 exact custody、分段证据、Unicode 截断及 scope 失效。
- `crates/ui/ui-subagents/README.md`：记录当前 UI 边界、locale 接线与测试入口。
- 按共同规则的依赖例外，仅在 `crates/ui/ui-subagents/Cargo.toml` 增加 `octarium-i18n.workspace = true`，在 `apps/octarium-client/tests/ui_architecture.rs` 对应依赖允许项增加 `octarium-i18n`。
- `crates/i18n/src/message.rs`、`crates/i18n/locales/en-US.ftl`、`crates/i18n/locales/zh-CN.ftl`：仅改 `dispatch:subagents` block；未格式化共享文件。

对照 `docs/previews/modern.html` 的 agent row 与 `renderAgents`：已对齐安静的行表面、选中态、名称上/状态下的视觉层级、运行树与选中详情、bot 空状态。几何与外层卡片标题由客户端持有，未改客户端布局。不加入预览示例的假数据、没有后端能力的 Copy/Open 入口或 steer 输入。覆盖与原始投影错误比预览示例多，是生产证据所需，不删减为演示统计。

## i18n

新增 17 个同名中英文 key（均在本页 block）：

- `SubagentsInspect` / `subagents-inspect`
- `SubagentsSelectCapture` / `subagents-select-capture`
- `SubagentsEvidenceNotice` / `subagents-evidence-notice`
- `SubagentsSavedNotice` / `subagents-saved-notice`
- `SubagentsObservationSummary` / `subagents-observation-summary`（`id`, `kind`, `reason`）
- `SubagentsObservationOmitted` / `subagents-observation-omitted`（`runs`, `children`, `count`, `number`）
- `SubagentsReportedElapsed` / `subagents-reported-elapsed`（`duration`）
- `SubagentsUpdatedAt` / `subagents-updated-at`（`value`）
- `SubagentsActivity` / `subagents-activity`（`state`）
- `SubagentsTool` / `subagents-tool`（`name`）
- `SubagentsLastActivity` / `subagents-last-activity`（`value`）
- `SubagentsToolStarted` / `subagents-tool-started`（`value`）
- `SubagentsHost` / `subagents-host`（`kind`）
- `SubagentsCanonicalReading` / `subagents-canonical-reading`（`count`, `number`）
- `SubagentsLiveReading` / `subagents-live-reading`（`number`）
- `SubagentsRefreshingReading` / `subagents-refreshing-reading`
- `SubagentsDisplayTruncated` / `subagents-display-truncated`

其余复用状态、种类、空态、覆盖、历史不可用、连接与省略 key。参数使用现有 catalog fixture 支持的名称，没有修改共享 fixture owner。两语言 key/参数集合一致；图标字面量均有资源，没有 `SubagentsSteer*` 控件。

原始 producer 证据、投影 `inspection.status` / `error`、history/protocol 错误原文保持精确，不重写成翻译。这些字符串的生成 owner 不在本页范围；本地化上下文已添加。若要将 owner 生成的状态句完全本地化，需要后续将其改为 typed facts 或独立文案投影，不能由页面猜测匹配英文。

## 集成需求

原入口保持兼容：

```rust
pub fn subagents_panel(
    source: Memo<Option<Source>>,
    visible: Memo<bool>,
    composing: Memo<bool>,
    inspect: Inspect,
) -> impl IntoElement;
```

新增 API（`octarium_ui_subagents::view`）：

```rust
pub type SubagentsCopy = ReadSignal<Rc<RefCell<I18n>>>;

pub fn subagents_panel_localized(
    source: Memo<Option<Source>>,
    visible: Memo<bool>,
    composing: Memo<bool>,
    inspect: Inspect,
    copy: SubagentsCopy,
) -> impl IntoElement;
```

integration 请将现有 subagents 调用改为新增入口，传入客户端 resolved window locale 对应的 I18n signal。语言设置改变时更新 signal；复用同一 Rc 时用 `SignalEquals::Never`。不能把 locale 接线与 session/runtime scope 混用。兼容入口仅在 mount 时解析 native ambient locale，无法代表应用显式语言设置或后续设置变更。

## 验证

最终实际结果：

| 命令 | 结果 |
| --- | --- |
| `cargo fmt -p octarium-ui-subagents` | 通过 |
| `cargo ck -p octarium-ui-subagents` | 通过 |
| `cargo ckt -p octarium-ui-subagents` | 通过 |
| `cargo clippy -p octarium-ui-subagents --all-targets -- -D warnings` | 通过 |
| `cargo nextest run -p octarium-ui-subagents --lib` | 27 passed，0 skipped；包括本次新增 3 个 view tests |
| `cargo nextest run -p octarium-i18n --lib --no-fail-fast` | 20 passed，1 failed；失败在 settings 页面 key，见下文 |

最终验证任务为 `b6d25ab4a`。本页参数均使用现有 fixture 认识的名称；catalog registry/key 集合与变量一致性测试均通过。此前实际发现并修复了本页的 Fn 捕获、signal equality、测试导入、格式与 clippy 同类型 cast 问题；不将中间失败写成通过。

其他页面并发编辑曾导致：

```text
crates/ui/ui-message/src/view.rs:48:23: error[E0277]: can't compare `Rc<RefCell<I18n>>` with `Rc<RefCell<I18n>>`
```

首次 i18n 验证在其他页面 key 失败：

```text
shipping_messages_format_without_fallback
locale: "en-US", key: "composer-attachment-metadata"
detail: "fixture case 0: unknown fixture argument bytes"
```

最后一轮 i18n 的唯一失败已变为另一个并发页面 key：

```text
thread 'catalog::tests::contract::shipping_messages_format_without_fallback' panicked at crates/i18n/src/catalog/tests/contract.rs:319:45:
Failure {
    locale: "en-US",
    key: "settings-external-completed",
    detail: "fixture case 0: unknown fixture argument request",
}
Summary: 21 tests run: 20 passed, 1 failed, 0 skipped
```

未修改上述 owner 文件；其错误已不再阻塞本 crate 的 check/clippy/27 tests。未运行全工作区构建、未运行任何 git 写操作。

## 仍需原生窗口检查

- 窄辅助卡片下树缩进、图标、行换行、选中态与横向分段滚动；长 agent 名称和长错误的可读性。
- 高 DPI、深浅主题、键盘与 VoiceOver 的行名/状态、折叠展开及 Inspect/Refresh 可达性。
- IME 组合期间 selection/disclosure/tab/inspection 是否全部冻结，提交后能恢复。
- 真实连接切换、epoch 轮换、同名节点、断连与 retained evidence 不跨目标泄漏。
- canonical/live 子会话的长滚动、工具展开态在切换分段和显式刷新后保留；无法取历史时的 evidence fallback 不冒充完整对话。
- 应用语言设为 English/简体中文及运行中切换，验证 integration 新入口与共享 message row locale 接线。

无窗口测试不能代替上述原生窗口验收。
