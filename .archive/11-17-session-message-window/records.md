# 调研、真实 Pi 观察与测试证据

记录日期：2026-11-17。状态只描述各检查点当时的实际观察；
[设计](design.md)和[实施门禁](implement.md)中尚未实施的能力不算验收。

**历史记录边界：** 当前计划只保留 session message stream。下文早期会话列表、
摘要、读游标、观察分级等扩展的设计和执行事实仅作审计记录，已从当前计划及
后续依赖中删除，不是暂停排期，也不是继续接线的授权。范围以[入口](README.md)为准。

## 当前源码审计

审计对象为当前工作树。开始时已有大量跨 crate 未提交改动，其中本次关心的
history/window/paging 模块也有新增文件；没有 reset、删除或覆盖这些实现。

| 所有者／证据位置 | 本轮确认的事实 |
| --- | --- |
| `apps/octarium-client/src/nsh/runtime/history.rs`：`SessionMessageManager::project/request/navigate`、`Window::capture_snapshot/display_entries/trim_custody` | 每 session 维护历史前缀、rollover custody、pins、投影缓存；不是一个完整双向位置窗口。custody oldest-first trim 没有可见 pin 保证 |
| `crates/ui-message/src/transcripts.rs`：`Transcripts::project_message_window` | 历史前缀之后仍加入当前 canonical timeline/live；远离尾端阅读也可能被 stream revision 触发投影 |
| `apps/octarium-client/src/ipc/backend/history.rs` 及子模块 | disposable 页缓存与原始 request receipt 分离；请求须显式触发，过期缓存不是新的历史事实 |
| `apps/octarium-client/src/nsh/ui/conversation.rs` 及 `paging`、`state` 子模块 | 已有稳定 row 及 prepend 锚点补偿、older demand、follow；缺少对应的 After 窗口恢复链路 |
| `crates/pi/src/history/pages.rs`：`SavedHistoryPages::read/check_source` | 支持 tail/older、reader 绑定 cursor；len/metadata/source 变化会 reset，包括普通 append；目前没有 After/Around 或持久位置索引 |
| `crates/service/src/backend/history/pages.rs`、`crates/service/src/backend/lifecycle/opening/pages.rs` | 独立 worker 做文件 I/O，service/session/opening/native/catalog/request fencing；应保留而不是把 I/O 搬回 UI |
| `crates/ui-message/src/presentation.rs` 及 `presentation/order.rs` | 有 producer／source 身份、stream epoch、sparse slot、parked identity 的保守交接机制；parked identity 不是原始未提交 body 的持久副本 |
| `crates/pi/src/protocol/message.rs`、`crates/pi/src/protocol/decode.rs` | `responseId` 留在 `NormalizedMessage.raw`；当前未赋给 `producer_message_id`。上层精确身份机制不代表 Pi 已贯通 producer 身份 |
| `crates/domain/src/session/conversation.rs`、`crates/domain/src/session/projection/appended.rs` | 普通 history/live 可用 raw 相等替换；部分 wrapper 允许 normalized-content fallback，不等价于精确身份交接 |
| `crates/pi/src/history/entry.rs` | native envelope ID 赋 `source_entry_id`，raw 保留；custom/branch-summary/compaction 可使用 normalized reconciliation |

当前数值仅作为迁移基线：history window 4,096 entries／64 MiB encoded、最多 32 个
payload windows；viewport target 1,024 entries／16 MiB。传输缓存 32 sessions、
8 pages/session、全局 8 MiB、2 MiB/page、4 个原始未完成请求、TTL 120 秒。
这些是各 owner 的计数，不是进程 RSS 上限。32 × 64 MiB 不能当成全局 64 MiB。
没有全局 visibility-aware resident eviction，也没有可用于 sole live payload 淘汰
的 durable journal。顶层虚拟列表不能限制一个巨大 row 的 markdown／工具后代。

必须保留的行为：exact parent join、冲突/缺口显式化、坏刷新不抹掉已读历史、
source scope 与 opening 分开、SEND 权限与历史读取分开、Copy/raw/provenance、
后台权限／队列／完成回执不随 focus 停止。

## Telegram 参考与适用边界

本轮先搜索，再读取以下官方／一手源码，不以二手文章推断行为。

1. [Telegram API：Pagination](https://core.telegram.org/api/offsets)：
   `offset_id` + `add_offset` 组合可请求 older/newer/around；文档以 20 条为例，
   older 的 add_offset=0、newer=-20、around=-10。这是协议切片语义，不是 UI
   viewport、内存淘汰或客户端在途去重的规范。
2. Telegram Desktop 固定 commit
   `9918118a04f4e7f26649516980f789e89161179d`：
   [data_messages.cpp](https://raw.githubusercontent.com/telegramdesktop/tdesktop/9918118a04f4e7f26649516980f789e89161179d/Telegram/SourceFiles/data/data_messages.cpp)、
   [data_messages.h](https://raw.githubusercontent.com/telegramdesktop/tdesktop/9918118a04f4e7f26649516980f789e89161179d/Telegram/SourceFiles/data/data_messages.h)。
   `MessagesList::queryCurrent/queryFromSlice` 围绕 key 做 lower_bound 后取前后片段；
   切片仅在其已知 inclusive range 覆盖 key 时使用，不跨 gap。
   `MessagesSliceBuilder::sliceToLimits` 围绕 key 修剪；缺额按
   Before(front)/After(back)/Around(key) 请求。`applyUpdate` 检查范围相交，
   不能把 `mergeSliceData` 的集合 union 单独视作连续性验证。
   skipped/full count 使用 optional：未知不是 0，0 才表示已知边界。
3. 同 commit 的
   [tgw_scroll.h](https://raw.githubusercontent.com/telegramdesktop/tdesktop/9918118a04f4e7f26649516980f789e89161179d/Telegram/SourceFiles/tgw/tgw_scroll.h)
   定义带稳定消息身份、top/height、viewport、atEnd 的 scroll snapshot 及
   Capture/Keep/Adjust 接口。本轮只确认声明，不声称验证了具体 anchor 算法。

采用的是“**位置 → 已证明连续范围 → 限额 slice → 双侧补足**”，不是 Telegram 的
线性服务器 ID、精确 total count 或固定 UI 阈值。Pi 的 fork、隐藏 entry、未提交
stream、runtime opening、native reader reset 都需要本项目的证明与状态机。
本轮没有核实 Telegram 全套虚拟列表实现或网络请求去重，设计不以此作保证。

## 真实 Pi 观察

### 隔离与范围

使用本机已安装的 Pi **1.5.2**，不是从训练知识推断协议；当前配置的真实 provider
执行一次带工具的短请求。provider/model 的标识不写入 repo fixture。

- SDK 建立新的私有 cwd、agentDir、SessionManager/sessionDir；不使用用户会话，
  不加载项目扩展、skills、MCP、系统项目上下文或 builtin tools。
- 既有凭据经 `ReadOnlyAuthStorage` 读取；不复制到仓库、不刷新落盘、不打印。
  `ModelRuntime` 禁止自动刷新及后台模型网络；只有显式 inference 产生网络请求。
- 自定义 `window_probe` 工具仅发 update、等待、返回固定字符串，无文件／shell／
  网络副作用。90 秒 deadline、finally dispose；文件权限限制在临时私有目录。
- 本轮没有启动 daemon、IPC 客户端或原生 NSH 窗口。不是全链路／原生验收。

临时观察脚本：`/tmp/octarium-window-live-probe.mjs`。它用于本次授权诊断，未作为
携带本机配置路径的产品脚本提交。成功原始证据目录以 `$PRIVATE_CAPTURE` 代称；
本机绝对位置仅保留在诊断会话中，不提交机器专属目录标识。
其中 `events.json`、`checkpoints.json`、`native-fixture.json`、`report.json` 不进入仓库。
临时目录可能被系统清理；可复现离线断言使用下方脱敏 fixture，不依赖该目录永存。

### 实际结果

总耗时约 **17,863 ms**；30 个事件，最终 **7 个 native entries / 3,184 bytes**。
事件计数：agent_start 1、turn_start 2、message_start 5、message_end 5、
message_update 10、tool_execution_start/update/end 各 1、turn_end 2、
agent_end 1、agent_settled 1；**entry_appended 为 0**。

主序列：

```text
agent_start → turn_start
  → system start/end → user start/end
  → assistant start → toolcall start/delta/end → assistant end
  → tool execution start/update/end → toolResult start/end → turn_end
  → turn_start → assistant start → text start/delta/end → assistant end
  → turn_end → agent_end → agent_settled
```

回调内立即检查 SessionManager，再在 microtask 重查：

| message_end 的 event sequence（从 0 起） | end 回调内尚未提交的 native entry | 随后 microtask |
| --- | --- | --- |
| 3 | system | 新 ID/parent 出现并成为 leaf |
| 5 | user | 同上 |
| 11 | assistant tool-call message | 同上 |
| 16 | toolResult | 同上 |
| 26 | final assistant text | 同上 |

初始另有 model-change、thinking-level-change 两条。每次新 native entry 的 parent
延续当前 leaf；tool execution 的结束与 toolResult message 的提交是不同事件。
start 时未必有 responseId，后续出现的 provider responseId 不等于 native entry ID。
SDK 的 partial 对象可能领先单次 delta；离线 fixture 的 message_update 去掉
`partial/message`，按当前 RPC 的 delta-only 外形回放，更接近 Rust decoder 的输入。

**结论限于这次观察**：message_end/agent_settled 都不能充当 canonical commit 证明；
缺少 entry_appended 时仍需既有历史同步追赶。不能据一次成功推断所有 provider、
abort、crash 或所有 Pi 版本行为一致。

第一次观察本身成功，但探针比较 JS entries 与 JSON 文件时因 `usage: undefined`
被 JSON 序列化省略而失败。修正为先 JSON-normalize 再比较，第二次通过。
这是探针断言修正，不是产品丢失 usage 的结论。

### 固化的测试资产

- `crates/pi/tests/fixtures/pi_window_lifecycle.json`：真实顺序、delta、tool 生命周期及
  native parent 链的脱敏录制。替换 producer/native/tool ID、provider/model、timestamp、
  cwd；保留配对与相等关系。不是新编造的完美序列，也不含凭据或用户会话。
- `crates/pi/tests/history_pages.rs`：`recorded_delta_only_stream_settles_before_canonical_history_catchup`
  是默认执行的离线回归；生产 `decode_record → ConversationState::apply → apply_history_batch`
  逐事件检查已结束的可见消息仍保留；delta-only text 每一步累积正确。对比
  role/blocks/tool identity/error/stop/raw，并在 catch-up 后校验精确 native source ID，
  证明本 fixture 的结构化内容不重复不丢失。system 等隐藏 entry 仍逐条检查 raw。
  期望消息也使用生产 normalizer，不能独立检出双方共享的 normalization 错误；
  本用例不覆盖所有 partial 形态，也不证明 toolcall start 阶段的全部增量表现。
- 同文件的 `isolated_live_history_pages_match_settled_native_entries_without_modification`
  与 `isolated_live_events_reconcile_only_after_native_history_catchup` 是显式 opt-in：
  读取现有隔离产物，不向 provider 发请求。前者走生产 `PiCatalog`／history reader，
  检查原始 entry/parent、分页边界／限额、native 文件未修改；后者检查真实 raw events。

当前普通消息 reconciliation 仍依赖既有 raw equality。上述 replay 不证明目标
producer 身份贯通、DisplayKey handoff、window 双向恢复或 NSH anchor 已实现。

## 测试记录

### 改动前的定向基线

均使用 `--locked --offline`。这些通过是既有行为的基线，不是新设计验收。

| 命令核心 | 结果 |
| --- | --- |
| `cargo nextest run -p octarium-pi --lib history::pages` | 13 / 13 通过 |
| `cargo nextest run -p octarium-service --lib backend::tests::history_pages` | 4 / 4 通过 |
| `cargo nextest run -p octarium-client --lib -E 'test(nsh::runtime::history) \| test(nsh::ui::conversation::paging) \| test(nsh::ui::conversation::state) \| test(ipc::backend::history)' --no-fail-fast` | 50 / 50 通过 |
| `cargo nextest run -p octarium-ui-message --lib --no-fail-fast` | 189 中 188 通过、1 失败 |

已有失败：`view::tests::modern_document_parts_cover_reading_hierarchy_without_copy_claims`，
在 `nsh-core-0.5.1/src/element/reactive.rs:164:9` panic：
`no reactive runtime: signals are used on the engine thread, while components run`。
本轮没有修改无关渲染测试来隐藏此失败。首次 fail-fast 只跑到 167 项，随后重跑完整
189 项；不能把两次计数相加当额外覆盖。

日志：`/tmp/octarium-window-pi-baseline.log`、`/tmp/octarium-window-service-baseline.log`、
`/tmp/octarium-window-client-baseline.log`、`/tmp/octarium-window-messages-complete.log`。

### 新增回归及重放

```sh
cargo ckt -p octarium-pi --locked --offline
cargo test -p octarium-pi --test history_pages --locked --offline

# 显式选择已经存在的隔离产物，不调用 provider
OCTARIUM_PI_LIVE_HISTORY_FIXTURE="$PRIVATE_CAPTURE/native-fixture.json" \
OCTARIUM_PI_LIVE_EVENTS="$PRIVATE_CAPTURE/events.json" \
cargo test -p octarium-pi --test history_pages isolated_live \
  --locked --offline -- --ignored --nocapture
```

`cargo ckt` 通过；真实产物 `isolated_live` 两项通过，其中 native history 被分成 4 页，
raw entries/parent 精确保留，文件内容未变。新增离线 recorded replay 单项通过。
加强逐事件／结构化断言并完成格式化后重跑：`cargo ckt` 通过；默认
`history_pages` 为 1 通过、3 项显式 ignored；opt-in `isolated_live` 为 2 通过。
`rustfmt --edition 2024 --check crates/pi/tests/history_pages.rs`、本轮 tracked
文件 `git diff --check`、新计划 15 个相对文档链接存在性检查、fixture 路径/凭据
敏感字段检查通过。日志在 `/tmp/octarium-window-final-{ckt,pages,live}.log`。

### Workspace hand-off 检查

按根 README 在当前完整工作树执行，不改动本轮之外的文件：

| 检查 | 实际结果 |
| --- | --- |
| `cargo fmt --all -- --check` | 未通过；差异在 daemon subscription、agents tests、service、sessions、ui-sessions、wire 等本轮未编辑文件；本轮 Pi 测试单文件格式通过 |
| `cargo check --workspace --all-targets --locked --offline` | 通过；有 nix 0.28.0 future-incompatibility 提示 |
| `cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings` | 未通过；`crates/pi/src/process/supervisor/stdio.rs:296:25`、`:410:21` 的 `session_id: session_id` 触发 `redundant field names in struct initialization`；本轮未编辑此文件，未建立其改动前 clippy 基线 |
| `python3 scripts/test_client_daemon.py -- cargo test --workspace --all-targets --locked --offline -- --test-threads=1` | 调用侧 300 秒限时先到，子 cargo 继续执行后以相同 NSH reactive-runtime 缺失失败结束；`octarium-ui-message` 为 188 通过、1 失败；workspace 后续 suites 未全部执行 |
| `rustqual . --no-fail --compare rustqual-baseline.json --fail-on-regression --fail-on-warnings` | exit 0；未刷新 baseline |

workspace 测试已完成的部分包括 Pi lib 224 通过、client lib 405 通过/3 ignored、
daemon lib 85 通过；这些不是所有 workspace 测试总计。超时后确认测试进程已退出，
没有把一个仍运行的测试当作最终成功。完整结果保留在
`/tmp/octarium-window-workspace-{fmt,check,clippy,tests,rustqual}.log`。
新设计及全工作区均未获得“全绿”验收。

### 未完成的验收

- 新定位协议、branch 索引、After/Around、append-tolerant reader：未实现／未测。
- service 新 custody/handoff、全局 resident budget、off-tail 零投影：未实现／未测。
- daemon → IPC → client window 的真实关联链路：未测，旧套件已退役。
- 原生 NSH 几何、键盘／读屏、SEND 业务、跨平台性能：未测。
- [implement.md](implement.md) A–E 的开放门禁必须逐项关闭，不是参考建议。

## S 系列执行记录

### W1 基线（2026-11-17）

- 以临时 index 把当前完整工作树（含未提交与未跟踪文件，遵守 `.gitignore`）快照为
  commit `6e70d733`，挂在 `refs/baselines/11-17-conversation-w1`；未改动 `main`、
  用户 index 或工作树。
- 三个隔离 worktree：`../minipi-ui-conv-s0a`（S0a）、`../minipi-ui-conv-s0b`（S0b）、
  `../minipi-ui-conv-s1a`（S1a）。实施 agent 不提交，由主 agent 提取差异合入。
- 三路执行均使用 `magpie/opencode-go/deepseek-v4.1-flash:max`；具体设计、边界与验收由主 session 冻结，实施 agent 不自行派发。
- 主工作树合流前验证：`cargo check --workspace --all-targets --locked --offline` 通过；
  `cargo fmt --all -- --check` 失败（已有 daemon subscription 等格式差异）；
  `cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings`
  失败于 `crates/pi/src/process/supervisor/stdio.rs:296,410` 的
  `clippy::redundant_field_names`；rustqual regression/warnings 门禁通过。
- 根 README 的 workspace 测试命令在 240 秒工具期限内未完成，运行到 service
  idle 测试时被终止；这是未完成验证，不计通过。`octarium-ui-message` 的独立基线
  nextest 再现 `view::tests::modern_document_parts_cover_reading_hierarchy_without_copy_claims`
  的 `no reactive runtime: signals are used on the engine thread, while components run`
  失败，位置为 `nsh-core-0.5.1/src/element/reactive.rs:164:9`。
- 合流前审查发现 S1a 初版对 Append 身份／sequence 的校验不足；S0b 初版把缓存
  写入放在 `debug_assert!` 内，release 不会执行。主 session 已要求在原 worktree
  修正并补回归；这些初版不作为已验收结果。
- 本节记录启动与基线事实；各阶段结果在合流后追加，不预填成功。

### W1：S0b 合流与边界

- 主 session 已复核并合入 `ui-text` 的 section-local `StreamingMarkdown`、
  `TextDocument::new_streaming` 与 `ui-message::section_document` 接线；逐文件验证主工作树
  仍等于 W1 快照后应用差异，未暂存、未提交，未覆盖其他工作。
- 保留上一步已准备的顶层块；仅当累积 source 是原 prefix、完整 definitions 相同、
  AST 节点与 normalized range 相同，才跳过该块的 AST → NSH `Block` 转换。
  heading（含容器内 heading）不复用；footnote、迟到 definitions、source 替换保守失效。
  source map 与原始 Copy bytes 仍由当前完整 source 建立。
- **性能边界**：仍全文解析 AST、构建整份 NSH `Document`；NSH 0.5.1 的 `Block`
  是拥有 `Vec`／`String` 的值，复用时仍需克隆 payload，并非零拷贝或 O(delta) parser。
  带 `markdown_context` 的 fragment 继续全文准备，不声称覆盖该路径。
- release 缓存写入已移出 `debug_assert!`；实施 worktree 的 release 定向测试 2/2
  通过。主工作树合流后 `cargo ck`／`cargo ckt` 对 `octarium-ui-text`、
  `octarium-ui-message` 均通过；ui-text nextest 57/57，生产 section 定向组件测试 1/1。
  所有命令均带 `--locked --offline`。
- 实施 worktree 的完整 ui-message nextest 为 189/190；唯一失败与上述 reactive-runtime
  基线一致。没有运行真实 provider 或原生窗口。本项证明转换复用与等价性，不关闭
  全文解析成本、fragment 增量准备或 A–E／原生资源门禁。

### W1：S0a 恢复、合流与发布门禁

- S0a 初次执行在 1,800,000 ms 超时，主 session 检查 partial diff 后恢复同一 Flash
  执行者；恢复版已逐文件核对 W1 快照并合入，未暂存、未提交。
- `SessionRow` 改为带 publication identity 的 `Arc<RowRecord>`；未变化行分享同一 record，
  source key/revision 与无 revision 变化的 opening 等事实决定 row / NativeTab 重建。
  controller 只投影 source/local dirty key；本地 Bound、edit ACK、discovery 失效也携带
  key。latest 邮箱累积 dirty union，自行隔离 request/service/workspace 替换。
- 组合生产路径测试覆盖 50 行中的 1 行 source 更新：row、tab、controller 投影均只执行
  1 次，另外 49 行 record/publication 不变；后续另一行本地 ACK 也能到达 `Latest.take`。
  删除 key、全量 scope reset、locale 与 discovery 失效另有门禁。
- 主工作树 `cargo ck` / `cargo ckt`（ui-sessions、client）通过；ui-sessions 全部
  129/129，client 的 projection/latest/tab_activity/hosts 定向 40/40 通过。
- 限制：仍有 O(N) 轻量 source key/revision 扫描与句柄采集；全局 inspection/discovery/
  queue receipt、locale 变化保留 all-dirty 回退。不把它描述为全链路 O(delta)，也未以
  headless 门禁替代原生窗口和真实 provider 验收。

### W1：S1a 合流与补丁门禁

- 主 session 已复核并合入 conversation facet 的 `Unchanged | Set` 字段补丁与 timeline 的
  `Unchanged | Append | Replace`；wire schema/min 同步为 17/17，旧 peer 明确拒绝。
- Append 要求旧 timeline 为精确非空 prefix、尾部非空 native `source_entry_id` 与 sequence
  锚点、所有追加 sequence 存在且严格前移、native identity 唯一；producer ID、hook ID、
  marker ID 不能替代 native identity。旧 baseline 自身重复 native identity 也退回 Replace。
  窗口滑动、重排、替换或证据不足均 Replace，原有 sparse 值不因 Replace 被规范化。
- apply 在 clone 上完成完整校验；错误不发布部分字段。daemon 仍以已交付 baseline 计算，
  client 仍使用原 revision/cursor resync 路径；stream-only 补丁不携带 timeline。
- 主工作树合流后 `cargo ck`／`cargo ckt` 对 `octarium-wire`、`octarium-daemon`、
  `octarium-client` 均通过；wire nextest 66/66、daemon `subscription_patch` 5/5、client
  `session_updates` 5/5。所有命令均带 `--locked --offline`；未运行完整 client 或原生验收。
- 本项关闭 S-G3 的定向补丁门禁，不代表 A 阶段的定位／连续性协议、S1b 读游标或 S2
  streaming reducer 已实现。补丁仍共享完整 snapshot 的 bootstrap/resync 权威。

### W1：全客户端回归与本地回执失效修复

- 合流后的完整客户端门禁发现四项回归，未作为基线失败忽略：三个 tab activity 断言，
  以及真实 daemon 的编辑发送停留在 `ComposerSavingDraft`。根因分别是 observer 首次订阅
  不能只依赖 mailbox dirty keys，以及异步草稿回执只有 `needs_frame`、没有 session key。
- 草稿 import/open/send/disk 的异步变化现在携带精确 session key，经 controller poll 进入
  dirty projection；退役 owner 的回执也走同一路径。无 backend revision 变化时，真实
  draft store 落盘后 sendable 恢复，其他行的 Arc/publication 不变。
- 权限决定回执与撤销也返回精确 session key；permission subscription/readiness 变化只
  失效具有权限请求的行，避免冷会话的提交中／已接受状态停滞。
- tab observer 保留轻量 publication 索引，覆盖 first-seen、scope 替换和无显式 dirty 的
  publication 变化；native observation 仍只为失效／正在阅读的行构造。
- 主工作树 `cargo ck`／`cargo ckt`（ui-sessions、client）通过；ui-sessions nextest
  131/131；daemon wrapper 下完整 client nextest 415/415、3 skipped。真实 daemon
  创建→打开→编辑→发送→观察回复的回归单独通过。以上不替代完整 workspace 或原生验收。

### W2：执行拆分与待验收接口

- W2 从统一快照 `876a0e17280ff64982e1d4a0d0bec3cd8dda2963`
  （`refs/baselines/11-17-conversation-w2`）启动。S0c、S0d 分别在独立 worktree
  执行宿主 LRU 与工作区会话列表；仍由主 session 规划、Flash Max 执行。
- S0c 以 8 为 soft host budget；当前选中、IME、未收妥的 native ACK／编辑／请求与
  close custody 不得驱逐，全部 pinned 时允许暂时超额，解除后收敛。逻辑 tab、controller
  draft owner 和已有 runtime navigation 不随 native host 销毁；不另建草稿存储。
- S0d 先用当前工作区 rows 的轻量摘要，不提前接管 S1c 订阅。虚拟行必须按 reactive
  index 取当前 identity；所有动作重新校验 scope／incarnation。Compact 返回列表不关闭
  会话，且不得靠隐藏外层容器遗留可交互的绝对定位 native body。
- S1b 的事实采集确认：`HistoryApplyMode::Full` 不是 root-reaching ancestry 证明，
  opening `source_revision` 也不是持久消息源身份；不能从物理尾页计算完整未读数。
  因此主 session 将 S1b 分成基础事实、service／wire 接线、metadata 节流与客户端读取
  确认三个小批次，不让执行者自行扩展方案。
- 第一小批次要求 `MessageKey` 使用 backend/workspace/session、durable membership epoch、
  immutable native session ID 与 native entry ID；service epoch 留作请求 scope，不写成
  持久 cursor。domain 保存来自 typed `SessionEntryKind` 的分类，仅当 confirmed leaf
  沿 parent 到明确 root，且没有缺失／重复／cycle／Unknown 分类／未确认覆盖歧义时，
  才给出 canonical message IDs。不能证明时为 Unknown，token、metadata、hook 不计未读。
- cursor 复用 backend registry 的单一 durable owner，通过最新 durable state 下的 CAS 与
  原子写入提交；失败不得推进内存或磁盘。store 不负责比较 entry 字符串顺序，后续 service
  必须以当前 branch 次序证明前移。第一小批次尚未接入命令或发布，不预填 S-G4 通过。

### W2：宿主、列表与读状态基础合流

- S0c 已合入 soft limit 8 的宿主 LRU：所有 leaf 的当前选中、IME、未完成 native
  回执／编辑／请求和 close custody 都是 pin；全部 pinned 时允许暂时超额。移除前先撤销
  callback authority，挂载 owner 由 keyed cleanup 释放；未选中的逻辑 tab 不因新 publication
  自动重建 native body。主工作树 host／custody 定向测试 29/29 通过。
- 草稿内容与附件 occurrence 仍由唯一 controller owner 保管；丢弃 view 后再投影同一 owner
  的测试通过。它不是完整 native 驱逐→重挂载→零重复提交的端到端证明。历史 bookmark
  仍受现有 runtime navigation 的来源 fence 和 32 个 retained windows 上限约束；S-G7 未关闭。
- S0d 已合入工作区内的虚拟会话列表、搜索、轻量 preview、状态和未读提示；列表先复用
  当前 rows，不提前实现 S1c 订阅。虚拟位置按当前 index 取 identity，点击重新检查
  request／service／workspace／incarnation，仍调用既有 select_session，未引入 preview tab。
- Desktop 列表受 workspace 最小宽度约束，不足时可显式打开 overlay；Compact Back
  从会话返回列表、再返回工作区，不关闭逻辑会话。主 session 增补 desktop→Compact
  测量路径的回归，首次进入按当前 active leaf 选择页面，后续测量保留 Back 状态。
  layout 断言 harness 现在一律重新抛出 component 捕获的 panic；12/12 通过，不能用
  旧 harness 吞掉断言的结果冒充验收。真实 recycled native cell、键盘／AX／overlay
  几何与平台焦点仍未完成原生验收。
- 主 session 另修正仅 last_activity 改变时的来源失效，并让 preview 最多读取 160 字符
  加一个 look-ahead 后停止，不再为列表复制和扫描整段流式回答。
- S1b 基础已合入 typed MessageKey、canonical entry 分类、root-reaching branch 证明和
  registry CAS。实际 apply_history_batch 的重复 native ID 不再先被静默去重而留下假证明：
  同一响应的重复或后续冲突最多保留一个额外 metadata 歧义证据，不生成第二个 timeline
  条目；精确后续确认幂等，完整 reset 可恢复。pending entry 不冒充 confirmed leaf。
- wire schema／minimum 为 18／18，携带 typed metadata 分类。API／domain／store／wire／
  i18n nextest 共 472/472 通过；daemon wrapper 下完整 client nextest 437/437、3 skipped
  通过。主工作树受影响包 cargo ck／cargo ckt 与 workspace all-targets check 通过。
- 上述结果仅关闭这些定向实现门禁；S1b 服务命令／snapshot／wire 发布正在独立小批执行。
  规则由主 session 冻结：当前 service fence、确切持久来源、当前分支消息键、仅前移、
  成功落盘后发布；缓存读状态避免 token 热路径读取 registry。UI 自动已读和摘要合并／
  phase 立即发送尚未接线，不预填 S-G4、W2 或整个 session-window 完成。

### W2：扩大验证与 S1b 服务子批检查点

- 合流后 workspace all-targets check 通过；完整 wrapper workspace test 未通过：client
  中 `nsh::window::tests::terminal::daemon_terminal_survives_workspace_navigation_and_retires_after_close`
  报 `terminal navigation stalled`（`apps/octarium-client/src/nsh/window/tests/terminal.rs:52:13`），
  client 当次 437 passed、1 failed、3 ignored。相同测试隔离重跑通过，尚未定位间歇原因，
  不能写成基线失败或已修复。日志 `/tmp/session-window-w2-workspace-tests.log`、
  `/tmp/session-window-w2-terminal-repro.log`。
- 主工作树 service nextest 527/527 通过；ui-text／ui-message 合计 247 项中 246 passed，
  唯一失败仍是本轮前已重现的
  `view::tests::modern_document_parts_cover_reading_hierarchy_without_copy_claims`：
  `no reactive runtime: signals are used on the engine thread, while components run`。
  日志 `/tmp/session-window-w2-main-service-all.log`、
  `/tmp/session-window-w2-main-markdown-all.log`。
- workspace fmt 仍有未关闭差异；只格式化本批所有的 host／custody／conversation patch
  文件，没有整体改写其他工作。clippy 仍被 `crates/pi/src/process/supervisor/stdio.rs:296:25`
  和 `:410:21` 的既有 `session_id: session_id` 冗余字段名阻断。rustqual comparison
  命令返回 0；它不是零发现的声明。
- S1b service 子批以 `refs/baselines/11-17-conversation-s1b-service`
  （`9a956b0d32df24aa2bda98173ef02afc94c87591`）在独立 worktree 实施。首次 30 分钟
  超时后保留全部 diff／新文件，并恢复同一 Flash executor 单次有界收尾；没有合入半成品。
- 主 session 审查补充两项必需 fence：MarkRead 的最新 registry 读取不得吞掉其他会话的
  待发布变更；resident branch 必须匹配 admission membership epoch、retained owner 和
  native identity，不能用新绑定的来源给旧 resident branch 确认已读。该子批仍未验收，
  schema 19、命令、读状态投影和新测试结果在该检查点只属于该 worktree，不是当时主工作树已交付能力。

### W2：S1b 服务读状态子批合入（22:00 检查点）

- 上一检查点的待验收服务子批现已合入主工作树。主 session 直接补齐并复核最后的
  resident 来源 fence：新 admission 捕获 retained owner 和 durable membership epoch，
  确认当前 resource 的 native identity；旧 resident 不能因 registry remove／re-add 或新
  native binding 而获得新来源的已读权限。未知 epoch 或读取失败均不授予权限。
- `Command::MarkRead { service, through }`、`SessionSnapshot.read_state` 和 wire DTO／
  field patch 已接通，schema／minimum 为 19／19。命令验证 service、成员 epoch、
  native session、完整当前分支及 canonical message key；只允许当前分支内前移，
  相同位置幂等，倒退、off-branch、歧义或截断证据均拒绝。store CAS 成功落盘后才发布，
  失败不推进缓存。它不是 runtime 执行意图，不依赖 focus／mount，也不隐式打开 runtime。
- 定向回归覆盖相同 native 和不同 native 的 registry ABA：保留旧 owner／branch 后
  重新注册同一 session，旧 branch 不得按新 epoch 确认已读。即使新的 durable cursor
  从其他 adapter 可见，旧 resident 投影仍为 Unknown／无 latest，不冒充新分支证明。
- session 发布只读已有内存缓存，不在 token 热路径读 registry；worker 最快每 250 ms
  刷新一致索引，完整比较来源与游标，保留其他会话的待发布变更。命令最新读取局限在
  本次校验；成功仅更新目标来源，失败不吞掉后续索引差异。只读权与既有 queue／permission
  custody 分离。token／message_end／title 不增加 canonical unread count。
- 当前仍有明确性能边界：每次 session 发布的 canonical branch 证明会扫描 history／
  pending／branch，复杂度为 O(H + P + B)，不是 O(delta)。客户端只增加 read-state-only
  publication 的失效回归，列表仍未切换到服务端 unread，自动 mark_read 未接线。
- 主工作树受影响包 cargo ck／cargo ckt、workspace all-targets check 通过。核心
  nextest 1020/1020（API 26、service 535、store 254、telemetry 2、ui-sessions 132、
  wire 71），daemon 单独 86/86；daemon wrapper 下 client nextest 439/439、3 skipped。
  日志 `/tmp/session-window-s1b-main-core-tests.log`、
  `/tmp/session-window-s1b-main-daemon-tests.log`、
  `/tmp/session-window-s1b-main-client-all.log`、
  `/tmp/session-window-s1b-main-workspace-check.log`。
- 完整 wrapper workspace 串行测试仍为红色，不能用上述定向结果代替：本次 client
  438 passed、1 failed、3 ignored，失败为
  `nsh::ui::settings_syntax::tests::mounted::mounted_theme_selection_persists_and_native_import_reload_preserve_preview_source`，
  `apps/octarium-client/src/nsh/ui/settings_syntax/tests.rs:13:9` 报
  `syntax catalog did not publish`。隔离重跑通过，尚未定位间歇原因；前次 terminal
  超时在本次完整运行通过，同样不能据此认定已修复。日志
  `/tmp/session-window-s1b-main-workspace-tests.log`、
  `/tmp/session-window-s1b-syntax-isolated.log`。
- 最终 fmt check 仍有现存工作树差异；只修正本批拥有的小范围格式，不整体格式化
  其他未提交工作。clippy 仍由前述 stdio.rs 的两个既有冗余字段名阻断，rustqual
  comparison 返回 0。`git diff --check` 通过，没有 stage／commit／reset，main HEAD 未改变。
- 本次在服务发布子批边界交接：摘要 ≤4 Hz／phase 立即发送、客户端 canonical 可见
  消息确认、S1c／S2 尚未实施；S-G2、S-G4、S-G7 的剩余条件及原生 UI／完整 workspace
  门禁未关闭，整个 session-window 计划不标记完成。

### 范围修订：只保留 session message stream（22:33 用户确认）

- 从 README、设计、接收／传输方案和实施计划中删除会话列表产品、搜索／摘要、
  读游标及未读、Index／Focus、跨工作区导航的实施阶段、依赖与测试门禁；不再把
  这些内容标成暂停后继续。旧 W1／W2／W3 编排不再使用。
- 当前只保留事件接收、stream reducer、未提交 custody、canonical handoff、字段
  补丁／delta、脏集发布、消息行／Markdown 增量展示，以及受流式更新直接影响的
  follow／anchor／阅读范围恢复。重排后的 P1–P5 不构成实现完成声明。
- 已执行的超出范围改动不回滚，仅保留上述历史审计记录；此前停用的 Sessions
  栏没有重新挂载或接入数据。独立宿主／草稿／Dock 产品改造不继续排期。
- 本次只修改文档和索引，核对范围残留、相对链接与空白差异；未新增生产代码，
  未重跑 Rust 构建或将此前未通过的 workspace／原生门禁标为通过。

### P1 准备批次：共享 delta reducer 与录制回放（23:30）

- 主 session 冻结接口、合并语义、文件边界与验收，Flash Max 执行隔离的 domain
  抽取。`StreamingMessage::apply_delta(MessageDelta) -> Vec<serde_json::Value>`
  已合入生产 `ConversationState`：按原始顺序处理 Batch，保留稀疏 slot、工具参数
  buffer、authoritative end replacement 与未知 payload；slot 溢出返回的原始证据由
  原 timeline 路径保留。未引入 sequence／offset 猜测或 token 去重。
- 新增 10 个 reducer 测试，包括具体期望、UTF-8、重复 token、错误目标、slot
  溢出、Batch 顺序与确定性随机序列。它们验证纯 merge 及生产入口，不改变
  MessageStart／MessageEnd／history 的所有权和提交规则。
- 新增 Pi 已录制事件的两个离线回放：end／settled 后、没有 entry_appended 时，
  内容在迟到 history 前仍可读；history 后仅真实 native ID 被采用。录制中两个
  assistant 的 responseId 均迟于 start，且不同于 native entry ID，仍只保留在 raw；
  该样本不证明 provider ID 的唯一性／作用域，不提升为 producer 身份。
- Pi 既有 history replay 断言仍假设冲突 native ID 被静默去重。新 branch proof 已
  故意保留每 ID 至多一个歧义 metadata。将测试改为核对 4 个唯一 ID／7 条证据、
  3 个可见 body 不重复，以及重复冲突不继续增长；没有放松生产冲突规则。
- 主工作树验证：`cargo ck`／`cargo ckt -p octarium-domain --locked --offline`
  通过；domain nextest **112／112**，Pi `domain_projection` **56／56**，service
  nextest **536／536**；workspace all-target check 通过。日志分别为
  `/tmp/session-stream-p1-main-domain-{ck,ckt,tests}.log`、
  `/tmp/session-stream-p1-main-pi-tests.log`、
  `/tmp/session-stream-p1-main-service-tests.log`、
  `/tmp/session-stream-p1-main-workspace-check.log`。
- 未关闭：精确 producer／source handoff、EndedAwaitingCanonical 显式状态、sole
  uncommitted custody、旧 preview 预算淘汰、StreamDelta、原生及后半链路门禁。
  既有 raw／授权 normalized-content reconciliation 仍保留；本批不算完整 P1。
- 只读事实收集子 agent 达到 900 秒上限，已停止且未重试；未修改源码。主 session
  直接核对了身份与 reducer 路径，未把该超时记作完成。未暂存、提交或运行真实 provider。

### P1 匿名中断保留（2026-11-18 00:05）

- 主 session 规定状态、呈现 key、文件边界与测试；Flash Max 隔离执行。切换消息
  时，Visible 且有正文的匿名旧预览保留，closed／Interrupted／非流式，不可由另一
  匿名 end 重新认领；空 metadata 不保留，Hidden 不泄露。有 observation sequence
  时使用 Presentation 局部 key，并保留 sparse slot 与原 DisplayKey。该 key 不构造
  native／producer 身份，canonical 抑制和旧 reconciliation 的权限不放宽。
- 原执行子 agent 达 1200 秒上限；主 session 停止该 lane、保存 diff、逐项审查后，
  仅做一次有限恢复：格式化、README key 形状纠正与验证，没有追加功能设计。
  恢复报告 `/tmp/session-stream-p1-anonymous-custody-recovery.md`，审查补丁
  `/tmp/session-window-checkpoints/p1-anonymous-custody-reviewed.patch`。主 session
  确认七个目标文件相对隔离基线未另改，再合入主工作树；未暂存或提交。
- 主工作树 `cargo ck`／`cargo ckt -p octarium-domain -p octarium-ui-message`
  通过；domain **116／116**、UI presentation order **13／13**（180 skipped）、
  Pi domain_projection **56／56**。日志在
  `/tmp/session-stream-p1-main-custody-{ck,ckt,domain-tests,order-tests,pi-tests}.log`。
- 隔离全量 ui-message **192／193**，唯一失败仍是
  `view::tests::modern_document_parts_cover_reading_hierarchy_without_copy_claims`：
  `no reactive runtime: signals are used on the engine thread, while components run`，
  位于 nsh-core 0.5.1 `src/element/reactive.rs:164:9`；未删除断言或修无关 runtime。
- B5 仍未关闭：旧 128 条／8 MiB 预算会淘汰 sole uncommitted evidence；本批不是
  durable custody、精确 handoff 或完整 P1。service 无 entry_appended 的串行
  catch-up 仍在隔离执行，最后一个 empty reply 后的定时受限补读尚未合入。
- 当前 workspace all-target check 通过；完整门禁并非全绿：fmt 仍有 25 个旧差异块；
  clippy 在 Pi stdio 两处 `session_id: session_id` 报 redundant field names；
  wrapper tests 在 architecture icon 扫描报 conversations.rs 的未注册 `x`，即使
  此模块已停用仍被源码扫描。没有借此恢复或继续开发会话列表。rustqual 命令通过，
  但报告 violations 1067→1244、TQ 63→60，不能称为质量提升。完整日志为
  `/tmp/session-stream-p1-main-workspace-{fmt,clippy,tests}-current.log` 与
  `/tmp/session-stream-p1-main-rustqual-current.log`。

### P1 service 审查发现（00:12，实施未验收）

- 第一段隔离执行也达到 1200 秒上限；保留 tracked diff 和两个 untracked 文件后，
  主 session 运行新测试，5 个中 3 通过、2 个 setup 失败：MessageStart 已把
  Starting 变为 Running，旧快照不能用于比较 End 的副作用；另一个只 attach 的
  Starting resource 不能 prepare workspace。恢复执行只允许纠正这两处 setup、
  诚实命名反序测试、补 README 和验证，不允许自行扩展生产设计。
- 生产源码另有未关闭的反序缺口：`project_message` 对普通可见消息无条件把
  Live 投影 push 为 Message；`TimelineItem::replaces_live_projection` 的 raw／授权
  normalized-content 匹配只供 incoming history 替换 live。canonical 先到、End
  后到仍可能形成两个 body；后续 After 不会自动重送 cursor 之前的 canonical。
  不能将当前串行补读或其测试命名为任意反序恰好一次的证明，也不强行 Full replay。
- 后续受限补读由主 session 单独设计：原有 pump 无事件仍由 host 每空闲 5 ms
  驱动；只在 due 时检查 ended 目标、沿用单读 owner，不新建线程。拟定的窗口为
  最多 30 秒／16 次额外读，250 ms 起步、退避至 2 秒；重复 settled 不续期，耗尽
  保留 body，source／lease／owner 变化立即失效。此处是执行设计，不是已合入能力。

### 用户回归与 JumpLatest 诊断（01:38，尚未关闭）

- 用户确认旧修复不足：JumpLatest 能定位到最新消息，但其下仍有一大段已读历史；
  滚到绝对底部又看到同一条最新消息。因此验收必须同时检查目标位置、目标下方
  的旧历史残留与重复尾消息，不能只验证一次滚动或按钮状态。
- 已合入的 native preview／legacy stream 分流只修复一个可独立复现的重复来源：
  当前预览被 canonical 消费后，空投影不能再启用 legacy stream。对应测试通过，
  但不能覆盖这次 settled、没有 active／retained preview 的真实尾窗口。
- 私有只读 windowed capture 的两个 retained 尾窗口均无 streaming／suspended；
  canonical native IDs 各自唯一。较长尾消息为单一 assistant，Text 4605 字符、
  260 行、14 个标题。私有正文未加入仓库或日志。opt-in `observed` 测试用实际
  SessionMessageManager 连续执行六次 JumpLatest 与独立 revision 更新，比较完整
  section 序列和 canonical contributors，1／1 通过。这只排除了该快照下的纯
  客户端模型增殖，不是 native 挂载或像素证据。
- 录制的 30 个 Pi 事件已新增 first-input 投影控制：第一条 User 从 End 起一直
  恰好一行；空 Full、迟到 canonical Incremental、重复 Incremental 均保留原
  raw／blocks 与 `RowId(1, DisplayKey(8))`，七个 canonical ID 不丢失。此测试强制
  推进 revision，未覆盖 service 真实发布节奏或用户截图中的 viewport；首消息
  消失问题仍开放。
- 隔离 headless NSH mount lane 首次因测试自身 Sender 在 host join 后才释放而
  超时。保留 patch 与 stack sample 后，仅加 `drop(harness)` 再 join；90 秒外部
  上限内两个原测试均通过，证明短文本下真实 transcript 的 keyed source 更换、
  live connected node 数与 User 几何正确。它们没有历史页、长 Markdown 或
  `reading()` 先发布旧 rows／新 namespace 的过渡，故未合并为问题关闭证据。
- 正在隔离补足“历史页＋长 Markdown → interim reading → 最新尾窗口”的真实
  mount 转换，并核查 native host 对 Remove／Delete 的语义。执行仍由 Flash Max
  按主 session 冻结步骤进行；不改消息正文去重，不引入 StreamDelta，不恢复列表。
- service catch-up 候选仍未合入：原有 536 个主线测试通过，但候选新增 End 读后
  三个 idle repair 测试失败，需要区分未应答读的测试 setup 与生产 idle 权威变化；
  不得删除这些断言或把额外读当作无害。30 秒／16 次受限重试尚未派发。

### 回到统一消息流与 P1 当前边界（02:43）

- 用户已要求停止单独排查 JumpLatest，继续统一消息流。长 Markdown mount lane
  超时后保留隔离 patch，不再重试；重复尾消息和首条 User 消失仍是未关闭回归，
  不能因纯投影、录制回放或短文本 headless 控制通过就宣布修复。
- domain 合入受限的 canonical-before-End 交接：唯一非空 producer、同 role/tool、
  局部 observation 顺序及已确认 canonical metadata 必须一致，并仍通过既有
  raw／授权 normalized reconciliation。歧义、provisional 或冲突不抑制 live；
  不对无 producer 的普通 Pi 猜测身份。主线 domain 127／127、Pi 全包 224／224。
- event catch-up 已合入，范围收紧为 Applied MessageEnd：只使用原有单读与合并位，
  不由 AgentSettled 触发。空读保留 ended body，不保证最后空读之后的迟到持久化。
  曾尝试在 history completion 后重置 idle；该设计违反 quiet completion 不得 rearm
  的原契约，已移除，旧 quiet／fresh-settlement 权威断言保留。主线 service
  542／542，通过日志 `/tmp/session-stream-p1-catchup-main-tests.log`。
- sessions 合入 `HistorySource`：局部 Arc identity，真实 native/file 变化（含 ABA、
  Some→None）或验证成功的 observation 替换时轮换；同值、title、普通 runtime
  attach/detach 不轮换，RetainedOwner 不变。主线 sessions 169／169，通过日志
  `/tmp/session-stream-p1-history-source-main-tests.log`。它本身尚不拦截旧回执。
- 正在隔离实施 accepted／deferred history receipt fence：发送前捕获 lease、
  RetainedOwner、HistorySource，只绑定实际接受的 request；完成时在任何
  recovery／body／cursor／settings／bootstrap 副作用前验证。旧 settings context
  的同 source 回执仍有效；缺 scope 或 ABA 必须 fail closed。当前尚未合入。
- 30 秒／16 次退避补读仍只是旧提案，没有计时器或自动重试落地。B5 的
  128 条／8 MiB sole-body 淘汰风险未改；不能通过无限保留冒充有界 custody。
  P1 仍未关闭，不进入 StreamDelta，不恢复 Sessions/list/readcursor 范围。
- 主线 `cargo check --workspace --all-targets --locked --offline` 通过，日志
  `/tmp/session-stream-p1-main-check-0226.log`；这不替代尚有红项的完整 workspace
  门禁，也不替代真实 daemon→IPC→NSH 及原生几何验收。
- 02:46 重跑根 README 门禁：fmt 仍有无关工作树差异；本轮自己添加的
  `apps/octarium-client/src/nsh/runtime/history/tests.rs` 格式差异已定点修正并
  `cargo ckt -p octarium-client` 通过。clippy 仍阻于
  `crates/pi/src/process/supervisor/stdio.rs:296:25`、`:410:21` 的
  `error: redundant field names in struct initialization`，未改无关实现。
  完整 wrapper 测试仍在 architecture 资源检查失败：
  `apps/octarium-client/tests/architecture/resources.rs:86:5` 扫描未挂载的
  `apps/octarium-client/src/nsh/ui/conversations.rs`，要求缺失的 `x` 图标；
  30／31 通过，不能记为 workspace 测试全部通过。
- 对应日志为 `/tmp/session-stream-p1-main-fmt-0244.log`、
  `/tmp/session-stream-p1-main-clippy-0244.log`、
  `/tmp/session-stream-p1-main-workspace-tests-0246.log`。
  rustqual 命令退出 0，但报告相对基线 violations 1067→1248（+181）、
  findings 4361→5138（+777）、TQ 63→60；它不是无结构回归的证据。
  日志 `/tmp/session-stream-p1-main-rustqual-0246.log`。domain／sessions
  doctest 命令通过（各 0 个测试）；活动四文档的 28 个本地链接均存在。

### 2026-11-18 03:04：P1 回执恢复与 custody 失败用例准备

- 回执 fence 原执行批次在 900 秒超时；隔离 diff 和两个新增文件已检查点保存，
  尚未合入。主 session 检查的新 source-fence 测试为 5 通过、1 失败。失败的
  same-source 正向用例使用了与 runtime 不一致的虚构 native ID；下一次同步
  确实轮换 source，不能据此放宽生产 fence。恢复批次按真实 native/file 基线
  修正，并补严格 ABA、独立 settings context、release 清理验证；仍未验收。
- B5 继续开放。已派发独立 test-only 批次，通过生产 reducer 分别验证超过
  128 个 switched previews、单正文超过 8 MiB 时的 sole-body 丢失，并保留
  小规模及同 producer resume 正向控制。不合入预期失败测试，不删除上限，
  不以无限保留冒充有界 custody。背压／恢复证明仍由主 session 设计。
- B2 门禁措辞已修正：无 transport seq／offset 的同文 delta 不能被猜作重复；
  当前纯 reducer 保留其原始追加顺序，不是重复投递幂等证明。
- 本轮主线（尚无隔离 receipt fence）wrapped client 全包 434／434 通过，4 个
  ignored；日志 `/tmp/session-stream-p1-main-client-0300.log`。此前偶发 terminal
  stall 不据此宣布修复。ui-message 全包 196／197 通过，仍有已记录的
  `view::tests::modern_document_parts_cover_reading_hierarchy_without_copy_claims`
  无 reactive runtime 失败；日志 `/tmp/session-stream-p1-main-ui-message-0300.log`。
  service doctest 命令通过（0 个）；这不是完整 workspace 门禁转绿的证明。
- 继续统一消息流，不恢复独立 JumpLatest 调试，不进入 StreamDelta 或 Sessions
  列表工作；首条 User 消失及尾消息重复仍保留为未关闭的统一流回归要求。

### 2026-11-18 03:22：P1 history receipt fence 合入，B5 admission 分批

- receipt fence 原执行 900 秒、恢复批次 720 秒均超时；未把未结束的全包命令
  记作通过。主 session 保存 diff，逐项检查 20 个 tracked 文件和 2 个新增文件，
  复跑隔离 service 550／550、sessions 169／169，通过后才合入主工作树。
  旧测试仅将直接 ReadHistory 发送机械迁移到实际 worker admission，未弱化断言。
- 主线 `cargo ck/ckt -p octarium-service` 及 service 全包 550／550 再次通过：
  `/tmp/session-stream-p1-fence-main-ck.log`、
  `/tmp/session-stream-p1-fence-main-ckt.log`、
  `/tmp/session-stream-p1-fence-main-tests.log`。隔离 sessions 验证日志为
  `/tmp/session-stream-p1-fence-parent-sessions.log`。
- accepted request 和 deferred command 都保留原始 RuntimeLease、RetainedOwner、
  HistorySource；只有实际接受的 request 才登记。完成时先移除并验证 exact scope，
  再允许任何 recovery／cache／body／cursor／settings／bootstrap 副作用。
  缺 scope、generation／file／native ABA 或关闭后旧回执均 fail closed；
  不自动重发，不把旧 settings context 错当成 source 变化，也不轮换读权限。
- B5 的 test-only 批次在 360 秒超时，主 session 保存 diff 并亲自复跑：4 个
  测试中 2 个正向通过、2 个精确复现 sole-body 丢失。超过 128 个 suspended
  previews 时 `count-000` 消失；超过 8 MiB 时 `bytes-first` 消失，原正文不在
  current／suspended／timeline 的任何一个实际载荷中。日志
  `/tmp/session-stream-p1-budget-parent-tests.log`；预期失败测试未合入主线。
- 下一批由主 session 固定 opt-in domain admission：拒绝时返还原始事件，
  current＋suspended 的 count／payload-byte 预算原子校验；拒绝不能改变旧正文、
  phase 或本地 observation sequence。Flash Max 仅执行该接口与测试，尚未验收。
  旧 `apply` 兼容路径暂不改，不能据此关闭 B5 或声称生产已有背压。
- runtime 接口目前只有整批 `poll() -> Vec<AgentEnvelope>`；Pi 队列是 256 个
  event 的 count bound，不是字节 bound；sessions 的单次 64 个 move quota
  也不是整批或内存上限。暂停 poll 还会阻塞同一队列后面的历史回执，不能把
  停止接收、无界旁路队列或丢弃未提交正文当作解决方案。入口、控制回执进展及
  提交后 custody 交接仍须单独证明。继续 P1，不进入 StreamDelta。

### 2026-11-18 03:33：P1 opt-in 原子 preview admission 合入

- Flash Max 按主 session 冻结方案完成 5 个 domain 路径；主 session 审核全部生产
  diff、143 行 admission 及 8 个新测试后，以 baseline 文件逐字节校验再合入。
  不暂存、不提交，也不覆盖主工作树的其他修改。
- `ConversationState::try_apply` 对 MessageStart／MessageUpdate 在仅含 previews
  的 scratch state 上预检；count 统计 current＋suspended，payload 统计 sparse
  block 的 UTF-8／image／tool／unknown 字节。预算相等可接纳，超限返回原始事件，
  旧正文、phase、cursor 与 observation sequence 不变；整个 Batch 同进退。
  非增长事件沿 no-eviction 路径处理，MessageEnd 可以释放 preview，但不因此成为
  canonical commit。旧 `apply` 的 128 suspended／8 MiB 淘汰行为刻意保持兼容。
- 主线 `cargo ck/ckt -p octarium-domain`、domain 135／135、Pi 录制回放 56／56
  通过，日志 `/tmp/session-stream-p1-admission-main-ck.log`、
  `/tmp/session-stream-p1-admission-main-ckt.log`、
  `/tmp/session-stream-p1-admission-main-tests.log`、
  `/tmp/session-stream-p1-admission-main-pi.log`。合入后 workspace all-target check
  及 service 全包 550／550 也通过，日志
  `/tmp/session-stream-p1-admission-main-workspace-check.log`、
  `/tmp/session-stream-p1-admission-main-service.log`；活动计划 28 个本地链接均有效。
- 下一批资源层方案已由主 session 固定并派发 Flash Max：复用只读预检，在任何
  版本、first-message、tool clock 或正文副作用之前判断；拒绝交还原始 envelope。
  资源层固定默认预算，使接纳后的总量支配旧 suspended-only 上限；不迁移生产
  worker，不新增队列、计时重试或 StreamDelta。尚未收到结果，不能记作已合入。
- 本批只提供 opt-in domain 接口，不关闭 B5：生产调用仍走旧路；scratch 可能在
  拒绝前分配内存；metric 不计 raw／timeline／RSS；runtime 整批拉取、执行侧
  待接纳事件所有权及控制回执进展仍待设计和接线。统一消息流继续，独立 JumpLatest
  排查仍停止，首条 User／重复尾消息保留未关闭回归。

### 2026-11-18 04:16：资源 admission 与 Pi raw 有界拉取合入

- 资源层原执行批次 900 秒超时，主 session 保存部分 diff 后，只派发一次有界恢复：
  补齐原计划规定的 sparse slot 测试、两份 README 和 scoped 验证，不另定设计。
  主 session 审核完整 8 路径 diff，以 baseline 文件逐字节校验后合入主工作树。
- `check_preview_admission` 与 `try_apply` 共用只读预检；
  `try_route_runtime_event` 在任何 summary／first-message／clock／revision 或正文
  副作用前，使用固定默认总量预算。拒绝返回原始 envelope；无效 scope 仍走既有
  Rejected 语义，非增长控制事件不因 preview 压力被拒绝。这里不新增后端持有队列。
- 128 个 actual Start＋slot-3 TextEnd 的正文、完整 block_sequences 和 observation
  sequence，在拒绝第 129 个、匹配 End、重试后仍精确；另有 8 MiB UTF-8＋1、
  Batch 原子性、超大首条 User 不改 cache／summary、stale／foreign／close、
  Response／Exit 以及无序号 `abb` 不去重回归。旧断言保留。
- Pi 另批按主 session 固定 raw 接收算法新增 `poll_bounded(max_events)`。
  过期／拒绝记录同样消耗 examined 额度；零额度不取队列、不 correlate、不 reap。
  剩余 deferred／receiver 记录和 completion 后缀仍由原容器持有。
  quota 用完不能冒充 receive-empty，不提前 retire 尚有未读记录的 live generation，
  不提前建立 QueueCustody 排空证明。旧 `poll` 继续完整语义。
- 主线检查：`cargo ck/ckt -p octarium-domain -p octarium-sessions` 和 Pi scoped
  check／test check 通过；domain 137／137、sessions 176／176、Pi lib 232／232、
  Pi domain_projection 56／56、service 550／550 通过。日志：
  `/tmp/session-stream-p1-resource-main-ck.log`、
  `/tmp/session-stream-p1-resource-main-ckt.log`、
  `/tmp/session-stream-p1-resource-main-tests.log`、
  `/tmp/session-stream-p1-raw-poll-main-ck.log`、
  `/tmp/session-stream-p1-raw-poll-main-ckt.log`、
  `/tmp/session-stream-p1-raw-poll-main-tests.log`、
  `/tmp/session-stream-p1-raw-poll-main-domain-projection.log`、
  `/tmp/session-stream-p1-resource-main-service.log`。
  domain／sessions／Pi doctest 各 0 项通过，workspace all-target check 通过，日志
  `/tmp/session-stream-p1-batch-doc-tests.log`、
  `/tmp/session-stream-p1-main-check-0400.log`。不暂存、不提交。
- 主 session 已固定并派发下一中立端口批次：可选 BoundedPoll 以 source-record
  为单位，公布 conservative max fanout（Pi 2），整体交付工具事件对，不截断输出
  或新建 remainder queue；复用既有 normalization／correlation。尚未验收，不能记作
  已合入。partial-empty 不等于 legacy drain-empty；unsupported 不得无界 fallback。
- 生产实际经过 DirectoryHost、BoxedRuntimeAdapter 及可选 ReservedRuntime，叶子
  端口不会自动穿透这些 wrapper。后续必须明确 forwarding、多 agent 全局额度和
  可用性，不得给每个 child 重复发放同一总额度或丢失 reservation cleanup。
- **B5 仍开放。** 生产 worker 未迁移，旧路径仍可能淘汰 sole body；resource API
  只是可安全拒绝的 seam。执行侧拒绝 envelope 的有限 count／byte owner、受阻正文
  后面的控制回执进展、canonical 交接后释放以及超大单事件结果尚未接线。
  preview metric 也不覆盖 raw／timeline／RSS，scratch 在拒绝前可能分配。
  不进入 StreamDelta；首条 User 与重复尾消息仍是统一流未关闭回归，独立按钮排查停止。

### 2026-11-18 04:26：中立 bounded port 验收，包装层执行中

- 主 session 审核中立端口 7 路径与全部新测试，逐字节校验 baseline
  `d7ea3268a533434f25a6f878e25dd9ea4ceb074a` 后合入。`BoundedPoll` 保持可选，
  unsupported 为 None；Pi source-record 配额与 conservative fanout 2 不等于
  字节或 RSS 上限。工具归一化对整体交付，不增加 remainder 或截断。
- 普通与有界 Pi poll 共用原有 normalization／correlation；零额度在 reap、receipt
  或 custody 改动前返回。stale-only partial-empty 不证明 queue-empty，调用方要
  不依赖新 wake 地继续拉取。主 session 补充 port exclusive borrow 内可用性／fanout
  稳定的契约；生命周期操作后重新取得端口，不能缓存多 agent 旧 multiplier。
- 主线 `cargo ck/ckt -p octarium-agent-protocol -p octarium-pi`、agent-protocol
  22／22、Pi lib 239／239、domain_projection 56／56 均通过。日志：
  `/tmp/session-stream-p1-neutral-main-ck.log`、
  `/tmp/session-stream-p1-neutral-main-ckt.log`、
  `/tmp/session-stream-p1-neutral-main-tests.log`、
  `/tmp/session-stream-p1-neutral-main-replay.log`、
  `/tmp/session-stream-p1-bounded-stability-ck.log`。
- 下一批主 session 冻结 DirectoryHost 的全局预分配额度与轮转算法、全 child 能力
  检查，以及 Boxed／Reserved 的转发和零额度无副作用规则。两个 Flash Max 执行者
  使用独立 worktree；包装层尚未验收，不记作已合入。首次派发因非法 context 参数
  在启动前被拒绝，确认两 worktree 干净后去掉参数，仅重试一次。
- 生产 RuntimeService／worker 尚未切换，B5 仍开放；本批没有控制回执专用通道、
  refused envelope 有限字节 owner、canonical 释放、超大单事件处置或 durable custody。
  不进入 StreamDelta，不恢复 session-list 或独立 JumpLatest 调试。


### 2026-11-18 04:58：bounded 包装层合入，显式排空结果执行中

- 主 session 审核 Directory／Host 两个独立 Flash Max 执行者的完整报告与测试，
  校验 baseline 后合入 11 路径。Directory 在任何 child drain 前检查全部能力，
  使用全局 source-record 配额预分配并轮转；不按返回数组长度返还配额。Boxed
  直接转发借用的端口；Reserved 的零额度不查询状态或释放 claim，正额度保留原有
  reservation cleanup。没有迁移 RuntimeService 或生产 worker。
- 主线 scoped check／test check、host test-support 与 workspace all-target check
  通过，新增 Directory 7 项、Host 6 项定向回归通过。agents＋host 全包共 134 项，
  131 通过、3 失败；串行重放 3 项时 1 通过、2 仍失败。具体为：
  - `registered_non_pi_opaque_owner_flow_preserves_conflicts_and_releases_after_stop`
    在 `crates/host/src/backend_host/owner/tests/neutral.rs:502:49` 报
    `PartialTeardown: local backend worker did not stop within the deadline`；
  - `public_host_settled_five_seconds_schedules_then_exactly_drains_without_losing_history`
    在 `crates/host/src/backend_host/tests/idle.rs:417:18` 报
    `a real quiet AgentSettled must schedule a stop after five seconds: Timeout`；
  - `unselected_registration_and_scoped_retirement_preserve_shared_authority_and_other_scope`
    全包遇到 registry ownership contention，串行重放通过。
  执行者在其原始 baseline 另行重放前两项仍失败，但报告未给出独立日志文件名；
  此处只记录证据边界，不把它们写成已修复或全包通过。
- 日志 `/tmp/session-stream-p1-wrappers-main-tests.log`、
  `/tmp/session-stream-p1-wrappers-main-host-replay.log`、
  `/tmp/session-stream-p1-wrappers-main-workspace-check.log`、
  `/tmp/session-stream-p1-wrappers-main-test-support.log`。
  本轮拥有的 large-error／clone／bool-assert／format 问题已修复；domain 与
  sessions scoped clippy 通过。workspace fmt 仍有 18 处非本批改动；全局 clippy
  仍受 Pi stdio 旧 redundant-field 报错阻塞；architecture 仍因已取消挂载的
  conversations 文件引用缺失 x 图标失败，不恢复列表或改动无关文件绕过。
- 主 session 在接 sessions 调度器前发现接口缺口：bounded 空数组可能仅消耗
  stale 记录，不能建立 idle／retirement／consumer custody 的排空证明。
  冻结新增 `BoundedPollBatch` 与 conservative `poll_with_status` 的方案，默认
  drained=false；Pi 必须实际收到 empty、无 completion 后缀、末尾 reap 未新回收
  generation，Directory 必须本轮所有 child 都明确证明，才返回 drained=true。
  Flash 只负责执行，尚未验收；旧 poll API 与生产路径不改。
- **B5 仍开放。** 本批不提供字节／RSS 上限、拒绝事件的有限 owner、受阻正文后
  控制回执的独立进展、canonical 释放或 durable custody。显式排空结果不能取代
  QueueCustody 的物理 join＋consumer drain 证明。不进入 StreamDelta，不恢复
  session-list 或独立 JumpLatest 调试；首条 User／重复尾消息保留统一流回归要求。

### 2026-11-18 05:22：显式耗尽证明合入，有界调度模式执行中

- 主 session 审核 Flash 的 16 路径实现及测试，按 snapshot 校验后合入
  `BoundedPollBatch`。默认 `poll_with_status` 保守返回 drained=false；Pi 只有实际
  观察到源队列为空、无 completion 后缀且末尾 reap 未新回收 generation 时才证明
  本轮耗尽。Directory 必须本轮给所有 child 正额度且全部明确证明；Boxed／Reserved
  保留端口转发和零额度规则。quota 或 partial-empty 都不能建立证明。
- 主线 agent-protocol 23／23、Pi 243／243、agents 21／21（合计 287）、host bounded
  8／8 通过。日志 `/tmp/session-stream-p1-poll-proof-main-tests.log`、
  `/tmp/session-stream-p1-poll-proof-main-host-tests.log`、
  `/tmp/session-stream-p1-poll-proof-main-ck.log`、
  `/tmp/session-stream-p1-poll-proof-main-ckt.log`。此处 drained 不等于 producer join、
  consumer QueueCustody、canonical commit 或永久静默；既有物理释放证明仍保留。
- 最新 service 全包 553／553、sessions test-support check 通过，日志
  `/tmp/session-stream-p1-proof-service-tests.log`、
  `/tmp/session-stream-p1-proof-sessions-support.log`。最新 workspace all-target check
  失败于 `apps/octarium-client/src/ipc/backend/queries/tests.rs:39` 的 pattern 未列
  `anchor`（E0027）和同文件 `:53` 的 initializer 缺 `anchor`（E0063），日志
  `/tmp/session-stream-p1-proof-workspace-check.log`。工作树存在其他并行改动，本批
  未改这些测试或据此宣称全局通过。此前 ACP 退出批次历史测试单独重放通过，不能
  代替整轮 workspace 门禁。
- 下一批已冻结为 sessions 的默认关闭 `enable_bounded_poll`：单一 poll owner、
  原始 batch 保留、typed unsupported／multiplier／poison／overproduction failure、
  partial 无新 wake 续拉、明确耗尽后静默、消费后维护轮次、生命周期与 custody
  门禁。拒绝不支持端口时不得回退无界 poll；越额适配器保留完整原 batch 并阻断
  后续拉取，不把违反契约的返回值写作硬内存保证。Flash 在独立 worktree 执行，
  尚未验收或合入；生产 RuntimeService／worker 不切换。
- **B5 仍开放**：拒绝的资源事件 owner、有限字节、正文阻塞后的控制回执进展、
  精确 canonical 释放和 durable custody 均未由这一批解决。不进入 StreamDelta，
  不恢复列表或独立 JumpLatest 调试。

### 2026-11-18 05:29：有界调度执行期间的主线门禁

- 默认关闭的 sessions 调度实现仍在独立 worktree 执行，未合入。主 session 补充
  retirement 约束：bounded unresolved/ready 属于 cleanup 需求；静默后进入退休时
  必须允许必要的最后一次拉取，不能由 legacy cleanup 判定阻塞自身耗尽证明。
  failure 仍 fail-closed，不因此清除或回退无界路径。
- 主线 domain＋sessions 313／313 通过，sessions lib clippy 通过；最新 workspace
  all-target check 通过。此前客户端测试 `anchor` 编译失败已在工作树后续状态中
  消失，本批没有修改该文件。日志
  `/tmp/session-stream-p1-pre-scheduler-core-tests.log`、
  `/tmp/session-stream-p1-pre-scheduler-lint.log`、
  `/tmp/session-stream-p1-pre-scheduler-workspace-check.log`。
- 根 README 的 wrapped workspace tests 本轮越过 ACP 与 client：ACP lib 40 通过，
  backend_registration 13 通过／1 ignored，client lib 442 通过／4 ignored；最终
  architecture 30 通过、1 失败，仍是已取消挂载 conversations 文件引用缺失 x
  图标。日志 `/tmp/session-stream-p1-pre-scheduler-workspace-tests.log`。不改列表文件
  绕过检查，也不把此前某次 ACP 失败孤立重放通过升级成整轮通过。
- workspace fmt 仍有 19 处非本批改动；clippy 仍失败于 Pi stdio 的两处旧
  redundant field names，日志 `/tmp/session-stream-p1-pre-scheduler-fmt.log`、
  `/tmp/session-stream-p1-pre-scheduler-workspace-clippy.log`。rustqual 命令 exit 0，
  但 violations 1067→1260（+193）、findings 4361→5174（+813）、IOSP
  84.5%→85.4%、TQ 63→60、quality 41.5%→44.8%；日志
  `/tmp/session-stream-p1-pre-scheduler-rustqual.log`，未刷新 baseline。
- 活动计划 28 个本地链接有效；diff check 通过、主 index 未暂存。其他会话更新
  了 HEAD／工作树，后续合入仍需逐路径与执行 snapshot 比较，不能直接覆盖。
- 本轮另以 no-fail-fast 跑完整 host：118 项中 116 通过、2 失败，仍为
  `registered_non_pi_opaque_owner_flow_preserves_conflicts_and_releases_after_stop`
  的 `PartialTeardown` 与
  `public_host_settled_five_seconds_schedules_then_exactly_drains_without_losing_history`
  的五秒 stop `Timeout`。日志
  `/tmp/session-stream-p1-proof-host-full-no-fail-fast.log`。ui-message 完整 197 项中
  196 通过、1 失败，仍为 `modern_document_parts_cover_reading_hierarchy_without_copy_claims`
  的 `no reactive runtime: signals are used on the engine thread, while components run`，
  日志 `/tmp/session-stream-p1-proof-message-full.log`。sessions doctest 0 项通过。
  上述失败均未通过删除测试或改弱断言处理。


### 2026-11-18 06:04：默认关闭的有界调度已验收合入

- 原执行与单次恢复分别在 1200000／720000 ms 超时；主 session 保留两轮
  checkpoint，不再重派该线。复核 13 路径实现、所有新增回归，逐路径确认与
  snapshot 一致后合入。修正了两处 owner 问题：bounded 显式 request 不得绕过
  已完成 producer 所欠的维护轮次；开始请求时转移 unresolved owner，完成时
  合并而非覆盖其间到达的 extension／retirement readiness。
- 默认行为仍是 legacy；没有生产 caller 调用 enable_bounded_poll。启用后的
  Unsupported／InvalidMultiplier／RuntimePoisoned／Overproduced 均有 typed
  failure，越额时保留完整原始 envelope batch，不截断或接受其 drained verdict。
  部分结果不需要新 wake 即可续拉；明确耗尽后保持静默；实际 lifecycle ack 在
  data failure 下仍可应用。idle／retirement／consumer drain 保留维护和失败门禁。
- 主 session 在隔离工作区重新跑 ck／ckt 与 sessions 192／192 通过，日志
  `/tmp/session-stream-p1-scheduler-parent-final-ck.log`、
  `/tmp/session-stream-p1-scheduler-parent-final-ckt.log`、
  `/tmp/session-stream-p1-scheduler-parent-final-tests.log`。合入 checkpoint：
  `/tmp/session-window-checkpoints/p1-bounded-scheduler-reviewed.patch`。
- 主线最初 193／194，失败在新增 resource history 测试的
  `prepare_workspace_switch` 返回 `StalePreparation`。该文件不在执行 snapshot
  中，直接构造 SessionResource，未经过 RuntimeService；attach＋MessageEnd
  仍为 Starting，不满足 prepare 前提。主工作树后续将 fixture 改为实际 AgentStart
  后再 prepare，本批未改该文件或弱化断言。重新运行主线 sessions 194／194 通过，
  日志 `/tmp/session-stream-p1-scheduler-main-tests-current.log`；先前失败保留在
  `/tmp/session-stream-p1-scheduler-main-tests-full.log`。
- 主线 sessions ck／ckt／test-support／lib clippy、service＋host check 与
  workspace all-target check 均通过，日志分别为
  `/tmp/session-stream-p1-scheduler-main-ck.log`、
  `/tmp/session-stream-p1-scheduler-main-ckt.log`、
  `/tmp/session-stream-p1-scheduler-main-support.log`、
  `/tmp/session-stream-p1-scheduler-main-clippy.log`、
  `/tmp/session-stream-p1-scheduler-main-consumers.log`、
  `/tmp/session-stream-p1-scheduler-main-workspace.log`。
- **不关闭 B5**：以上只有 count-based 拉取与 ownership 证明，没有生产拒绝事件
  holder、byte／RSS 上限、受阻 FIFO 后的控制回执进展、精确 canonical payload
  释放或 durable custody。部分 canonical 隐藏较新 sparse preview 的定向 RED
  已成立，另一条 Flash 只按主 session 冻结方案执行修复，尚未验收。
  继续统一消息流；不进入 StreamDelta／列表／独立 JumpLatest 调试。


### 2026-11-18 06:16：canonical 部分覆盖回归与显示修复

- 先经实际 ConversationState → TranscriptRead → Presentation 的 RED 证明：
  只有 prefix 的 canonical 与较新的 sparse thinking 共存时，先前按 producer
  全份抑制会让 thinking 消失，`Full suspended=false` 行为 left 0／right 1。
  修复方案由主 session 冻结，Flash 在隔离 worktree 执行；主 session 复核全部
  5 路径及新回归、逐路径核对 snapshot 后合入。
- 唯一 producer／role／tool／observation 对应之后，再比较 typed payload；完整
  ordered vector 相等才抑制整份 preview，否则 Assistant 只跳过相同 sparse
  slot 上精确相等的 block。未覆盖／较新 block 保留；ToolResult／BashExecution
  作为 aggregate 保留，除非整份相等。多个 correspondence 不隐藏任意一份。
  仍显示的同 key preview 不能把其 DisplayKey 让给 canonical。匿名处理、key
  字节、current_handled、原始正文、raw、custody、sequence 均未改。
- 新增 9 项包含 Full／Incremental × current／suspended 的四项独立回归、相等
  body、同 slot 不同 Text／Thinking、tool aggregate、重复 producer 对应不同
  canonical IDs。移除 key 保护的敏感性重放曾使 DisplayKey 相等断言失败，恢复
  后通过。不是通过制造 text-derived ID 或删除断言规避。
- 主线 ck 通过；首次 ckt 被并行工作中短暂缺少 window/tests 文件阻断
  (`error[E0583]: file not found for module tests`)，本批未补写其文件，稍后重跑
  通过。当前 ui-message 214 项中 213 通过，唯一失败仍是
  `view::tests::modern_document_parts_cover_reading_hierarchy_without_copy_claims`，
  nsh-core reactive.rs:164:9 `no reactive runtime: signals are used on the engine thread, while components run`。
  日志 `/tmp/session-stream-p1-canonical-main-ckt-current.log`、
  `/tmp/session-stream-p1-canonical-main-tests-current.log`。
- 主线 lib clippy、client history 27／27、Pi domain_projection 56／56 通过：
  `/tmp/session-stream-p1-canonical-main-clippy.log`、
  `/tmp/session-stream-p1-canonical-main-client-history.log`、
  `/tmp/session-stream-p1-canonical-main-pi.log`。checkpoint：
  `/tmp/session-window-checkpoints/p1-canonical-payload-reviewed.patch`。
- 调度合入后的 service 全包另一次 552／553，诊断计数测试
  `diagnosis_snapshots_are_per_owner_coalesced_and_expired_changes_are_not_replayed`
  instrumentation_tests.rs:775:5 left 1／right 2；单独重放通过。保留
  `/tmp/session-stream-p1-scheduler-main-service-tests.log` 与
  `/tmp/session-stream-p1-scheduler-main-diagnosis-replay.log`，未将重放写成全包通过。
- 下一执行批次仅新增队列持有者的 borrowed admission seam：预检失败或 panic
  不移出 FIFO front，不复制到另一队列；实际 RuntimeService＋SessionResource
  验证原 envelope、拒绝／重试和独立 lifecycle ack。尚未验收或启用生产；
  不能因此声称 byte／RSS 有界、受阻 FIFO 后控制回执可进展或 B5 已关闭。

### 2026-11-18 06:30：session message 所有权收敛

- 客户端窗口状态机迁入 `crates/ui-message/src/window.rs`：`MessageWindow`
  持有 entries／custody／pins／observed proofs／reader continuity／viewport 与
  older-page 合并；`apps/octarium-client/src/nsh/runtime/history.rs` 的
  `SessionMessageManager` 降到约 600 行，只保留 transport page 获取、
  `HistoryStatus`、日志、`Transcripts` 投影缓存和 navigation。删除已无调用者的
  `ipc/backend/history/budget.rs`。新增 11 个 crate 级 window 回归；client
  history 27／27 通过。
- 资源侧判定回到 `octarium-sessions`：
  `SessionResource::ended_message_history_obligation` 取代 service catchup 中的
  close/crash/workspace/timeline 检查；
  `SessionResource::read_scope_is_current` 取代 service history source 中的
  generation/close/crash/workspace/owner/source 直接读取。service 仍保留
  runtime lease、retirement 与 extension lifecycle 权威。
- wire 只编码、不选窗口：`SessionSnapshot::windowed(timeline_limit)` 移入
  `octarium-api`，负责连续 suffix、CompletionHandoff 重定位、活动引用裁剪和
  `ReadingWindow`；daemon 在 subscription patch 明确持有
  `OBSERVER_TIMELINE_ITEMS = 300`。`EntryMeta::without_raw` 让 api 不必依赖
  serde_json。
- 验证：`cargo ck` workspace 通过；sessions 194、service backend::history 9、
  domain 137、api 26、wire session::window 7、daemon 87、ui-message window 11、
  client history 27 通过。`octarium-ui-message` 全包仍有既有
  `view::tests::modern_document_parts_cover_reading_hierarchy_without_copy_claims`
  reactive-runtime panic；client 全包另有既有 daemon_profiles 测试失败，均与
  本批文件无关。未暂存、未提交。
- 未关闭：production worker 仍未接 `try_route_runtime_event`；拒绝事件持有和
  控制回执进展未设计。ui-sessions 的历史分页 read model 仍未挂载，client／
  service page-cache 预算保持各自语义，`TranscriptRevision` 仍在 sessions。

### 2026-11-18 07:15：三项边界收敛执行

- production worker 接入 `try_route_runtime_event`：每个 session 一个有界
  preview lane，按流身份保序持有被拒绝的 growth；普通控制回执直接路由，
  `MessageEnd`／`AgentEnd`／`AgentSettled`／`TurnEnd` 作为屏障把 lane 转为
  forced 后走 legacy 路由；lane 超过 4096 事件或 8 MiB 时同样转 forced，
  不丢弃 envelope。新增 `preview_lane` 集成测试：第 129 个 preview 被持有，
  另一条流的 End 释放后该 preview 进入 conversation。
- client／service 共享 `octarium_api::HISTORY_RETENTION`（32 sessions、
  4 concurrent reads、120s）。client 仍保留 encoded-page 预算，service 仍保留
  reader cursor 预算；只统一可共享的会话数／并发／TTL。
- ui-sessions 新增 `controller/history.rs`：`HistoryPager` 持有每 session 的
  opaque `next_older`、bounded saved-history prefix 和 in-flight query；
  `SessionMailbox::load_older` 是 UI 入口；`SessionInboxInit` 让 worker 半部在
  工作线程物化，避免把 projection `Rc` 跨线程。分页结果由
  `Transcripts::project_message_window` 与 live snapshot 连接。新增 5 个
  history 测试，ui-sessions 137／137 通过。
- 验证：`cargo ck` workspace 通过；service preview lane 1／1、api retention
  1／1、ui-sessions 137／137、client history＋projection 34／34。client 全包
  仍有需要脚本的既有 daemon 集成失败，与本批无关。
- 未关闭：NSH conversation 仍从 client `SessionMessageManager` 取
  transcript；ui-sessions paging 已挂载 controller API，但尚未切换 NSH 的
  saved-history 渲染源。

### 2026-11-18 07:40：NSH 切换 saved-history 渲染源

- `merge_sessions` 不再从 `SessionMessageManager` 取 transcript；新行先发布空
  transcript，随后由 `SessionInbox::project` 用 ui-sessions `HistoryPager`
  的 bounded prefix 与 live snapshot 投影，写回 `SessionRow.transcript` 和
  `reading_namespace`。
- `ViewState::request_history` 改为直接调用
  `SessionMailbox::load_older(request, key)`；client 的
  `PaneIntent::History`、`Connection::history` 和 `SessionMessageManager::request`
  路径删除，client 侧不再主动请求历史页。
- `project_history` 只保留 navigation/join 元数据；分页 status（pages、
  has_older、loading、error）与 verified `HistoryJoin` 来自
  `SessionInbox::history_paging/history_join`，并透传 locale 到 ui-sessions
  的 projector。
- ui-sessions `HistoryPager` 校验 page view：来源 view 变化时清空 prefix 并
  要求重新加载 tail，避免把重写后的分支拼到旧前缀。
- 验证：`cargo ck` workspace 通过；`cargo ckt -p octarium-client
  -p octarium-ui-sessions` 通过；ui-sessions 141／141、client
  history＋projection 34／34。
- 未关闭：NSH 的历史消息导航仍使用 `SessionMessageManager` 的 live window
  锚点；client `HistoryReads` 已无生产请求入口，但 backend 仍在重订阅时
  reset，尚未删除。完整 NSH 端到端 dart／滚动验收仍需脚本环境。

### 2026-11-18 07:45：消息导航迁入 ui-sessions

- `octarium_ui_message::navigation` 提供 `Navigation`/`NavigationIntent`/
  `NavigationView`/`ViewportAnchor`，client 只重导出。
- `HistoryPager` 保存每行的行快照与 navigation 状态，按 namespace 与
  sequence 校验 viewport/Follow/JumpLatest；JumpLatest 释放前缀，下一次
  尾页请求重新打开。
- `SessionMailbox::navigate_messages` 进入 worker；删除 client
  `PaneIntent::Navigation`、`Connection::navigate_messages` 和
  `SessionMessageManager`（含其 27 个旧测试）。`runtime/history.rs` 现在只
  发布 pager 的 status/join/navigation。
- 验证：ui-sessions 142／142（含 navigation fence 测试）、client
  `nsh::` 285／291（6 个脚本依赖失败）、`cargo ck`/`ckt` 通过。
- client `HistoryReads` 页缓存与 `Backend::history` 一并删除；`ipc/backend/history.rs` 只保留 `HistoryDemand`/`HistoryLoad`/`HistoryStatus` 三个展示类型。

回归修复：`HistoryPager` 曾把每次 Viewport/Follow 的 UI sequence 写进
`NavigationView.latest_revision`，而 NSH 把该字段当作 JumpLatest epoch；
于是任何向上滚动上报都会触发 `scroll_to_end`。现在 pager 用内部
`navigation_sequence` 做递增/过期校验，`latest_revision` 只在 JumpLatest
时更新，并加了 viewport 不推进 JumpLatest epoch 的断言。

历史页锚定：older page 请求现在无论当前是否已在 0 offset 都记录首可见行与
intra-row offset；请求发出前同时发布 `Navigation::Follow(false)`，避免页面
到达时旧的 follow=true 触发 `scroll_to_end`。页到达后由 cache revision
effect 按记录的行恢复位置，导航 effect 在 edge anchor 未完成时让出恢复权。

快速滚动补强：页面请求不再因 wheel 的 navigation generation 变化而取消，
所以连续滚动仍会抓到 earliest un-restored anchor；EdgeAnchor 增加 request
id，只有最初 anchor 的持有者能清除它。JumpLatest 后到 replacement
namespace 投影完成前，Follow 作为 lane 级模式不再被 row namespace 拦截；
`PagedSession.jump_pending` 仅拒绝 Viewport，project 时清 anchor、保留
following。硬顶恢复只在 anchor 与当前 offset 都为 0 时安装 index pin，非零
offset 交给列表原生 splice 补偿。验证：ui-sessions 142／142、client
conversation 9／9（projection 合计 16／16）、`cargo ck`/`ckt` 通过。

### 2026-11-18 08:26：恢复窗口管理，执行分级日志方案

- 用户目前暂未再复现重复后缀，要求回到窗口管理，并在 UI crate 与 daemon crate
  确定关键日志的方法、位置和 DEBUG／INFO／WARN／ERROR 分级。重复与首条消息
  丢失保留为回归要求，不宣称修复，也不再单独展开原生诊断或重启应用。
- 主 session 已冻结 [日志方案](logging.md)：UI 在当前 `HistoryPager` 的分页、
  结构投影与导航边界显式注入 Logger；daemon 在初始订阅快照、已提交的更新投递
  与单次重同步边界发出静态 schema 事件。只记录有限标签、计数、版本和 run-local
  HMAC 引用，不记录正文、路径、凭据、游标、条目 ID、协议 payload 或原始错误。
- INFO 表示 lane／订阅建立与 JumpLatest 等重要转换；DEBUG 观察正常请求、安装、
  结构投影、模式切换和有采样的成功投递；WARN 表示可恢复页面失败或需要 resync；
  ERROR 仅对应恢复 barrier 本身失败。取消不计 ERROR，短暂 Busy 不逐次刷 WARN。
- 两条 Flash Max 执行任务已从隔离基线
  `e630e1960bd1eacecc92cdc4998194fc2c53ff1e` 启动，主 session 审阅、验收与合入；
  当前尚未合入日志代码。首次派发仅参数校验失败、没有启动子任务，修正后才启动。
- 当前未修改日志代码的主工作树基线：workspace all-target check 通过；
  ui-sessions 142／142、daemon 87／87 通过。daemon 是 binary package，
  `--lib` 没有目标，不算测试证据，已改为包级 nextest。workspace fmt 仍有 17 处
  既有格式差异，其中 subscription.rs 将被此次工作触及；不批量格式化其他文件。
- client 包装器基线运行 394 项：393 通过，terminal navigation stalled 一项失败；
  该项单独重跑通过，不据此宣称消除了间歇性失败。架构依赖测试实际执行一项，
  仍因既存 ui-message → octarium-wire 未审查生产依赖失败；此前带 --exact 的
  裸函数名筛选执行零项，不算证据。以上均在日志代码合入前观察。
- 随后的完整 workspace 包装测试中 client 394 项全部通过、3 项忽略，随后架构
  测试 30 通过、1 项仍因上述依赖边失败。workspace clippy 仍被 Pi supervisor
  stdio.rs:296／410 的 redundant field names 阻断。rustqual 退出 0，但相对
  既有基线 violations 1067→1256、findings 4361→5190，不能视作质量门禁全绿。
- 本批不改变窗口策略、历史权限、revision／namespace 判定、writer commit、
  resync 或关闭语义；不启动 StreamDelta，不恢复会话列表工作，P1／B5 仍未关闭。

### 2026-11-18 09:18：窗口与订阅分级日志合入、主线验收

- 主 session 设计并审阅两路 Flash Max 的实现；首次执行 workflow 超时后先保存
  两路补丁与新增文件，再各执行一次限界修正。修正仅涉及新增测试 fixture、
  编码后 sessions 计数、文档和本批局部 lint，不放宽原有业务断言。随后逐文件核对
  `e630e1960bd1eacecc92cdc4998194fc2c53ff1e` 基线，合入 UI 9 个路径、daemon
  6 个路径；没有覆盖并行改动、提交、stage、重启进程或调用真实 provider。
- UI 在 HistoryPager 注入可选 Logger，新增 9 个静态事件，覆盖 lane、分页、结构
  投影、降级拼接、JumpLatest 与 Follow。daemon 新增 7 个静态事件，覆盖 snapshot、
  commit 后采样投递和单次 resync。INFO／DEBUG／WARN／ERROR 边界遵守
  [日志方案](logging.md)，不记录正文、路径、游标、native ID、原始错误或 payload。
- 新测试固定 owner 事件总数与有限标签、HMAC 上下文、SECRET 隐私、stream-only
  不刷结构日志、无 logger 与过滤关闭时分页／行／namespace／导航行为等价。
  daemon 使用实际 EventHub＋Writer 验证成功更新与 delivered／cancelled／failed
  恢复，保持 send → commit → last_delivered → DEBUG 的顺序。
- 主工作区 `cargo ck`／`cargo ckt` 对 ui-sessions、client、daemon 通过。
  首次 ckt 因工具 180 秒限界中断，后续完整重跑通过；日志为
  `/tmp/session-window-logs-main-merged-ck.log`、
  `/tmp/session-window-logs-main-merged-ckt-current.log`。
- 初次不带 --lib 的联合 nextest 被 ui-sessions 自定义 composer_metrics 测试程序
  的 discovery 输出格式拒绝（exit 104），没有普通测试结果。改用约定的 --lib：
  ui-sessions **146／146**、daemon **97／97** 通过，日志分别为
  `/tmp/session-window-logs-main-merged-ui-tests.log`、
  `/tmp/session-window-logs-main-merged-daemon-tests.log`。
- 包装 client nextest **395／396**，terminal 导航超时；单项重跑仍失败，准确错误为
  `apps/octarium-client/src/nsh/window/tests/terminal.rs:52:13` 的
  `terminal navigation stalled`。随后完整串行 workspace 中 client **396／396**、
  3 项忽略。保留间歇性结果，不宣称已修复；对应日志为
  `/tmp/session-window-logs-main-merged-client-tests.log`、
  `/tmp/session-window-logs-main-merged-terminal-replay.log`、
  `/tmp/session-window-logs-main-final-workspace-tests.log`。
- workspace all-target check 通过；完整测试到架构门禁 **30／31**，仍因
  ui-message → octarium-wire 既存未审查生产依赖失败。本批仅允许 ui-sessions
  单向依赖 octarium-logging，没有绕开该失败。初始订阅日志 callsite 尚无完整
  setup E2E fixture，opened／snapshot_failed 与编码后 sessions 计数是编译和源码
  审阅证据，不与实际恢复测试混称。
- ui-sessions 严格 lib clippy、daemon all-target clippy 通过，后者保留 Pi 两处
  redundant-field 警告。workspace 严格 clippy 仍被 Pi stdio.rs:296／410 与并行
  ui-terminal 的 7 处 doc-comment／needless-borrow 错误阻断。fmt 有 13 处非本批
  文件差异；rustqual 退出 0，但 violations **1067→1259**、findings **4361→5216**，
  不能视为整体质量门禁通过。各项日志在
  `/tmp/session-window-logs-main-final-{check,clippy,fmt,rustqual}.log`，局部 lint 在
  `/tmp/session-window-logs-main-final-{ui,daemon}-clippy.log`。
- 运行进程未获得这次新代码或新过滤配置；可在后续正常启动时采用 logging.md 的
  窄范围过滤。日志批次已交付，消息窗口计划、原生重复后缀／首消息回归、生产
  有界 admission、完整 canonical handoff 与 P1／B5 仍未关闭。


### 2026-11-18 09:25：队列持有者的原子准入验收

- 主 session 恢复统一消息流工作，审阅此前 Flash 完成但尚未合入的 6 个路径。
  对照 `ae50a46f7509899f8a91e2dcce437fa89138ba36` 确认四个 Rust 路径没有并行
  改动、新测试路径不存在；README 仅应用不重叠段，保留新 source-fence 文档。
  checkpoint 为 `/tmp/session-window-checkpoints/p1-queued-preview-admission-reviewed.patch`
  与对应 `-reviewed-new.tar.gz`；未提交、stage、重启进程或启用生产模式。
- `check_runtime_event_admission` 复用原有只读有效性与固定预算预检。
  `RuntimeService::try_take_event` 只借用 FIFO front，callback 成功后才 pop；失败
  或 panic 时不移出原始 envelope，不复制到旁路队列，不改写后缀、epoch 或资源。
- 新增 5 项实际 RuntimeService／SessionResource 测试，覆盖 callback 次数、空队列、
  重复拒绝与 panic、128 个 sparse previews、8 MiB＋1、原 observation／正文／
  sparse slot 3、正常 stale／foreign／disposed 拒绝和真正的 start acknowledgement。
  外部直接施加已知 End 只是受控容量释放，不是生产 FIFO 绕过或 canonical 释放；
  不宣称 response 可越过被阻塞的增长事件，亦不宣称 source ABA 或工具事件整体应用。
- 主线 ck／ckt、sessions **199／199**、service **555／555**、sessions 严格 lib
  clippy、test-support、workspace all-target check 通过；sessions／ui-sessions
  doctest 各 0 项通过。日志为 `/tmp/session-window-queued-main-{ck,ckt,tests,clippy,support}.log`、
  `/tmp/session-window-queued-main-service-tests.log`、
  `/tmp/session-window-batch-final-{check,doc}.log`。
- 最终 wrapped workspace 本次先在 ACP connection 用例失败：
  `crates/acp/tests/connection.rs:496:13` 的
  `capacity failure did not close byte-flood`，该 target **20／21**。按原命令单项
  重放 **1／1** 通过，不能以此代替全包通过或断言已修复。日志为
  `/tmp/session-window-batch-final-workspace-tests.log` 与
  `/tmp/session-window-batch-acp-capacity-replay.log`。
- fmt 仍有 13 处非本批格式差异；严格 workspace clippy 仍被 Pi stdio 的两处
  redundant-field 和并行 ui-terminal 的 7 处 doc-comment／needless-borrow 阻断。
  rustqual 退出 0，但 violations **1067→1260**、findings **4361→5218**，未刷新
  baseline，也不记作质量门禁全绿。日志为
  `/tmp/session-window-batch-final-{fmt,clippy,rustqual}.log`。
- 当时按 legacy intake 记录生产状态；09:29 重新核查发现当前已提交版本存在
  pending-preview lane 的部分接线及 forced 绕回，下述记录修正这一判断。仅凭
  opt-in API 通过不能证明生产安全；P1／B5、完整 canonical handoff 与原生回归保持开放。

### 2026-11-18 09:44：生产 forced-preview 丢失复现，安全修正执行中

- 主 session 在当前生产 `worker::pump` 发现：被拒绝增长事件进入 per-session lane，
  MessageEnd／AgentEnd／AgentSettled／TurnEnd 或 lane 超过 4096 条／8 MiB 后，
  会强制绕过资源准入，重新进入 legacy reducer。不是尚未接入任何生产调用；
  此处修正先前检查点。现有 129 条测试只检查 active／pending，没有覆盖最早正文。
- Flash Max 按主 session 冻结的三项真实 composed pump 场景，只添加测试。报告
  `/tmp/session-window-production-admission-red.md`：**1 PASS／2 RED**。无 barrier 的
  130 条控制保留 128 个 previews 加 2 个原始 queued starts，全部正文各有一个 owner；
  再收 AgentSettled 后 producer-0 的 15 字节正文 owner 数变为 0，总量 129 而非 130。
  8 MiB＋x＋y 场景同样丢失最早完整 8388608 字节正文，只余两个 owner。
  不以 metadata.raw、虚构 history 或 native identity 充当正文 custody。
- 本项是独立 P1／B5 生产缺陷，不是间歇原生重复截图的已证明根因。主 session
  冻结修正：移除 forced lane，先只读准入，再从 RuntimeService 原 FIFO pop；拒绝
  留在原处，不让后方 End／Settled／RPC 越过。只保留单个 head 的 metadata pressure
  latch，记录一次 WARN、队列恢复 INFO；未变 head 不反复 scratch 预检。
- Flash 仅执行 `/tmp/session-window-production-fifo-fix-brief.md`，隔离 worktree
  `/Users/texas/Workspace/minipi-ui-production-admission-red`，当前 run
  `f70106ca-356d-4532-95f3-60d13d91b184`，尚未验收或合入。主 session 明确授权改正
  原 barrier 测试的不安全释放预期，但必须保留整个场景及全部正文断言。
- 本批不启用 bounded poll、不扩大预算、不新建正文旁路队列。FIFO 后方回执可能受阻，
  physical stop acknowledgement 仍须独立验收；已接收 adapter Vec、byte／RSS、全批
  source stamping、canonical 释放及完整控制进展仍开放，不宣称关闭 B5。未重启进程，
  未运行 provider，未提交或 stage。


### 2026-11-18 10:22：FIFO 修正超时保全与主 session 复核

- 原 Flash 执行达到 1200000 ms 限界，尚未合入。完整 tracked／新增文件保存在
  `/tmp/session-window-checkpoints/production-fifo-fix-timeout.patch` 及
  `production-fifo-fix-timeout-untracked.tar.gz`。保留的候选已经移除 forced lane，
  三项最初的 sole-body 场景与 source／stop 回归均未删减。
- 主 session 复核发现一项遗漏：同源 revision 变化后再次拒绝，只更新 required，
  没有更新已检查的 scalar facts，后续 pump 会重复 scratch 预检。冻结的一次限界
  收尾只修正 facts 记录，并添加真实 logger 的 WARN 去重、INFO 恢复、上下文与
  正文／路径隐私断言；不刷新原 owner/source/observation，不放宽 source ABA fence。
  执行 brief 为 `/tmp/session-window-production-fifo-recovery-brief.md`，run 为
  `fb6deb0b-e1d7-47b2-a469-acb730a2c275`。该收尾及其候选仍待主 session 验收。
- 未合入前的主工作区 baseline：sessions／service 联合 nextest **754／754**，
  workspace all-target check 通过，日志为
  `/tmp/session-window-fifo-main-premerge-packages.log`、
  `/tmp/session-window-fifo-main-premerge-check.log`。这不是候选修正的验收结果。
- 完整串行 workspace 中 client **396／396**、3 项忽略，随后架构 **30／31**，仍因
  `ui-message -> octarium-wire` 既存未审查生产依赖失败。fmt 13 处非本批差异；严格
  clippy 仍被 Pi stdio.rs:296／410 与并行 ui-terminal 的 7 处错误阻断。rustqual
  退出 0，但 violations **1067→1260**、findings **4361→5218**，未刷新 baseline。
  这些日志为 `/tmp/session-window-fifo-main-premerge-{workspace-tests,fmt,clippy,rustqual}.log`。
- 不把超时或未合入的测试尾部当作生产修复；没有新建正文队列、启用 bounded poll、
  放宽架构门禁、运行 provider、重启进程、提交或 stage。

### 2026-11-18 10:32：生产 FIFO 安全修正验收及合入

- 一次限界恢复由 Flash Max 完成，主 session 审阅完整生产差异和新增测试，验证
  10 个 tracked 文件仍逐字匹配隔离基线
  `1918321f5e08f60279cd4e9b0f0ac777e5788b93`，3 个新增文件在主线不存在后合入。
  保全补丁为 `/tmp/session-window-checkpoints/production-fifo-reviewed.patch`；恢复报告为
  `/tmp/session-window-production-fifo-recovery.md`。没有第二次恢复、暂存或提交。
- 删除 pending-preview lane 及 barrier／超限 forced fallback。生产串行 FIFO 在
  `admit_child_reply`、resource 路由及其副作用之前只读预检；拒绝时保留原始 envelope
  与后缀，不 pop/reinsert、不复制正文、不让后方 End／Settled 越过。最初 count／byte
  sole-body 的两个 RED 场景现在通过，原正文、producer、局部顺序及无虚构 canonical
  的断言保留。原 barrier 测试的不安全释放预期被明确改正，场景未删。
- 只有一个 metadata-only pressure record；同源 facts 变化才重检，重检后记录新的
  scalar facts，未变 pump 不反复 scratch。owner／HistorySource 变化（含 ABA）保持
  fail-closed；旧 generation／关闭资源仍走普通拒绝，不把旧正文应用到新 source。
- 实际 harness＋logger 测试验证：budget WARN 仅一次、source_changed WARN 仅一次，
  同源受控释放后 queue_resumed INFO 一次，原 observation/context 可关联；schema
  字段合法且正文、session、路径 PRIVATE 哨兵不进入 JSONL 或文本。队列恢复不是
  commit。测试中外部 resource-routed End 只用于释放容量，不证明生产 FIFO 控制进展。
- 主 session 隔离重跑 preview／preview_lane **13／13**；合入主线后 `cargo ck`／
  `cargo ckt -p octarium-sessions -p octarium-service` 通过，完整联合 nextest
  **766／766**（sessions 200、service 566）通过。两包严格 lib clippy 及 doctest
  （各 0 项）通过，workspace all-target check 通过。日志为
  `/tmp/session-window-fifo-parent-acceptance.log`、
  `/tmp/session-window-fifo-main-{ck,ckt,tests,scoped-clippy,doc-tests,workspace-check}.log`。
- 最终完整串行 workspace 的 client **396／396**、3 项忽略，架构 **30／31**，仍停在
  `/Users/texas/Workspace/minipi-ui/apps/octarium-client/tests/architecture/dependencies.rs:438:9`
  的既存 `ui-message -> octarium-wire` 未审查生产依赖；没有放宽门禁。fmt 13 处差异
  均不在本批路径；workspace clippy 仍有 Pi stdio 的两处 redundant-field 错误及
  ui-terminal 的 7 处 doc-comment／needless-borrow 错误。rustqual 退出 0，但
  violations **1067→1262**、findings **4361→5258**，未刷新 baseline，不记作全绿。
  最终日志为 `/tmp/session-window-fifo-main-final-{workspace-tests,fmt,clippy,rustqual}.log`。
- 仍未关闭：此前已 poll 的 batch 无 byte／RSS 上限；受阻 head 后的 RPC／Exited
  等后缀不能推进；source fence 只覆盖受阻 head，不是所有 queued suffix；canonical
  payload 释放／完整 handoff 尚未成立。physical stop acknowledgement 有独立回归，
  不等于其 Exited 已投递。生产 bounded poll 未开启，B5 保持开放。
- 仅合入工作树，未重启 client／daemon、未请求 provider、未改动其他并行文件。

### 2026-11-18 当前实现的用户反馈

用户确认首条 User 消失和冷开／重启后的重复尾段在当前实现中均已消失。两项专项排查
结束，纳入阶段 E 的常规业务回归。早前记录保留当时的复现和诊断结果。本条依据用户
实际使用反馈，P1／B5 和完整链路继续按 [实施门禁](implement.md) 验收。

### 2026-11-18 快滚历史分页验收

- 上滑触发的测量只保留一项。完成时复核会话、代次、方向、位置和加载状态。尾部行变化时，
  以测得索引处的行标识、位置及缓存版本判断锚点是否仍有效。
- 本地请求队列满时，等待 50 ms，复核作用域，再测量并尝试一次。`LoadOlder` 可以同槽携带
  退出跟随的意图。请求获准后才记录冷却和锚点。失败在分页区展示，可由用户重试。
- 查询句柄锁短暂竞争时继续观察同一请求。查询返回 `Busy` 或 `QueueFull` 时等待 150 ms，
  在原游标和作用域内最多重试一次。已失效的历史游标仍按已有路径报错。
- NSH 挂载回放中，测量等待时同会话追加尾行，需求次数由旧实现的 0 恢复到 1。接着前置
  8 条旧消息，通过同一段实际挂载文本的窗口坐标验证位移小于 1 点，请求次数仍为 1。
  对照中保持旧的缓存版本，从而跳过锚点恢复，实测位移 604 点。
- 合入后相关定向测试 180／180，最终 conversation 和菜单挂载测试 25／25。日志为
  `/tmp/session-fast-history-local-main-tests.log`、`/tmp/session-fast-history-final-client-scoped.log`
  和 `/tmp/session-fast-history-mounted-text-control.log`。以上为离线验证，原生滚动及完整业务链路
  仍走阶段 E。
- 全工作区 all-target check 通过。串行测试中 client 410 项通过、3 项忽略，client 架构
  31／31 通过。测试在 `crates/codex/tests/backend_registration.rs:502` 遇到两项 worker
  停止超时。workspace fmt 和严格 Clippy 仍有其他路径的差异与错误。日志为
  `/tmp/session-fast-history-final-workspace-{check,tests,fmt,clippy}.log`。

### 2026-11-18 P1 FIFO 来源回放与 Pi 握手回放

- 真实服务 pump 接收同一批次中的 129 条 A 会话 Start 和两条 B 会话 Start。A 的队首受
  128 条预算阻塞时，B 保持原 owner 和 generation，native 来源经历 A→B→A。测试以受控
  的 End 释放一个 A 的名额。修复前 B 的两条原始事件离开 FIFO，并被投影到新来源。
  同源对照通过，两条同文、不同 producer 的 Start 各形成一条 preview。该受控 End
  只用于复现，生产 FIFO 的控制事件投递仍需单独验收。
- `crates/pi/src/agent/runtime/tests.rs` 的离线子进程回放通过真实解码、启动握手和轮询。
  两条消息分别位于首次 `get_state` 回复之前、第二次 `get_state` 回复之前，各保留原
  session、generation 和不同的 stdout observation。启动专用回复由握手消费，第二次
  回复可由轮询取得。消息的 producer ID 仍为空。这些事实为后续设计提供进程来源证据，
  native 文件归属还需单独证明。主线 Pi lib 248／248 通过，日志为
  `/tmp/session-window-p1-pi-origin-main-pi-lib.log`。

### 2026-11-18 P1 服务批次来源与 Pi 接收边界

- `crates/sessions/src/service/poll.rs` 在接收非空批次时返回一次性信号。服务 worker
  同步 runtime 后为批次记录各已挂载会话的 generation、owner 与 history source。
  后续分段搬运沿用该 scope。ABA 回放比较 FIFO 后缀的完整原始事件并断言顺序，同源
  回放保留两条不同 producer 的正文。来自当前 `get_state` 的同批已绑定文件确认可以
  细化原 scope，随后 preview 正常进入投影。此处的来源证明始于服务接收边界。
- Pi 身份握手的 deferred 队列已满 256 条时，在发送 `get_state` 前拒绝。回归覆盖满额
  重试、最后一槽及已缓存身份。主线 Pi lib 251／251 通过。JSONL 在行缓冲达到配额后
  拒绝第一个超限字节并立即释放缓冲，精确边界继续接受，遇 LF 后恢复普通解码。现有
  16 MiB 与图像路径 384 MiB 的单条上限保持有效。
- 首次全包执行发现两条 `projection_history` 测试通过 helper 在 worker pump 前提前
  消费批次接收信号。改由实际 pump 取得回执，保留历史补读与消息顺序断言。`cargo ck`、
  `cargo ckt` 及 `cargo nextest run -p octarium-pi -p octarium-sessions -p octarium-service --lib`
  最终通过，1021／1021。日志为 `/tmp/session-window-p1-fifo-source-main-revalidated.log`。
- Pi 上游逐条 native 归属、整体队列字节预算、阻塞后缀控制回执与 canonical payload
  释放继续开放。生产有界拉取等待 B5 验收。
- Pi stderr 单行最多保留 64 KiB 原始字节。遇到超限字节后释放原缓冲，行结束时交付
  一条固定诊断。真实子进程回归覆盖精确边界、超长行后恢复 CRLF 及无末尾换行的超长
  段。旧实现的超长行交付 70,017 字节。合入后的 supervisor 定向测试 77／77 通过，
  日志为 `/tmp/session-window-p1-pi-stderr-main.log`。
- Pi 共享接收 FIFO 同时限制 256 条和 384 MiB 计费字节。stdout 按原始记录计费，
  含 CR、除 LF。两种接收路径都扣减原入队计费。回放用单条读取分别验证 EOF 尾记录
  和退出事件，主工作树 Pi lib 261／261 通过。握手延后队列、adapter batch 和解码
  后内存仍需单独核算。日志为 `/tmp/session-window-p1-pi-receiver-main.log`。
- Pi 握手延后队列独立限制 256 条和 384 MiB 计费字节。借用队首检查额度，接受后
  转移原计费，拒绝时保留队首和后缀。握手只直接消费精确匹配的 `get_state` 回执。
  回归覆盖额度不足、回复相关性及 FIFO 的精确扣减。主工作树 Pi lib 265／265 通过，
  日志为 `/tmp/session-window-p1-pi-deferred-byte-main.log`。
- Pi raw poll 按条数和原始计费字节限制单次读取。stale 记录在过滤前计费，回收诊断
  按保留的字节数计费。额度不足时保留 receiver 或 deferred 队首和后缀。回归覆盖零
  额度、精确耗尽后的排空观察、RPC 相关状态、stale 计费及诊断先于退出事件的顺序。
  执行超时后，主 session 复核补丁。隔离与主工作树的 Pi ck、ckt 和 lib 272／272
  均通过。中立端口、服务队列和生产启用后续验收。
- 本轮清理将早期实验 worktree 的补丁、未跟踪文件和旧 `/tmp` 证据集中归档，原路径
  可通过 `~/.local/state/octarium/session-window-cleanup/20261118-213807/manifest.json`
  查找对应备份。
- Pi 通过中立 `AccountedPoll` 交付检查条数和原始计费字节。回归由真实 capability
  入口触发，检查零额度及字节不足时仍保留队首。恰好用尽一条、9 字节的额度时，
  同一 observation 的工具事件对完整交付，随后一轮读到空才确认排空。主工作树
  协议库和 Pi 的 ck、ckt、lib 296／296 通过，日志为
  `/tmp/session-window-p1-pi-accounted-main.log`。
- Directory 按共享字节余额轮转。Boxed 和 Reserved 保留批次计费、违约标记与原始
  envelopes。主工作树包装层与协议的定向测试 14／14 通过。隔离全包 446／448，
  剩余两项为主线也可复现的 host idle／teardown 超时。
- `RuntimeService` 接入默认关闭的 `enable_accounted_poll`。回归覆盖预算、单批所有权、
  违约原件保留和无进展后重新配置。主工作树 sessions ck、ckt、lib 207／207 通过，
  日志为 `/tmp/session-window-p1-accounted-service-main.log`。真实进程和调度资格仍待验收。

### 计费轮询服务验收与 Codex 重开历史对照（2026-11-18）

- `RuntimeService::enable_accounted_poll` 分别配置 envelope、record 和 source byte 额度。
  违约批次按原顺序保留，拒绝其排空结论。合法零 record 且尚未读空的批次经过维护帧后
  继续轮询。退休回归只有在下一轮观察到空后才通过。恢复旧暂停条件可复现该回归失败。
- Codex 离线 app-server fixture 对照 live `EntryAppended`、消息结束和工具事件与重开后的
  历史。匹配依据为完整条目键、父节点和 typed payload。持久化保证与正文释放仍待验证。
- 主工作树两包 ck、ckt 通过。sessions 210／210，Codex app-server 29／29，另有 5 项
  ignored。日志为 `/tmp/session-window-p1-accounted-codex-main.log`。生产配置仍默认关闭。
- 真实离线 Pi 子进程回归覆盖 Boxed 和 Reserved。少 1 字节时，服务收到空的未排空批次，
  保留调度需求。重新配置后，含 CR 的原始工具记录恰好占满字节预算，同一 observation
  的两条中立事件按序交付，下一批收到独立的 `AgentStart`。显式停止通过生命周期回执
  确认，FIFO 无退出尾项。自然退出和持续受阻时的控制进展留待独立验收。
  主工作树 host ck、ckt 和该回归 1／1 通过，覆盖有无 Reserved 的两种组合，日志为
  `/tmp/session-window-p1-accounted-pipe-main.log`。主工作树 Host `test(accounted)` 定向
  复验 4／4 通过。自然退出回归的两次隔离执行均超时且未留下补丁，这项门禁保持开放。
- Codex 反例仅改离线保存结果中的 item ID，保持正文、角色和工具结果父节点不变。新
  catalog 重开后应用完整历史，原条目仍在 `pending_appended_entries` 且元数据是
  `Unknown`；替代条目是 `Message`，两条正文按各自的精确来源 ID 独立保留。待确认
  的 `EntryAppended` 也可投影为 `HistoryMessage`，不能用行类型或同文判定确认。
  主工作树 Codex fmt、ck、ckt 和 app-server 30／30 通过，另有 5 项 ignored，日志
  `/tmp/session-window-p1-codex-negative-main.log`。这只验证离线身份隔离，不证明真实
  持久化或允许释放正文。
- 工作区 all-target check 通过；全量串行测试在 client 411 通过、1 失败、3 ignored 后
  中止，失败为 `daemon_terminal_survives_workspace_navigation_and_retires_after_close`
  的 `terminal navigation stalled`。短时限重跑未完成，不能作为通过证据。全量 fmt 有
  既有差异，strict clippy 卡在 Pi `stdio.rs` 的 redundant field names；未修改无关代码。

### canonical 回执与 live 正文保留（2026-11-19）

- 服务回归 `correlated_history_without_persistence_proof_keeps_exact_preview_custody`
  通过真实 worker pump 关联已发出的 `ReadHistory(Head)`。回执与 live 消息的 producer、
  raw、typed 正文一致，历史游标和 leaf 前进，且只应用一个 canonical 条目。当前与挂起
  两种情况下，原草稿、preview 数和正文计费字节均不变。未改变生产释放逻辑；该回归
  不证明持久化或 UI 交接。
- 主工作树 service ck、ckt、定向 `neutral_runtime` 16／16、定向格式检查通过。日志为
  `/tmp/session-window-p1-canonical-retention-main.log`。

### 最后一轮空读后的 canonical 补齐（2026-11-19）

- `late_canonical_after_empty_read_waits_for_the_next_applied_message_end` 通过真实
  worker pump 注入相关联的离线 Pi 读回执。首轮增量历史返回空，不推进游标，也不隐藏
  已结束的正文；两次静默结算和后续 `AgentStart` 均不读历史。下一次有效 `MessageEnd`
  从原确认游标只发出一次新读，两个晚到条目各取得自己的 native ID，且各显示一次。
- 主工作树 service ck、ckt、定向格式检查与 `projection_history` 52／52 通过，日志为
  `/tmp/session-window-p1-late-canonical-main.log`。未改生产代码。该回归模拟回执的
  先后顺序，不证明实际 JSONL 持久化、无新触发时的补齐或正文释放权威。

### 同 ID 历史回执冲突保留原条目（2026-11-19）

- 真实 service pump 接收已关联的 Full 历史回执。条目 ID、父节点及可见 Text 相同，
  但 Thinking 不同；修复前原始 `pending_appended_entries` 变为空。完全匹配与回执
  省略该 ID 的对照均通过。RED 日志为 `/tmp/session-window-p1-pending-conflict-tests.log`。
- `crates/domain/src/session/projection/appended.rs` 按待确认原件检查同批条目。一个
  同 ID 冲突即排除该回执对该 ID 的确认，不受批内顺序影响。普通 Message 比较完整
  typed 内容、ID、父节点与时间戳，允许未改变消息本体的外层元数据变化；其他类型
  仍要求原有精确比较。Full 和 Incremental 均保留唯一原件及 `Unknown` 元数据，
  后续精确回执仍可确认；其他条目可推进游标。未改显式 `EntryUpdated` 或 live
  payload 释放规则。
- 隔离工作树 domain 139／139、service 572／572。主工作树两包 ck、ckt 通过，
  domain／service 定向 19／19、Pi `domain_projection` 56／56、Codex 重开历史
  对照 2／2；格式与补丁检查通过。日志为 `/tmp/session-window-p1-pending-conflict-main.log`。
  本批不证明持久化或关闭 P1／B5。

### Pi stdout JSONL 暂存缓冲（2026-11-19）

- `partial_record_staging_growth_stays_within_non_power_of_two_limit` 在旧实现下复现
  13 字节上限时 `Vec` 隐式扩到 16 字节。修复对暂存缓冲的扩容请求设上限，不改变
  有效记录接受、CRLF 计费或拒绝超长记录后恢复解码的行为。另有 0／1 字节对照。
- 主工作树 Pi ck、ckt、定向格式检查和协议测试 18／18 通过，Pi lib 276／276 通过。
  日志 `/tmp/session-window-p1-pi-framing-cap-{main,full}.log`。这只约束暂存缓冲的
  扩容请求；不代表堆内存或进程 RSS 的全链路上限。

### 已关联的历史 RPC 不越过受阻正文（2026-11-19）

- `correlated_history_response_cannot_overtake_a_blocked_preview_head` 经真实 service
  pump 驱动同一批次：A 的第 129 条 preview 超出额度；B 的已关联历史回执在其后。
  重复 pump 保留两个原始 envelope 及其顺序，B 的回执仍待处理、历史游标不变，A 的
  129 份正文各有一个所有者。测试直接路由匹配的 End 空出一个位置后，原队首与回执按序
  处理；B 的确认游标和叶节点推进，原生历史项只出现一次。
- 主工作树 service ck、ckt、定向格式和 `preview_lane`／`projection_history` 67／67
  通过，日志 `/tmp/session-window-p1-rpc-suffix-main.log`。未改生产代码。对照中的
  End 不是生产旁路；该结果不证明持续受阻时的 RPC 进展或自然退出顺序。

### Pi 独立文件分页不释放 live 正文（2026-11-19）

- `fresh_pi_native_page_does_not_release_matching_live_preview` 通过公开历史分页请求和真实
  Pi 文件 reader，读到在匿名 live preview 准入后追加的原生条目。页内 ID、父节点及按序的
  Thinking／Text 正确；没有 producer 对应证据。原 preview、预算、保留 timeline、
  游标与 leaf、opening incarnation、runtime generation 及命令计数均不变。
- 与原有 1068 条分页回归共用测试装配；主工作树 service ck、ckt、定向格式与历史分页
  5／5 通过，日志 `/tmp/session-window-p1-pi-native-page-main-focused.log`。仅新增测试，
  不证明实际 writer 持久提交、preview 释放或完整 P1／B5 验收。

### Pi 原始轮询报告字节拒绝（2026-11-19）

- Pi 原始已计费轮询只在实际比较并拒绝队首时报告该记录的完整计费量。覆盖延后队列、
  共享接收队列和完成队列；拒绝不移出记录，也不计入已处理条数／字节。零额度、
  恰好耗尽额度和末尾 reap 本身不产生这个信号。
- 主工作树 Pi ck、ckt、定向格式检查和 lib 277／277 通过，日志
  `/tmp/session-window-p1-pi-accounted-refusal-main.log`。中立批次尚未传递该字段；
  不改变服务策略、不启用生产有界拉取，也不证明内存上限或持续受阻时的控制进展。

### 混合能力目录拒绝计费轮询且不消费队列（2026-11-19）

- `crates/host/src/backend_host/runtime_dependencies/tests/accounted_directory.rs`
  经真实 Directory → Boxed → RuntimeService 组合（有无 Reserved 包装各一次）验证：
  先由支持计费的 adapter 正常交付一条事件，再延迟构造不支持计费的第二个 adapter。
  下一轮报告 `Unsupported`，两个子队列原样保留，不回退到普通或仅计数轮询；后续
  `drain` 与显式 `request_poll` 均不重新调度。adapter 由测试夹具提供，未调用真实 provider。
- 主工作树 host `ck`、`ckt`、定向格式检查与 `runtime_dependencies` 13／13 通过，日志
  `/tmp/session-window-p1-accounted-directory-main.log`。仅新增回归，不改变生产默认关闭策略。

### 计费轮询区分剩余额度与整轮超限（2026-11-19）

- `AccountedPollBatch::refused_head_source_bytes` 携带实际被拒绝队首的完整计费量。
  Directory 仅合成已查询且有效子批次的最大值；标记违约的批次不转发该信号。
  无信号不代表没有队首等待，拒绝不推进排空纪元。
- 队首只超过本轮剩余额度时，已准入前缀照常交付，维护轮次后继续，原队首不丢。
  超过整轮额度时，显式启用的服务报告 `AccountedOversizedHead` 并暂停，不靠唤醒
  重试、不自动加额。待前缀和维护结算后，显式给足额度可恢复原序交付。
- 主工作树五 crate `ck`、`ckt`、定向格式与 `accounted | bounded` 118／118 通过；
  包含真实离线 Pi 子进程经 Boxed／Reserved 的暂停、恢复、工具事件对与显式停止，
  以及混合能力目录的拒绝。workspace 全目标 locked/offline check 通过。日志
  `/tmp/session-window-p1-accounted-head-limit-main.log`、
  `/tmp/session-window-p1-accounted-head-limit-workspace-check.log`。隔离五 crate 全量
  667／669，两个 host 生命周期超时在隔离基线复现。生产默认仍关闭；不证明 RSS、自然
  退出投递顺序、持续压力下的 RPC 进展或 canonical 释放。
