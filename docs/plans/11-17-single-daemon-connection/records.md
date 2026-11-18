# 调查与实施证据

[计划](README.md) · [设计](design.md) · [门禁](implement.md)

## 2026-11-17：计划建立

**性质：源码调查＋设计文档；没有实施生产代码，没有在本次计划编写中运行 Cargo 测试。**
调查基线 HEAD 为 `01b83f1b`，同时存在大量其他未提交的 history／UI／API 模块移动等改动。
以下是当时工作树的源码条件，不是对历史 commit 单独作出的保证，也不是端到端复现记录。
此前分析会话的测试结果不挪用为本计划门禁通过证据。

### 分层与契约入口

已参照 `docs/README.md`、`docs/plans/README.md`、`docs/code-index/README.md`，以及
`crates/protocol/README.md`、`crates/transport/README.md`、`crates/wire/README.md`、
`crates/api/README.md`、`crates/host/README.md`、`crates/service/README.md`、`crates/store/README.md`、
`apps/octarium-client/README.md`、`apps/octarium-daemon/README.md`。

相关业务约束来自 `docs/spec/workspace/workspace-switch-contract.md`；已有连接／TTY／QUIC
方案分别参照 `docs/plans/11-15-client-connections/design.md`、
`docs/plans/11-14-tty-binary-stream/design.md` 与
`docs/plans/11-10-quic-direct-remote/contracts.md`。本次不修改 QUIC frozen interface。

### 源码证据与计划落点

行号是调查时定位信息，后续实施可能移动；它们不是已修复声明。

| 观察到的条件 | 当时定位 | 对应任务 |
| --- | --- | --- |
| desktop initial／resync 已用 Windowed | `apps/octarium-client/src/ipc/backend.rs:250`、`apps/octarium-client/src/ipc/backend.rs:1121` | G1 保留当前路径，不重新从 Full 迁移 |
| schema 15／minimum 15；protocol 5／minimum 5 | `crates/wire/src/lib.rs`、`crates/protocol/src/version.rs` | G0 新旧 peer 矩阵 |
| 每 RemoteBackend 新建 API request counter，wire call 直接借用 sequence；共享 pending 可覆盖 | `apps/octarium-client/src/ipc/backend.rs:422–428`、`apps/octarium-client/src/ipc/backend.rs:795–834`、`apps/octarium-client/src/ipc/remote.rs:427–449` | G2 两层 ID、duplicate rejection |
| API sequence 本来就属于一个 ServiceId，command/query 共用 | `crates/api/src/requests.rs:279–336` | G2 同 service 共享，而非移动到 protocol |
| retained query 递归映射原 observer，stable operation 不改；当前深度限 32 | `apps/octarium-daemon/src/ipc/dispatch/receipts.rs:10–86` | G2 保留 receipt／lookup 语义 |
| acquire 支持共享 connection，但 release 本地批量撤销 Workspace output scope | `apps/octarium-client/src/ipc/remote.rs:738–747`、`apps/octarium-client/src/ipc/pty/output/scopes.rs:64–106` | G3 精确 binding scope |
| authority acquire/release 按 origin/workspace 计数，close owner 却按 physical origin | `apps/octarium-daemon/src/backend/state.rs:189–215`、`apps/octarium-daemon/src/backend/state.rs:649–674`、`apps/octarium-daemon/src/backend/state.rs:1011–1064` | G3 独立 binding custody／cleanup |
| permission registration／withdrawal 不明会断开 client | `apps/octarium-client/src/ipc/backend/permissions.rs:218–234` | G3 不能未经安全设计就局部吞掉错误 |
| 普通 release 只有 captured close 才删除 resource，却仍发 released；两层 client reducer 不同 | `crates/service/src/backend/lifecycle/release.rs:775–836`、`crates/service/src/backend/lifecycle/release.rs:976`、`apps/octarium-client/src/ipc/backend.rs:898–903`、`crates/ui-sessions/src/controller/workspace.rs:123–127` | G1 release/remove、增量/bootstrap 等价 |
| daemon patch baseline 对 released 也按 key 移除 | `apps/octarium-daemon/src/ipc/connection/subscription_patch.rs:108–109` | G1 不能只改 UI |
| 历史失效依赖 `update.conversation.is_some()`，Windowed 源变更不一定改变可见 conversation | `apps/octarium-client/src/ipc/backend.rs:950–966`、`crates/wire/src/session/window.rs:102` | G1 source fence 独立于窗口 |
| native reader 使用 opening/native identity／fixed view，不能由 runtime generation 替代 | `crates/service/src/backend/lifecycle/opening/pages.rs`、`crates/service/src/backend/history/pages.rs` | G1 页／live／reset 回归 |
| registry bootstrap 与当前 Workspace snapshot 共同驱动 model | `apps/octarium-client/src/nsh/runtime/backend_owner.rs:41`、`apps/octarium-client/src/ipc/backend.rs:846`、`apps/octarium-client/src/nsh/runtime/projection.rs:109` | G4 独立 registry owner |
| registry 实际 state／commit 在 store；captured removal／client write refresh 也是 adoption 入口；现有 live 发布依赖 workspace worker | `crates/store/src/workspaces/api.rs`、`crates/store/src/workspaces/api/registry.rs`、`crates/store/src/workspaces/api/sessions.rs`、`crates/store/src/workspaces/api/removal.rs`、`crates/service/src/backend/worker.rs` | G4 authority 级原子 snapshot＋listener、覆盖所有 mutation |
| refresh 先建新订阅；daemon connection cap 16 | `apps/octarium-client/src/ipc/backend.rs:1112–1137`、`apps/octarium-daemon/src/ipc/connection/subscription.rs:42–92` | G3 replacement headroom |
| writer 512 items／8 MiB，主要只给 Pong 额外优先；同步 result flush 可阻塞 routing | `apps/octarium-daemon/src/ipc/connection/writer.rs:34–37`、`apps/octarium-daemon/src/ipc/connection/writer.rs:220–417`、`apps/octarium-daemon/src/ipc/connection/serve.rs:205–225` | G3 公平调度、reader 不等待 writer |
| UnixOutputConnector 确实再开物理连接；Output 帧原来 channel 0 | `crates/transport/src/output.rs:53–100`、`crates/protocol/src/frame.rs:153` | G5/G6 framing＋虚拟 IO，不是只共享 Arc |
| `write_all` 可能部分写出；现有 daemon business writer 安装 timeout 与 output/client 不同 | `crates/transport/src/lanes/unix.rs:54`、`apps/octarium-daemon/src/ipc/connection/serve.rs:53–87`、`apps/octarium-daemon/src/ipc/connection/writer.rs:464` | G3 partial-write fatal／真实 shutdown 验证 |
| successful attach tombstone 不可淘汰，ledger capacity 4096，生命周期到 origin EOF | `apps/octarium-daemon/src/ipc/ledger.rs:128–157`、`apps/octarium-daemon/src/backend/state/pty_output.rs:53–56` | G2 bounded anti-replay，10000 周期 |

release 与 history 两项是静态可推导的不一致／漏失效条件，本次没有声称真实 daemon 场景已复现。
PTY／writer 风险同样需要故障注入和实际性能测试，不能只根据代码形状判断已发生死锁或已变快。

### 本次产物与验证

- 新增本计划 README、分层 design、files、implement、records，登记活动计划入口。
- 对旧连接可靠性计划增加后续拓扑方案链接，保留既有状态和交付历史。
- 首轮文档检查：7 份 Markdown 的相对链接错误 0、反引号源码路径错误 0；活动索引与旧计划
  README 的 `git diff --check` 通过。随后补充 review 发现的边界，最终结果见下。
- 只读 review 补齐：ledger replay 前 binding 授权、binding release 后 origin-owned receipt retention、
  store registry 原子通知与无 worker mutation、Unix／QUIC 部分写故障域区别、API integration test。
- G0–G7 均保持未完成。下一步是评审／冻结 G0，再按授权开始 G1–G3，不把计划当作实施授权。

### 最终文档检查

- 7 份 Markdown（新计划 5 份、活动索引、旧计划 README）的相对链接、源码路径和行尾
  whitespace 检查：错误 0；两个既有文档的 `git diff --check` 通过。
- `implement.md` 共 51 个未勾选任务、0 个已勾选任务；G0–G7 均未开始验收。
- 本次只修改上述计划／导航文档，没有修改生产代码，没有运行 Cargo 检查或测试；
  文档检查不代表协议实现、跨进程同步、单连接压力或性能验收已经通过。

## 后续记录格式

每个阶段追加日期、HEAD／dirty scope、实际修改文件、契约 delta、测试原命令／计数、literal
error、是否真实 daemon／native、平台／workload／build，以及明确未验收的项目。不要回填或
覆盖本节的计划期观察。

## 2026-11-17：承载隔离首批实现

**性质：生产代码与定向回归；不是原 G0–G7 单物理连接验收。** 用户后续确认采用业务接口、
应用通信、原生承载三层，要求业务／程序间内部协议不感知具体承载。原强制单 socket／
通用 mux 方向撤回，当前设计见 [abstraction.md](abstraction.md)。

### 修改与不变量

- client 新增 `ipc/connect.rs` 的 `BusinessConnector`／`BusinessConnection`；control 与
  Workspace adapter 捕获工厂，replacement 复用捕获的 authority，不再持有 native endpoint。
- Unix token／dial／output connector 位于 `ipc/dial/connector.rs`，本地便利构造函数位于
  `ipc/dial/local.rs`；`control/daemon.rs` 移至 `dial/daemon.rs`，不复制业务生命周期。
- transport 新增 `lane.rs`：显式 reader／writer／cancel，`DuplexTransport` 负责 native 拆分。
  Unix 保留 reader partial buffer，写入安装 2 秒超时；memory 使用有界 Condvar 队列，支持
  真正取消与 peer-drop drain。没有引入第三方依赖或通用逻辑流协议。
- client driver、daemon business driver 与 PTY pump 不再 clone Unix socket；native entry
  提供 handles。取消不等待 writer 锁，setup 失败与 stale-epoch refusal 也撤销原 native lane。
- API／wire DTO、operation、授权权威、Windowed／resync、PTY parser credit／input 语义不变。
  本轮没有合并 Workspace 连接，没有实现 QUIC／WebSocket，没有重放结果不明的 mutation。
- 新增纯内存非 cloneable handle 工厂测试、Unix／memory 取消与部分帧测试、独立取消／
  stale refusal 测试及 native-carrier 架构守卫。更新三个 owner README 的职责入口。

### 定向验证

环境为本机 macOS、HEAD `01b83f1b` 的 dirty worktree。存在其他并行 history／UI／API 改动；
本轮未回滚、未整体格式化它们。测试使用隔离目录和 wrapper 构建的 daemon／supervisor，
没有停止或重启用户正在使用的 daemon。

```sh
cargo ck -p octarium-transport --locked --offline
cargo ckt -p octarium-transport --locked --offline
cargo ck -p octarium-client --no-default-features --locked --offline
cargo ckt -p octarium-client --no-default-features --locked --offline
cargo ck -p octarium-daemon --locked --offline
cargo ckt -p octarium-daemon --locked --offline
python3 scripts/test_client_daemon.py -- cargo nextest run \
  -p octarium-transport -p octarium-client -p octarium-daemon \
  --no-default-features --lib --bin octarium-daemon --locked --offline --no-fail-fast
cargo nextest run -p octarium-client --no-default-features --test architecture \
  --locked --offline --no-fail-fast
cargo clippy -p octarium-transport -p octarium-daemon --all-targets \
  --locked --offline --no-deps -- -D warnings
cargo clippy -p octarium-client --no-default-features --all-targets \
  --locked --offline --no-deps -- -D warnings -A dead_code
```

- affected-package check／test-check 通过；client 使用 headless feature 排除其他 UI 编译错误。
- 三包 nextest：**217 passed，0 skipped**，client 110、daemon 81、transport 26；包含真实
  daemon 的 Workspace／RPC、heartbeat、PTY restore／credit／input／release／EOF／Gap。
- 架构 suite：**28 passed、2 failed**。本轮新增 carrier 隔离守卫通过；失败来自未修改的
  `nsh/runtime/history.rs` Wire adaptation 和 `nsh/ui/conversation/paging.rs` 缺少
  `rotate-ccw` 产品图标。守卫单独复跑亦通过。
- scoped Clippy 通过；client 仅允许 headless 下已有的 `dead_code`，没有关闭其他 lint。
- 两个早期测试 fixture 问题已修复：partial-write 测试改为观测独立 cancel；架构测试改为
  daemon 的真实 `apps/` 路径。review 发现 stale refusal 仅清队列未关 I/O，已补取消与回归。
- 最后复跑曾出现 216 passed、1 failed：`backend/tests/discovery.rs:20` 把 receipt 的
  `try_poll()` 外层 `Err(Busy)` unwrap。`crates/api/src/requests.rs:72–82` 明确这是本地
  观察锁竞争，应继续观察同一 handle，而非终态 operation Busy。修正辅助函数，仅重试
  receipt 观察；`Ready(Err(Busy))` 仍然失败，不重提 mutation。单测先独立通过，修正后
  client ck／ckt 与三包 **217／217** 再次通过。没有据此宣称新旧实现的竞争发生率相同。

### 完整工作区门禁：未通过

已执行根 README 的四条完整命令，不能用定向通过代替：

- `cargo fmt --all -- --check`：其他 dirty history／UI／wire 文件有格式差异；仅格式化本轮
  编辑的 Rust 文件，没有全仓自动修复。相关改动面的 `git diff --check` 通过。
- `cargo check --workspace --all-targets --locked --offline`：最后运行在
  `crates/ui-sessions/src/composer/view/selectors/search.rs:124` 报
  `error[E0277]`（on_layout listener），`:43` 报 `error[E0282]: type annotations needed`。
- `cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings`：
  `crates/pi/src/process/supervisor/stdio.rs:296`、`:410` 报
  `error: redundant field names in struct initialization`，内容为 `session_id: session_id`。
- `python3 scripts/test_client_daemon.py -- cargo test --workspace --all-targets --locked --offline -- --test-threads=1`：
  最后运行在 `crates/ui-sessions/src/composer/view/selectors/search.rs:125` 报
  `error[E0271]: type mismatch resolving <closure as FnOnce<(&Bounds<Points>,)>>::Output == ()`。

这些文件不在本轮修改范围。工作树持续变化：较早检查还观察到 history 的 Serialize、
rows 参数与缺失 tests module 错误，不能将不同时点的日志当作固定提交的全部缺陷。

最后定向 nextest 日志 `/tmp/octarium-carrier-observation-final.g3xcD5`；前次通过日志
`/tmp/octarium-carrier-regression.ju00Ji`；观察锁竞争失败日志
`/tmp/octarium-carrier-handoff.GKF2hD`；架构日志
`/tmp/octarium-carrier-final-arch.rL5p9p`；最后完整门禁日志分别为
`/tmp/octarium-carrier-final-fmt.iyEBXP`、`/tmp/octarium-carrier-final-check.jqLxGv`、
`/tmp/octarium-carrier-final-clippy.XswXHH`、`/tmp/octarium-carrier-final-test.jMIzxn`。
临时日志不是可移植验收产物；以上命令与错误保留在本记录中以便重跑。

未验收：完整工作区／默认 NSH、QUIC／WebSocket 原生接入、完整握手截止时间、性能／RSS、
同步失效与 release/remove 修复、共享连接 request identity／精确 binding。原 G0–G7 不打勾。

## 2026-11-17：PTY 承载统一与 clone hook 清理

继续沿既定边界收口，不增加通用流或强制单 socket：

- `crates/transport/src/output.rs` 将 `OutputLane` 重导出为 `FrameLane` 的同一类型，
  保留独立 `OutputConnector` 注入。Unix connector 通过原生 `into_lane` 创建句柄，
  写入 Bind 失败时独立取消并保留原始错误，不重试一次性 grant。
- 移除 `Transport::try_clone` 及 Unix／memory／QUIC 的旧 override。业务、协议 driver、
  测试 fixture 不再依赖可 clone transport；UnixStream 的复制只留在 Unix 原生拆分内部。
  这是工作区 Rust 接口的变更，外部自行实现过该方法的 adapter 需迁移；没有修改 wire schema。
- PTY Ready 超时、损坏、拒绝、generation／window 不兼容路径验证独立取消且不启动 writer；
  保留二进制协议、独立输出 socket、parser-consumed credit、grant 与 daemon authority 语义。
- 新增真实 Unix Bind／Ready／credit 交换、Bind 原始错误、饱和写超时和独立取消同时唤醒
  阻塞 reader／writer 的测试；架构守卫扩展到 client PTY output／input driver。

验证：

- 四个包的隔离 daemon 回归：**231／231 passed，0 skipped**，client 114、daemon 81、
  transport 30、QUIC 6。

  ```sh
  python3 scripts/test_client_daemon.py -- cargo nextest run \
    -p octarium-transport -p octarium-client -p octarium-daemon -p octarium-quic \
    --no-default-features --lib --bin octarium-daemon --locked --offline --no-fail-fast
  ```

  QUIC 只验证现有包测试及删除旧 hook 后的兼容编译，不表示其原生业务连接已接入。
  日志：`/tmp/octarium-output-unified-final.dPYjfF`。
- 定向 carrier-isolation 架构守卫通过；修改范围 rustfmt 与 `git diff --check` 通过。
- transport／daemon／QUIC 的 scoped Clippy `--no-deps -- -D warnings` 通过；
  headless client scoped Clippy 通过，仍仅对既有 headless dead code 放行。
  日志：`/tmp/octarium-output-unified-final-lint.CMVGaB`。
- 完整工作区门禁已重跑，仍未通过：
  - fmt：其他工作树 history／NSH 等文件存在格式差异，未全局格式化。
  - check／test：`apps/octarium-client/src/nsh/runtime/history/tests.rs` 多处
    `error[E0433]: cannot find type MessageWindows in this scope`。
  - Clippy：`crates/pi/src/process/supervisor/stdio.rs:296`、
    `crates/pi/src/process/supervisor/stdio.rs:410` 的
    `error: redundant field names in struct initialization`（`session_id: session_id`）。

完整门禁日志：`/tmp/octarium-output-unified-workspace-fmt.7Vgttz`、
`/tmp/octarium-output-unified-workspace-check.8TYR4K`、
`/tmp/octarium-output-unified-workspace-clippy.JetXgq`、
`/tmp/octarium-output-unified-workspace-test.kBmzmB`。
临时日志仅辅助本机复核。上述范围外改动未在本轮修复；不将定向回归视为完整工作区验收。



## 2026-11-17：daemon PTY driver 去除接入认证

- 新增 `apps/octarium-daemon/src/ipc/output_admission.rs` 作为具体本地接入模块。
  decode／Bind 判型 → UTF-8／token → one-shot grant 兑换顺序不变；拒绝码原样保留。
  拒绝发送成功或失败都独立 cancel，取消的次生错误不覆盖原始发送错误。
- `apps/octarium-daemon/src/main.rs` 完成分类和 admission 后，才将已授权 lease 交给 driver。
  `apps/octarium-daemon/src/ipc/pty_output.rs` 移除首帧、token、authorize、redeem，
  `serve` 只接收 `FrameLane`、`Arc<OutputLease>` 和 daemon state。
- 不改变 wire/schema、独立 socket、grant authority、运行期撤权、input admission、
  credit／Gap／End／metadata 语义；setup 与 pump 错误仍取消 I/O。
- 增加 4 项 admission 测试：损坏／非 Bind 不消费 grant、错误／非法 UTF-8 credential
  不消费 grant、正确兑换后防重放／origin 释放撤权、authority 拒绝码透传、拒绝写失败清理。
  成功 admission 不发送 Ready，由 driver 维持原有 Ready 语义。
- 增加架构守卫，禁止 PTY driver 引入 Bind、credential、authorize、redeem 等接入职责。

验证结果：

- `cargo ck -p octarium-daemon --locked --offline`、对应 `ckt` 通过；
  headless client `ckt` 通过。
- 同前节四包隔离 daemon nextest 命令：**235／235 passed，0 skipped**，
  client 114、daemon 85、transport 30、QUIC 6；本次新增 4 个 daemon admission 测试。
- 两项定向架构守卫：2 passed、29 skipped。daemon scoped Clippy 与 client architecture
  scoped Clippy（仅允许已有 headless dead code）通过；修改范围 rustfmt、diff 检查通过。
- 完整工作区 `cargo check --workspace --all-targets --locked --offline` **已通过**。
  这取代前一轮 history 测试无法编译的时点记录，不回改历史日志。
- 全量测试运行到 `octarium-ui-message` 时失败：
  `view::tests::modern_document_parts_cover_reading_hierarchy_without_copy_claims` 在
  `/Users/texas/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/nsh-core-0.5.1/src/element/reactive.rs:164:9`
  panic：`no reactive runtime: signals are used on the engine thread, while components run`；
  该包 188 passed、1 failed。此项不是本轮修改范围，不将运行过的其他包视为剩余全量测试通过。
- 全局 fmt 仍有范围外 history／NSH 格式差异；全局 Clippy 仍被
  `crates/pi/src/process/supervisor/stdio.rs:296` 和
  `crates/pi/src/process/supervisor/stdio.rs:410` 的
  `error: redundant field names in struct initialization` 阻塞。未修复／格式化范围外文件。

临时日志：定向 `/tmp/octarium-pty-admission-tests.oxmh3A`，
scoped lint `/tmp/octarium-pty-admission-lint.nVXXNN`，完整门禁
`/tmp/octarium-pty-admission-workspace-fmt.8auZyQ`、
`/tmp/octarium-pty-admission-workspace-check.t8MF1F`、
`/tmp/octarium-pty-admission-workspace-clippy.hg0X1Y`、
`/tmp/octarium-pty-admission-workspace-test.KbzWpz`。
