# 分析与验证记录

[入口](README.md) · [设计](design.md) · [实施与门禁](implement.md)

## 2026-11-15 — 初始调查

### 范围与基线

用户报告 NSH GPUI host 长时间连接后 events worker error，要求分析、修复方案、多 daemon
连接／保活方案，并补全含糊的日志文案与诊断信息。本次只做分析、已有定向测试和计划文档，
没有修改 client/daemon 行为，没有启动自动恢复或多 daemon 业务实现。

工作树 HEAD `f7f5821d`，存在大量其他未提交修改，包括 client logging、notifications、Cargo、UI
和 locale 等。未暂存、回退、提交或格式化其他工作；没有尝试修改外部运行 daemon。
测试新建自己的隔离 daemon fixture，并只终止 fixture。

### 现场证据

- client 原始运行 `10:39:17.149Z` 启动；events 失败发生于 `11:02:23.319Z`、
  `11:17:11.849Z`、`11:28:55.851Z`。同一个 client run，通用日志没有 cause/error_code。
- 本地只读检查的 client JSONL：
  `/Users/texas/.octarium/logs/daily/run-1794739157136-1192-458ac0dd20ba6eb7095ffdfb5e89f803/segment-00000001.jsonl`。
- 检查的 daemon JSONL：
  `/Users/texas/.octarium/logs/daily/run-1794730327256-7710-66f16a6c45c2b0586f3d27118d4e914a/segment-00000001.jsonl`。
  失败时间附近未发现对应事件；未证明此进程服务指定 socket，不能以缺记录排除任何原因。
- `/Users/texas/octarium-test/logs` 不存在。未读取 token、认证配置、session 内容或凭证值。
- 核实 events 错误经过 runtime.fail 撤销当前观察／权限但循环继续，不能称为 worker thread crash。
- 核实 200 ms receive timeout 只是轮询；server 有 Ping echo，client 没有 probe 调度／Pong deadline。
- 核实 workspace-local ObservationFailed 与 transport invalidation 分开；相关 typed 信息在上层丢失。
- 源码有 resubscribe 同步等待、bounded subscription/writer queues 与 resync 保护，详见 design；
  尚无足够现场信息判断其中哪一个触发了此次错误。

### 实际执行的定向测试

| 命令 | 结果与能够证明的范围 |
| --- | --- |
| `cargo nextest run -p octarium-client --no-default-features --lib --locked --offline -E 'test(connection_failures_classify_into_typed_invalidation_reasons) \| test(failed_observation_is_invalidated_before_closed_subscribers_wake)'` | 编译失败 E0433：`cannot find module or crate octarium_ui_theme in this scope`；当时 logging.rs:248,249,318,319,320 直接引用可选依赖；不是连接行为失败 |
| `cargo nextest run -p octarium-client --lib --locked --offline -E 'test(connection_failures_classify_into_typed_invalidation_reasons) \| test(failed_observation_is_invalidated_before_closed_subscribers_wake)'` | 2/2 PASS：现有 typed 分类和观察失效先于 subscriber wake 的单元边界 |
| `cargo nextest run -p octarium-transport --lib --locked --offline -E 'test(a_read_timeout_does_not_consume_a_partial_frame)'` | 1/1 PASS：部分 header 遇 read timeout 不被消费，随后 EOF；不等于所有分片完成路径验证 |
| `cargo nextest run -p octarium-daemon --lib --locked --offline -E 'test(sticky_hub_overflow_sends_one_barrier_and_releases_the_listener)'` | 命令失败：`error: no library targets found in package octarium-daemon`；改为 binary target 后通过 |
| `cargo nextest run -p octarium-daemon --bin octarium-daemon --locked --offline -E 'test(sticky_hub_overflow_sends_one_barrier_and_releases_the_listener)'` | 1/1 PASS：sticky hub overflow 发一个 resync barrier 后释放旧 poller，连接保持有效 |
| `python3 scripts/test_client_daemon.py -- cargo nextest run -p octarium-client --lib --locked --offline -E 'test(unix_control_disconnect_revokes_output_before_buffer_can_be_pulled)'` | 1/1 PASS：真实隔离 Unix daemon fixture，控制连接断开后旧 output 在 pull 前已撤销 |

上述测试总计 5 个通过，两个测试调用失败已如实列出。通过的是已有回归边界，
**没有复现用户这次间歇故障，没有新增红绿断言，没有证明修复成功**。
构建仍有 `nix v0.28.0` future incompatibility 和 client test 的 `__eh_frame section too large`
linker warning，未在此范围处理。

### 未验证／开放项

- 未确定用户故障的初始原因；没有有效 client/daemon 跨进程 connection correlation。
- 未新增实际 Worker live workspace→断连的故障注入测试；现有 output fixture 不覆盖完整 runtime。
- 未验证 resubscribe 超时、writer 饱和、坏帧、half-open、sleep/wake 或真实 QUIC business recovery。
- 未修改 feature gating、日志 schema、错误传递、自动重试或多 backend registry。
- 心跳、预算和并发数字是建议，不是实测结果。
- 未做 8 h soak、原生双宿主验收或远程平台验收。
- 完整 workspace gates 已执行，结果如下；完整测试未通过，不能用定向 PASS 替代。

### 完整工作区验证与失败复核

| 命令 | 实际结果 |
| --- | --- |
| `cargo fmt --all -- --check` | PASS，exit 0 |
| `cargo check --workspace --all-targets --locked --offline` | PASS，exit 0 |
| `cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings` | PASS，exit 0 |
| `python3 scripts/test_client_daemon.py -- cargo test --workspace --all-targets --locked --offline -- --test-threads=1` | FAIL，exit 101；停止于 service 日志断言，后续 workspace suites 未运行 |

完整测试失败：`tests::logging::original_deferred_attachment_retirement_and_no_effect_refusal_emit_once`，
`crates/service/src/tests/logging.rs:618:9`，`assertion 'left == right' failed`，left `0`、right `1`。
`assert_eq!(own.len(), 1)` 预期一条按事件／request ref 筛选的日志，实际没有；输出未说明哪轮循环。
失败 suite 为 511 passed、1 failed；截至停止累计 1,831 passed、1 failed、13 ignored。
没有把该失败归因于本次文档，也没有修改相关业务／测试源码。

随后定向复核：

```sh
RUST_BACKTRACE=1 cargo test -p octarium-service --lib --locked --offline tests::logging::original_deferred_attachment_retirement_and_no_effect_refusal_emit_once -- --exact --nocapture
```

结果 1 passed、511 filtered out。单独通过不能证明完整 suite 已恢复，也不足以确定 flaky 的机制；
该完整测试失败仍作为开放验证项保留，不以本次复核覆盖原结果。

完整 gate 输出保存在临时目录 `/tmp/octarium-connection-gates.yIcpKU/1.log` 至
`/tmp/octarium-connection-gates.yIcpKU/4.log`。文档检查：56 个本地 Markdown 文件链接存在，
`git diff --check` 对本次 plan/index 无错误。四份计划的只读一致性复核未发现阻断问题；
该复核不替代源代码实现或行为验收。

## 2026-11-15 — 心跳与后台会话同步补充

用户继续明确需要合适的心跳保活，以及非视窗活跃会话的状态和内容同步。本轮继续细化设计，
未开始业务实现，未把上述要求缩小成仅当前 tab 或仅 socket 保活。

新增 `heartbeat.md` 与 `background-sync.md`，并更新入口、总体设计和阶段门禁。

### 心跳核实

- 现有 control-channel Ping/Pong 支持 echo opaque payload，但 client 丢弃 Pong，没有 capability 协商。
- client 大分片持 writer mutex；daemon 同步 routing 和共享 FIFO 可延迟／丢弃 Pong。
  必须先解决 control admission／调度，不以业务拥塞误报 daemon 死亡。
- 采用 per-link、唯一 reader、单 outstanding nonce、monotonic/suspend-aware deadline 方案；
  有有效业务入站时缺 Pong 仅降级，不满足黑洞 lost 条件。具体参数唯一来源为 heartbeat.md。

### 后台同步核实

- 当前观察 workspace 内非选中 session 会持续更新；旧 workspace 是缓存和原 receipt 结算，
  并非实时后台订阅。worker 不依赖窗口前台，但原生最小化调度未做端到端测试。
- 当前 registry 没有 session/cursor；subscribe 需要 acquired workspace，bootstrap 和 SessionChanged
  会传完整 session，缩小 resource filter 不能实现 metadata-only。现有 subscribe 无 resume cursor。
- History since 存在但没有 byte-bounded tail/range；transport chunking 不能冒充分页。
- 新方案为授权 backend metadata index + Hot/Warm/Cold 内容分级、独立 watermarks、byte budgets；
  后台不 mark-read、不自动 Open 冷会话、不增加 responder/recovery grant。外部 provider 源明确 coverage。
- 只做了源码核实和文档补充；没有测试新心跳、新状态流、分页或 cache scheduler。
  此前完整 fmt/check/clippy 通过与 workspace test 失败仍保留，不视为这些新行为已验收。
- 补充后文档检查：6 份计划文档及活动索引共 72 个本地 Markdown 文件链接存在，
  `git diff --check` 无错误。针对心跳／后台同步的只读文档评审未发现阻断问题；没有源代码重扫或新行为测试。

## 2026-11-16 — 连接诊断基础与注册流程实施

### 授权与本次边界

用户授权实施后，先实现诊断／故障顺序和诊断性心跳。随后用户明确：remote daemon
尚未就绪，多 daemon 当前只要注册流程。对应新增 P2-F；随后进一步确认实际接入可延后，
其他 workspace 先依赖注册信息开展展示。保留已有本机校验／选择入口，不再据此扩大
多节点 runtime 接入。原完整 P2、多节点 UI、remote transport／pairing／部署和后台同步
仍不视为完成。原现场间歇 events 失效仍未定位。

实施初始 HEAD 为 `0e76c6ab`；后续工作树同时有 UI/native、binary PTY/chunk、session delta
和 provider history 等其他修改。未暂存、回退或提交其他工作，也未通过降级 fail-closed
规则掩盖并行协议修改的 fixture 错误。下列结果是执行当时的工作树，不是所有后续修改的保证。

### 已实现的诊断与最小修复

- client 保留 typed invalidation、API code、观察／link scope、恢复类别和 action/poll duration，
  service/workspace/request 使用 run-local HMAC 引用；不记录原始 error、路径、prompt 或凭证。
  UI admission 为 DEBUG，不再把同一次业务故障重复记成 UI ERROR；终结事件不 advisory-coalesce。
- 读侧首因 first-wins；坏 Result/Event/Resync/Chunk payload 以 Protocol fail-closed，而非打印后丢弃。
  请求／心跳写失败先封闭 writer，再解锁和撤销；不继续残余 batch，不重放请求。
- 撤销全部 output inbox、结算原请求 Unknown 后才触发 output callbacks；观察级故障在
  释放 subscription revision barrier 后再调用 output wake，避免同步重入死锁。已送达原结果
  不被紧随的 EOF 改写为 Closed。重订阅失败只撤销 observation，独立 RPC 可继续。
- daemon 终结原因只由一次 terminal transition 发布；正常释放保持 DEBUG，writer/transport/
  subscription-loss/barrier 等异常有有限 reason。取消 resync 不再被当成交付失败而关闭全 lane。
- RemoteClient 唯一 reader + weak-owner nonce monitor；15 s idle、2 s admission、10 s response，
  休眠后重探测。client 在完整请求 frame 边界服务 Ping，daemon 为 Pong 提供有界 reserve
  和最多连续四个 Pong 的调度。同步 routing 与总物理写期限尚未闭环，因此漏 Pong 仅诊断降级，
  不启用 hard-lost／自动重连／业务 replay。
- 提取 BackendOwner；真实隔离双 daemon 测试验证替换／故障不会撤销另一个 owner。
  UI 本身仍是一个前台 backend 和一个 observation。

上述具体问题有红绿断言：部分写入未封闭 lane、坏 payload 被吞成后续 EOF、output wake
早于 Unknown、观察 wake 持有 revision barrier、unsubscribe 误关连接、已交付结果被后续 EOF
覆盖。它们证明这些边界已修复，**不证明它们就是用户原始长稳故障的触发原因**。

### P2-F 注册流程

新增 `apps/octarium-client/src/daemon_profiles.rs` 及同名目录：

- 离线 local／remote 增改删与列表；版本 1 文档 `client/daemon-profiles-v1.json`，
  64 entries／64 KiB 上限、ID/label/endpoint/SPKI 校验、稳定 lock 和 revision CAS。
- 0600 临时文件、file sync、rename、directory sync；首次目录创建也同步 ancestors，
  失败不确认保存，rename 后失败为 SaveUncertain。损坏／未来版本／未知字段保留报错。
- 本机 check 是真实 attach-only 连接；registry 校验后先持久首次 BackendId，再发布 owner。
  已 pin endpoint 不能静默改址；重复 endpoint/backend、stale edit、wrong identity 均拒绝。
  新 manager 在管理写入／启动前核对 captured expected_backend。
- `daemons ...` 共用 CLI 在日志／native setup 前执行；`--daemon ID` 选择已验证条目，
  和 socket／diagnostic 互斥，失败不 fallback managed。check 结束释放连接，不虚构后台驻留。
- remote 条目保存／编辑／删除可用，连接返回 Unsupported 且不发起网络。
  worker API 的 disconnect/remove 只释放本 owner，不停止 daemon、不迁移原 receipt。

只读复核发现 read 原先仅对最终文件用 O_NOFOLLOW，没有核对父目录。新增
`reading_registrations_rejects_redirected_or_writable_directories_without_mutation` 后 RED：
`apps/octarium-client/src/daemon_profiles/tests.rs:193:5`，
`a redirected catalog must not grant desktop attach authority`。随后从 manager 提取
非修改型 `validate_private_directory`，读路径使用同一 ancestor policy；GREEN 2/2，
同时验证 missing read 不创建目录、安全 read 不 chmod、父目录可写／用户 symlink 拒绝。
manager 对应测试验证原 ensure 的创建／权限行为不变。最后只读复核无新发现；不替代远程／原生验收。

### 最新定向验证

| 命令 | 结果 |
| --- | --- |
| `cargo ck -p octarium-client --no-default-features` / `cargo ckt -p octarium-client --no-default-features` | PASS |
| `cargo ck -p octarium-daemon-manager` / `cargo ckt -p octarium-daemon-manager` | PASS |
| `python3 scripts/test_client_daemon.py -- cargo nextest run -p octarium-client --no-default-features --lib --locked --offline` | 89/89 PASS；包含真实隔离 daemon，日志 `/tmp/octarium-profiles-headless-final.log` |
| 同 wrapper/filter `-E 'test(daemon_profiles)'` | 最后补充 duplicate backend 断言后 11/11 PASS，78 skipped；`/tmp/octarium-profiles-flow-final.log` |
| `cargo nextest run -p octarium-daemon-manager --lib --locked --offline` | 12/12 PASS；`/tmp/octarium-profiles-manager-final.log` |
| `cargo test -p octarium-daemon-manager --doc --locked --offline` | PASS，0 doctests |
| `cargo test -p octarium-client --no-default-features --doc --locked --offline` | PASS，0 doctests |

较早的默认 client 定向 47/47 和 daemon connection/logging 29/29 通过，分别验证当时
UI runtime withdrawal／原 receipt custody 和 daemon resync/writer 边界；后续并行修改后
不能以这些旧结果代替完整重跑。headless 仍有 OutputStream dead_code 与 nix v0.28.0
future incompatibility 警告；未在此范围修复。

### 注册流程完成时的完整工作区门禁（历史快照，未通过）

执行日志：`/tmp/octarium-registration-validation.l43Aze/{fmt,check,clippy,test}.log`。

| 门禁 | 结果与阻塞 |
| --- | --- |
| `cargo fmt --all -- --check` | exit 1；并行 native coverage/navigation 文件格式差异 |
| `cargo check --workspace --all-targets --locked --offline` | exit 101；下述 native_overlay API mismatch |
| `cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings` | exit 101；同 mismatch，另有 trait 实现错误 |
| `python3 scripts/test_client_daemon.py -- cargo test --workspace --all-targets --locked --offline -- --test-threads=1` | exit 101；编译阻塞，未执行完整测试，不是测试断言 PASS |

当前错误：`apps/octarium-client/src/nsh/ui/shell/sidebar.rs:64:10`、
`apps/octarium-client/src/nsh/ui/shell/inspector.rs:34:10`，
`error[E0599]: no method named native_overlay found for struct nsh_core::element::View in the current scope`；
clippy 另报 `apps/octarium-client/src/nsh/gpui/native.rs:95:5`，
`error[E0407]: method native_overlay is not a member of trait NativeComponent`。
这些是并行 UI/native contract 修改，未回退或代为重写；本次 gate 没有注册模块编译错误。
格式差异位于 `apps/octarium-client/src/nsh/gpui/native/coverage.rs:4`、
`apps/octarium-client/tests/gpui_native_navigation/coverage.rs:23`、
`apps/octarium-client/tests/gpui_native_navigation/main.rs:8,15`。

当前未做：新版 client 原现场长稳复测、8 h soak、hard-lost／自动观察恢复、
remote daemon 连接、native 注册管理面板、同时在线多节点 UI、backend-wide metadata／内容后台同步。

## 2026-11-16 — 收敛交付：框架就绪与本机连接

用户最终明确只需保留能立即开始多 daemon 适配的框架，先保证 local daemon 正常连接。
本次不继续扩展多节点 runtime／UI、remote transport、自动恢复或跨节点后台同步。
保留 ProfileStore／ProfileConnections 的注册流程与独立 BackendOwner；正常本机连接
不依赖注册表，只有显式 `--daemon ID` 才读取已验证条目。

新增 `apps/octarium-client/src/nsh/runtime/backend_owner/tests/managed.rs`：
`managed_local_worker_connects_without_a_registration_catalog`。隔离 temp roots、环境与
真实 supervisor/daemon；先显式持有 fixture supervisor，随后 managed connect 按需启动
worker，完成身份与 registry 读取，显式 socket attach 取得同一 ServiceId，重连后 starts
仍为 1。client 注册目录始终不存在。fixture 仅清理其新建并持有的 process group，
不查找或终止用户 daemon。**本测试不覆盖 manager detached supervisor bootstrap 分支**，
也不替代原生 UI、原现场长稳和 remote 验收。

最新定向命令：

```sh
cargo ck -p octarium-client
cargo ckt -p octarium-client
python3 scripts/test_client_daemon.py -- cargo nextest run -p octarium-client --lib --locked --offline -E 'test(normal_startup_and_attach_only_socket_plans) | test(daemon_registration_plans_never_fall_back_to_managed_startup) | test(nsh::runtime::backend_owner) | test(two_local_registrations_connect_disconnect_and_remove_independently)'
```

全部 PASS；定向 5/5，343 skipped；日志 `/tmp/octarium-local-connect-final.log`。
默认 managed、显式 attach、可选注册、owner 替换／故障隔离均有覆盖；注册不是默认启动前置条件。

### 最新完整工作区门禁

日志：`/tmp/octarium-local-delivery.u1CeCg/{fmt,check,clippy,test}.log`。
此前 native_overlay 编译阻塞已由并行工作消除，本次重新执行而不是沿用旧结果。

| 门禁 | 结果 |
| --- | --- |
| `cargo fmt --all -- --check` | exit 1；并行 UI/native/theme 等格式差异，未格式化其他工作 |
| `cargo check --workspace --all-targets --locked --offline` | PASS |
| `cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings` | exit 101；`crates/ui-theme/src/occlusion.rs:24:33`，`clippy::type_complexity` |
| `python3 scripts/test_client_daemon.py -- cargo test --workspace --all-targets --locked --offline -- --test-threads=1` | exit 101；client 单元测试 345 PASS、3 ignored；architecture 28 PASS、1 FAIL；后续套件未完整执行 |

architecture 失败为 `controls::production_common_controls_use_shared_recipes`，提示
`Use octarium_component constructors/menu traits:`，命中
`apps/octarium-client/src/ipc/pty/output/fixture.rs: Input::new` 与
`apps/octarium-client/src/ipc/pty/output.rs: Input::new`。只读复核确认这些是并行新增的
PTY 传输状态 `input::Input`，不是 UI widget；当前 token-based policy 不能区分来源。
未弱化 UI 规则，也未改写其他 workspace 的 PTY 实现。完整门禁仍未全绿。

本次收敛交付不宣称原间歇 events 故障根因已定位；诊断增强和具体边界修复、诊断性心跳
继续保留。多 daemon 实际接入、hard-lost／自动恢复与后台同步不属于当前交付验收。
