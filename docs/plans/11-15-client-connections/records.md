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
