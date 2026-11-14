# r-transcript：Modern 会话阅读区交接（Wave 4）

> 状态：**历史**证据。以下交接状态与测试结果只按所记候选、时间和平台成立；最新进展见 [当前状态](../../current-status.md)。

状态：**HANDOFF_READY（可进入后续顺序整合；不是最终视觉／原生验收通过）**。

## 范围、输入与保存

- 依据 `dispatch/r-transcript.md`，只修改 `crates/ui-message/src/view.rs`、`src/view/**`、本 crate README、本报告，以及 `crates/i18n` 三个文件内自己的 `dispatch:r-transcript` marker。
- 输入仍是实际脏工作树，不是 clean HEAD：`d9a9b17f900eccc2cd8ffaf43122990a53a3f793`；初始全局 682 项保留。没有 reset、stash、commit、stage、删除、依赖／manifest／lock／theme 写入，没有嵌套代理，没有停止用户 UI、daemon 或已有 cargo。
- 本轮前置快照：`/tmp/octarium-modern-waves-20261112/r-transcript-baseline.json`。候选源码 SHA256：`/tmp/octarium-modern-waves-20261112/r-transcript-source-candidate.json`。后者的 8 个文件在最终 ck/ckt/clippy/nextest 后逐一比对一致；最终报告自身随后单独计入 delta。
- `.git/index` SHA256 保持 `fde8b15074b2e7406ed7bcc32a82f37be103b9a053853c9b8ca6ef88e56fcaa7`，原 630 个 staged 路径及其 index 字节不变；“无新增 staged”不表示把用户的既有 staging 清空。
- 已读 R3 foundation、R4 shell 交接、当前执行记录、项目／UI／样式／控件／Markdown 契约、完整历史设计 guide；以 `docs/previews/modern.html` 为几何／色彩权威。项目 guide 缺失没有重建。按父级已批准辅助 docs 工具恢复路径直接核对实际锁定 registry `nsh-core-0.4.0`／`nsh-base-0.4.0` 源码，而非猜测 git checkout API。

## 保持的公开 API

```rust
pub type Disclosures = Signal<HashMap<RowId, bool>>;
pub type ViewCopy = ReadSignal<std::rc::Rc<std::cell::RefCell<I18n>>>;
pub enum RowStyle { Session, Child }
pub fn message_row(
    row: ReadSignal<TranscriptRow>,
    disclosures: Disclosures,
    current: Memo<Vec<TranscriptRow>>,
    style_kind: RowStyle,
) -> AnyElement;
pub fn message_row_localized(
    row: ReadSignal<TranscriptRow>,
    disclosures: Disclosures,
    current: Memo<Vec<TranscriptRow>>,
    style_kind: RowStyle,
    copy: ViewCopy,
) -> AnyElement;
```

没有改公开签名、DTO、投影、session authority 或 child reading 路径；两种 RowStyle 仍走同一递归树。新 `view/header.rs` 与 `view/reading.rs` 都是私有子模块，文件名与 `mod` 一致。

## 实现与层级核对 C14–C20

| 层级 | 本轮实现／保留 | 验证边界 |
| --- | --- | --- |
| C14 Transcript → Messages | 行根使用 `typography::BODY`（15pt / 27.75pt）与 Body role；助手无装饰卡片 | ≤780、居中、21.75pt 顶 inset、pane-inset、滚动／follow 属 r-shell 的 conversation owner，本轮不越界写它；需 R5 统一核对 |
| C15 用户消息 | Session 右对齐、内容宽、max relative `USER_MESSAGE_FRACTION` 0.84，MESSAGE=CARD 12pt；精确 UserMessage / UserMessageBorder，1pt border；16.5 / 13.5pt inset | 原生 border 是否达到 preview inset stroke 的像素效果须实测；Child 保留全宽，不强改原策略 |
| C16 助手正文 | 局部 `TextViewStyles` 注入 BODY、h1/h2/h3、strong、3pt accent h2 左线、inline-code inset、小圆角、accent 下划线 link、2pt quote 线、soft-line code frame | 无全局主题覆盖，无替换 ui-text 链接／选择／source；h2 左线是完整行高，不等价 CSS 的 .95em 独立短标，见下方 gap |
| C17 活动组 | 移除外层嵌套 inset 卡；透明共享 row recipe；固定 icon 容器；收起 list、悬停 chevron-right、展开 chevron-down；原始 count/status 尾部固定列 | 单个 View 持有 press/focus/role/label/真实 expanded；不是 selected 代替 expanded；精确 15pt 列与颜色待 R5 token |
| C18 工具行 | 同一安静 disclosure 根、命令等宽、summary 缩略、耗时/status 尾列、error 只来自模型 error；代码只保留一层 frame，ANSI/Terminal 由安全 plain adapter 外框负责 | 当前共享 CONTROL32、shapeCODE4，不能冒充 preview 31/8；不根据工具名／英文状态猜图标或成功 |
| C19 工作状态 | 只有 `work_started_at: Some(Instant)` 才挂 spinner＋真实 elapsed；owner-bound 1s interval 每次从原 start 计算，run 更换／退役即清理 | 不用人工 tick 累加，不给缺时间模型造耗时；精确 pill/spinner token 需 R5；未做 native timer/AX live 验证 |
| C20 payload/source | 稳定 SectionKey、原 source／formatted 分离、image payload identity、原 link policy、ANSI 安全路径保留；copy 改安静 icon，保留 typed localized AX 名与 source/key 再验证 | source icon 在 section 右上角；预留 CONTROL+XS=36pt，避免盖住可选文本／出现空白32pt工具栏；实际窄屏可读宽度／命中需 native 比较 |

正文 rich path 通过 `.styles(reading::modern_styles())` 应用局部 parts，继续 `.code_block_actions(Vec::new())`，不制造 clipboard 确认；显式 source-copy 仍复核同一 `SectionKey` 与原始 bytes。

## 约束逐项

- **Token-only**：颜色均 ColorRole；类型角色 ModernStyled；字重 weight::STRONG；布局用现有 dimension/space/shape，只有 0 是合法字面值。没有 feature-local 颜色／尺寸表或 theme 改动。3pt h2 由现有 BORDER+XXS 得出；缺失精确 token 列为整合需求。
- **真实控件**：disclosure 使用现成 `style::row()` 的五态皮肤、单个原生 View press 根；明确 button role、focusable、locale 名和 `AccessibilityState { expanded: Some(open), ..Default::default() }`。没有额外 AX wrapper，没有伪 selected 状态，没有无回调按钮。
- **i18n**：只在自己的 marker 加 `ModernTranscriptExpand`／`ModernTranscriptCollapse`（同一 `$title` 参数）／`ModernTranscriptWorking`；en-US 与 zh-CN matching keys。已有 ConversationCopySource 复用。没有新增裸英文 UI 文案；原模型／投影提供的文字不在 view 按英文猜测再翻译。
- **Retained identity / no replay**：保留 RowId、SectionKey、child.id keyed each；collapse 只 hidden 不 dispose；child open state 独立保留。queued disclosure 先 `find_row` 且确认当前仍可 disclosure 后才改状态；foreign namespace、移除及能力退役均不执行。copy 继续检查 exact source/key，image identity 不变。
- **Custody / IME / commands**：本轮不触 editor、composer、terminal、host、mailbox 或 command authority；不 mount 替代 native host，不引入 replay／假数据／假操作。不能据此声称实际 IME／AX／键盘／clipboard 已通过。
- **单写者与最小范围**：只在父级开放 grant 后编辑；实际变更扫描无 unowned 源码改动。测试纯逻辑／配置验证不是像素或 compositor 证据。

## 新增测试

`crates/ui-message/src/view/tests.rs` 增 4 个测试，原 2 个 stale source-copy 测试保留：

1. `modern_disclosure_has_true_expanded_state_and_stable_three_state_icon`：expanded 真值、selected=false、pressed=None，三态图标。
2. `queued_disclosure_revalidates_identity_capability_and_descendant_state`：父折叠保留子状态、能力退役、移除和 foreign namespace no-op。
3. `modern_transcript_copy_has_bilingual_matching_arguments`：中英 expand/collapse 含原 title，Working 不 fallback key。
4. `modern_document_parts_cover_reading_hierarchy_without_copy_claims`：核心 parts 存在，未造 code header feedback。

## 实际命令、失败与最终结果

全部 cargo 使用同一 scratch target；没有走会忽略 target-dir 的 `~/.cargo/bin/cargo` 包装器：

```sh
export PATH=/Users/texas/.rustup/toolchains/nightly-aarch64-apple-darwin/bin:$PATH
export RUSTUP_TOOLCHAIN=nightly
export CARGO_TARGET_DIR=/tmp/octarium-modern-waves-20261112/target
```

| 命令 | 最终实际结果 | 完整日志（均在 `/tmp/octarium-modern-waves-20261112/logs/`） |
| --- | --- | --- |
| `cargo ck -p octarium-ui-message` | exit 0 | `r-transcript-ck-final.log` |
| `cargo ckt -p octarium-ui-message` | exit 0 | `r-transcript-ckt-final.log` |
| `cargo clippy -p octarium-ui-message --all-targets -- -D warnings` | exit 0 | `r-transcript-clippy-final.log` |
| `cargo nextest run -p octarium-ui-message --lib` | exit 0；94 run / 94 passed / 0 skipped（原90＋新4） | `r-transcript-nextest-final.log` |
| `cargo nextest run -p octarium-i18n --lib --no-fail-fast` | exit 100；21 run / 20 passed / 1 failed / 0 skipped | `r-transcript-i18n-final.log` |
| `cargo fmt -p octarium-ui-message -- --check` | exit 0；只对 owned crate 格式化 | `r-transcript-fmt-final.log` |
| scoped `git diff --check`（owned files） | exit 0 | `r-transcript-fmt-final.log` |
| active LSP changed Rust paths probe | 5 clean / 0 diagnostics | 工具实际返回，不替代 cargo gates |

首次 `r-transcript-ck-1.log` 保留 4 个真实编译错误：缺 `StyleRefinement` import、mouse callbacks 缺事件参数。`r-transcript-ck-2.log`／`ckt-1`／`clippy-1`／`nextest-1` 保留缺事件参数的第二次失败；最终通过显式 `use nsh_core::element::StyleRefinement` 与 `move |_: &MouseEvent| { ...; }` 修复。不是把第一次失败当作最终成功。初次 fmt check 未通过，随后仅本 crate 格式化并复查通过。

i18n 的唯一最终失败是已知前置问题：`catalog::tests::contract::shipping_messages_format_without_fallback`，`Failure { locale: "en-US", key: "terminal-exited-code", detail: "fixture case 0: unknown fixture argument code" }`。与本轮新增三个 ID 无关；matching registry／双语变量及本轮局部双语测试通过。未触碰他人 fixture 以制造全绿，R5 已有授权修复。首次 i18n fail-fast 日志 `r-transcript-i18n-1.log` 也保留（8/21 run，7 passed / 1 failed），最终明确使用 no-fail-fast 得到完整 21 项结果。

前置 guard 拒绝 ctx_execute 读覆盖的 i18n exact edit，未产生文件变更；按父级 steering 对 own markers 短范围普通 read 后修改成功。不是 agent/provider launch failure，没有换 CLI／代理。后台终态自动 wake 本轮未进入可见消息，最终通过持久 task output／日志读出实际结果；未杀进程。

全 workspace、client build、浏览器 reference 与实际 native/multimodal 验收由后续 R5／父级执行，本轮**未运行／未宣称通过**。

## R5 整合需求与 Native gate（仍开放）

1. 本 grant 冻结 theme。需要精确 Modern code radius8、activity icon column15、tool31、tool hover radius约7、activity6，以及 activity text/title/quiet/success、accent-border quote 等既有或新增 typed shared roles；不得在本 crate 补私有 token。当前使用 closest existing shared values 并诚实标记差异。
2. `TextViewStyles` 可设置 heading border，却没有本轮已验证的短独立 .95em h2 marker hook；当前完整行高左线。内联 code 水平内边距、link underline offset／accent-border、首块 heading margin 以及 code scroll 需结合真实 native parts 布局，不能拿 parts-exists 测试冒充像素完成。
3. 只读 `rows.rs`／`locale.rs` 仍有 WorkDuration/LiveWorkTimer/Placeholder、Input/Output/Source/Thinking 等既有英文或固定投影 locale。需要投影 owner 的 typed metadata／locale wiring；本 view 不能字符串比较猜语义。新增 clock 标签与 controls 已双语。
4. R-shell owner 核对 Messages≤780、居中、顶21.75、pane inset、USER_MESSAGE_GAP28.5、滚动 follow；本 crate 不给每个 row 伪造整个 Messages inset。源码里的 body/roots 不等于该容器已满足。
5. 静态 API 已提供单 View expanded，仍需实际 macOS 的键盘 Enter／Space、Tab focus、hover/pressed/disabled、VoiceOver expanded、source icon命中、collapse后子控件可达性、streaming retained owner／滚动／selection／clipboard／IME、elapsed退役等 live 证据。若原生 View 不桥接键盘，走共享控件 owner 的有证据修复，不能叠 wrapper 或改 selected。
6. 父级需要以 Modern reference 对比 dark/light × 1600/1200/1000/700/500，含真实用户／助手／工具／活动／running/error、Child reading、长命令／code横滚与窄屏。没有截图不是暂停实现的理由，也不是豁免最终 gate。

## 交接判定

本有界 source 实现、94项测试及 scoped gates 可供下一顺序阶段接手；没有扩大 authority。已知 external i18n 失败和精确 token／native 差异完整保留，整体 migration **未最终验收**。独立 reviewer 与父级 final frozen-source rerun 必须继续；不将 HANDOFF_READY 解释为 whole-workspace green 或视觉匹配完成。
