# 实施任务、依赖与验收门禁

[计划](README.md) · [设计](design.md) · [文件清单](files.md) · [证据](records.md)

**状态：原单连接提案门禁，G0–G7 均未通过；不再作为当前默认实施顺序。**
范围已调整为 [承载隔离](abstraction.md)，强制单 socket／通用 mux 部分撤回。
本轮隔离实现和验证见 [记录](records.md)；不能据此给以下原阶段打勾。
本文件仍是原 G0–G7 的唯一门禁记录；没有对应测试证据不得打勾。
文中的性能数值是提议的验收条件，不是已测结果；G0 结合基线冻结后不得在失败时临时放宽。

## 1. 依赖与交付切片

```text
G0 范围／契约／基线
 ├─ G1 同步正确性 ────────────────────┐
 ├─ G2 request identity／anti-replay ──┼─ G4 业务连接 owner＋registry ─┐
 └─ G3 binding／cleanup／fairness ────┘                              │
                           G5 PTY framing／virtual IO（依赖 G0/G2/G3）
                                                        └─────────┼─ G6 PTY 单连接切换
                                                                  └─ G7 联合验收／默认切换
```

逻辑任务可独立准备，但一个工作树只有一个 writer。并行 implementation 需要另行授权和隔离，
不能把这里的依赖图当作自动启动多 agent 的指令。业务默认切换不得绕过 G1–G3。

| 切片 | 可交付的承诺 | 不可宣称 |
| --- | --- | --- |
| G1 | 同步、释放／失效语义一致 | 已合并连接 |
| G2–G4 | control＋RPC／subscription／Files／Git 共用一个 business link | PTY 也无第二 socket |
| G5–G6 | Unix PTY 逻辑流也共用，语义回归通过 | Windows／remote 或性能已验收 |
| G7 | 验收范围内单物理业务连接稳定可用 | 跨连接 mutation exactly-once、全量内存有界 |

## 2. 阶段任务

### G0 — 契约冻结与可重复基线

**主责：** protocol／transport／wire 与 client／daemon integration 边界。

- [ ] 核对工作树与实际 protocol 5／wire 15 基线，记录已有 dirty changes；禁止重置他人改动。
- [ ] 冻结 binding acquire／release／幂等撤销、registry observation、API↔wire request 映射契约。
- [ ] 冻结单调 anti-replay 的 ingress 顺序／allocation／发送调度算法；证明旧 ID 改 operation 不能重执行。
- [ ] 列出旧 peer／新 peer 的 protocol、schema、capability 接受／拒绝矩阵；向 11-10 frozen
  contract 提交正式 delta，并明确替代 11-15 §4.3／11-14 Unix output 拓扑的范围。
- [ ] 明确协议 limits 与实现 quota 的单位／作用域。提议首发支持至少 8 个并发 Workspace binding，
  每 binding 一个基本观察，保留至少 2 个并发 replacement 名额；其他订阅也纳入 aggregate admission。
  超过支持包络应局部拒绝，不以扩大硬上限代替设计。
- [ ] 记录 socket 数、request／heartbeat latency、queue bytes、PTY credit／throughput、RSS、
  cleanup backlog、线程／FD 与 native history 行为基线；performance 场景使用隔离数据和 daemon。
- [ ] 冻结 G7 的 workload、机器／build 配置、采样方法与阈值；明确诊断场景不写真实用户数据。

**退出条件：** 责任层、身份／状态转移、版本协商、失败作用域、quota 和性能方法均无悬空决定。
未通过不得直接把多个 adapter 接到同一个 RemoteClient。

### G1 — Workspace／会话同步收敛

**主责：** service 的权威事件语义、wire 变换、daemon baseline、client cache、controller。

- [ ] 普通 runtime release 保留应存在的 dormant row；captured close 才移除精确 resource。
  统一 daemon subscription baseline／IPC reducer／UI reducer，旧 generation release 不删除 replacement。
- [ ] HistoryReads 以 source identity／revision＋opening incarnation 失效，不依赖 visible conversation facet。
  source 变化拒绝旧 completion，标 stale 但不自动拉页；保留 reader-local fixed view。
- [ ] Windowed bootstrap／patch／resync、history page＋live ancestry handoff 的交互测试。
- [ ] 增量归约与同一 authority point 的 projected bootstrap 等价：覆盖 create／retain／discover、
  runtime stop、close、reopen、外部 source 更新、遗漏大消息、订阅跳 revision。

**退出条件：** 以上正确性回归通过；不得只验证 CommandResult 成功而不检查最终 membership／cache。
不要求在本阶段做 daemon canonical eviction 或全 Workspace 后台同步。

### G2 — 连接级请求身份与有界证据

**主责：** client IPC request owner、daemon ledger／dispatch／receipt translation；API sequence 不下沉。

- [ ] 同 Workspace ServiceId 的 adapter 共用 API sequence；所有 wire operations 用连接级 allocator。
- [ ] pending register／allocation／admission 原子、重复不覆盖、实际协商容量与 per-binding 公平准入。
- [ ] command/query、control、cancel、request.outcome、grant／attach 完整映射；递归 retained query
  按原 observer 翻译，stable queue／recovery operation ID 不改。
- [ ] queued／early／sent cancel、timeout／late response、map eviction／expiry、ID overflow 回归；
  duplicate replay／attached waiter、cancel、直接及递归 outcome lookup 都先校验 binding／原 custody，
  不因 ledger 命中绕过授权；兄弟 binding 猜到原 ID 也不能读取、取消或重放。
- [ ] 完成 compact anti-replay：请求重排、不同 operation／参数重用、失败 reservation、秘密不保留；
  顺序 allocator 与公平 writer 之间不会误杀合法请求，也不会让已淘汰旧 ID 重新获得执行。
- [ ] 同 origin 连续完成超过 4096 次 attach／detach（目标至少 10000 次）仍能 admission，live
  capacity 归零，证据内存保持有界；不靠重连、无限 ledger 或删安全证据通过。

**退出条件：** 2 个 Workspace 各自 API 请求从首项开始并发、同 Workspace 2 adapter、control＋
业务＋attach 同时运行，均无 collision／错误 waiter；cancel／retained lookup 保持原 operation。

### G3 — binding 隔离、cleanup 与公平 IO

**主责：** client／daemon IPC、daemon authority；transport 验证实际 write／shutdown。

- [ ] daemon 在 origin 内发行独立 binding，把 close custody、permission／recovery、files／watch／
  image／git、PTY scope、subscription 绑定到精确 holder；wire context 校验拒绝兄弟越权。
- [ ] 同 Workspace 多 holder acquire／release 计数正确；本地 output scope 不再按 WorkspaceKey 全撤销。
- [ ] binding release 幂等可确认、drop 不阻塞、cleanup 有 reserve／deadline；重建后的 delayed release
  不影响 replacement。不能继续依赖每次关闭物理 socket 收回未提交权威。
- [ ] 已接受 operation 的 pending／completed mappings 继续由 origin 有界保管，原 request handle／
  custody 可结算／查原结果，兄弟 binding 无权访问；binding drop 不等同 release_origin。
- [ ] grant 注册／撤销不明时保持 fail-closed；将可精确隔离故障局部化，安全兜底整连接关闭有 typed cause。
- [ ] Unix 唯一 reader 只做有界 routing，满 inbox／slow worker／result flush 不阻塞接收路径；
  QUIC 保留独立 stream reader／reset，全部由同一 link owner 管理，不引入跨流顺序假设。
- [ ] writer 提供 count／bytes 双限、按 flow 公平的 chunk scheduling、有 burst 上限的 control reserve；
  heartbeat／Consumed／input receipt／必要 cleanup 在 bulk 洪水中仍可前进。
- [ ] Unix 真实短写／超时／阻塞 shutdown 注入：只记录首因、关闭连接、所有 waiter 一次终结，
  不得重试帧；QUIC stream-local truncation／reset 不误杀其他流，原 mutation 保持 Unknown。
- [ ] subscription create-before-drop 的 aggregate quota／并发 replacement headroom 测试。

**退出条件：** A binding 满载／释放／resync／坏 lease 时，B 的观察、grants、输入／查询继续工作；
同 Workspace A 的未提交 close 被撤销，B 的准备／accepted close 不被误撤销。只有 connection
级错误或无法安全隔离的 custody 故障才扩大终止。

### G4 — 单 backend connection owner 与 registry

**主责：** client IPC owner／NSH typed binding，daemon registry seam。

- [ ] 扩展现有 BackendOwner／对齐 BackendLink；同认证 authority 的并发 acquire 共用一次 dial。
- [ ] control、Workspace RemoteBackend、Files／Git／editor 辅助 holder 不再自行建独立 business socket。
- [ ] backend 级 registry snapshot＋live owner；在现有 store registry authority lock 下原子注册，
  正常 mutate、captured removal、client-write refresh／部分失败、flush adoption 全覆盖；无任何
  Workspace worker 时 register／remove／membership 也能观测，不 acquire/open 全部 Workspace。
  阻止旧 workspace bootstrap 覆盖更高 registry revision；如支持外部 durable writer，由 backend
  producer refresh 同一 authority，不依赖前台 Workspace worker。
- [ ] 每 Workspace 保留独立 subscription cursor、resync／health，不合并 snapshot 或全局 revision。
- [ ] 单一 connection health／first-cause／LinkGeneration；显式 reconnect 重建观察，原 mutation 不 replay。
- [ ] profile identity pin、managed／attach-only、不同 rights 不静默合并；remote Unsupported 状态不被改成假在线。

**退出条件：** 至少 8 个并发 binding、2 个同 Workspace holder、control 和后台 terminal/editor
holder，在 PTY 数据承载外只产生一个 business physical connection；释放任一 holder 不关闭共享
link。重连后旧 generation 回调／释放不改变新状态。UI 仍只消费 typed state。

### G5 — PTY mux framing 与虚拟 IO

**主责：** protocol／transport seam、client／daemon IPC，wire grant/status 映射。

- [ ] 冻结非零 stream ID、open／redeem／ack／close／reset、数据／credit／metadata／input 路由与
  终态规则；channel 0 保留 control；ID 不复用，数量／bytes 在 allocation 前校验。
- [ ] 协商 capability／版本矩阵的 protocol codec 与握手测试，旧 peer 不能误读新 output channel。
- [ ] 用 memory/fake bearer 验证逻辑 reader/writer/cancel；cancel 一个流不 shutdown 连接。
- [ ] Unix 使用既有 header／binary frames，QUIC 保持同 connection 多流语义；共用上层 output seam，
  不把 remote/TLS 栈塞进本地 transport，不声称 Windows／remote 已交付。
- [ ] 拆出原 output serve 的 authorize／pump 状态机，不复制 PTY parser／input state machine。

**退出条件：** framing／limit／非法流／迟到帧／reset／短写矩阵通过；所有 authority 校验仍由
现有 daemon owner 决定，stream id 本身不提供 TerminalId 访问权。

### G6 — Unix PTY 单连接生产接入

**主责：** client output adapter、daemon connection／PTY pump、ui-terminal 承载无关回归。

- [ ] output attach 使用已有 grant／精确 binding，在共享 link 上开逻辑流；无第二 output socket。
- [ ] 接入 binary Data、parser-consumed credit、Gap／prelude、End 后 metadata、InputResult 的独立推进。
- [ ] output credit 为零时，输入 receipt／metadata／heartbeat／其他流仍正常；反向饱和也不死锁。
- [ ] A detach／Gap/reset／lease revoke 不破坏 B 的 parser、credit／input；origin EOF 撤销全部 observer
  但不停止 physical PTY；真实 teardown 后释放计数／credit。
- [ ] listener 旧 OutputBind 分类／UnixOutputConnector 第二连接路径按兼容门禁退场；新路径失败
  不 silent fallback，不重发可能已写入的输入。

**退出条件：** 真实 Unix daemon 上全部 RPC／订阅和多个 PTY input/output 共一个物理业务连接；
PTY 既有行为测试与饱和双向 mux 测试通过，尚不代表 native/performance 最终验收。

### G7 — 联合验收、默认切换与交接

**主责：** integration；必须同时记录 source revision、环境与实际命令结果。

- [ ] 真 daemon native history 场景：Windowed→向上分页→live handoff→source 更新→resync，
  release／reopen 后归约等价，没有假拼接、重复／丢行、旧页提交或后台偷偷拉页。
- [ ] 连接数：稳定态整个 client 对目标 daemon 只有 1 条业务物理连接，含全部 PTY；管理连接
  单独分类，旧 generation teardown 后 FD 回基线，无隐藏 fallback／重连风暴。
- [ ] 故障矩阵：局部 lag／resync、quota／cleanup 饱和、peer EOF、部分写、kill 隔离 daemon、
  daemon epoch 改变、休眠／恢复、迟到响应／cleanup、物理关闭中 acquired holder。
- [ ] proposed workload：8 Workspace binding＋8 PTY observer；持续 PTY output、64 KiB chunks 的
  大 history/query 与小 control RPC 同时运行；输入 receipt／metadata 在 output credit=0 时推进。
- [ ] proposed latency gate：同机器同 build 的 loaded 小 RPC／input receipt p99 相比原双通路基线
  不恶化超过 20%；另记录绝对值、实际吞吐和 fairness。无丢帧／死锁、无 heartbeat admission
  starvation，不把 missed Pong 误判成 daemon 死亡；G0 冻结测量窗口／分位数样本量。
- [ ] 至少 8 小时长稳，含 10000 次 attach／detach 与 acquire／release／resync 周期；active
  request、subscription、binding、stream、grant／file handles 收敛，queue／map／cleanup bytes
  保持显式上限；RSS 单独采样，不能只报 credit／encoded-cache 合格。
- [ ] 原生 NSH 的主 transcript 滚动／焦点／切 Workspace、terminal 输入与 resize／Gap／End 后状态；
  双宿主适用项分别记录，不能以 headless 单测冒充原生体验。
- [ ] 满足 scope 的全工作区检查；新增约束写回相关 crate README／contract／compatibility docs，
  原计划增加后续替代链接但保留历史记录。
- [ ] 切换默认路径并清理迁移开关／旧 socket owner；记录安全回退点。回退只恢复前一代码／协议
  版本并做显式兼容连接，不允许同一次运行自动重放 mutation 或双 owner 同时可写。

**退出条件：** 门禁逐项有证据；未测平台／remote／RSS 优化范围明确列为未验收，不以减少 socket
数替代稳定性、隔离、性能或内存结论。

## 3. 验证命令

### 每个实际代码编辑后的 scoped inner loop

```sh
cargo ck -p <affected-package>
cargo ckt -p <affected-package>   # only if tests changed
```

只检查受影响包；不要每次跑整个 workspace。文档计划本身不需要 Cargo build。

### 对应阶段的测试入口

```sh
# framing / transport / DTO
cargo nextest run -p octarium-protocol -p octarium-transport -p octarium-wire --lib --locked --offline

# client and daemon are different target kinds
cargo nextest run -p octarium-client --lib --locked --offline
cargo nextest run -p octarium-daemon --bin octarium-daemon --locked --offline

# only when affected, filter to the new/changed ownership and synchronization cases
cargo nextest run -p octarium-api -p octarium-service -p octarium-host -p octarium-store --lib --locked --offline
# public API sequence/admission/observer-drop/atomic bootstrap is an integration target, not --lib
cargo test -p octarium-api --test service_semantics --locked --offline -- --test-threads=1
cargo nextest run -p octarium-ui-sessions -p octarium-ui-message -p octarium-ui-terminal --lib --locked --offline

# new real-daemon cases live in existing public-seam client test modules;
# replace the filter with their registered nextest names after implementation
python3 scripts/test_client_daemon.py -- cargo nextest run -p octarium-client --lib --locked --offline -E 'test(single_connection)'
```

真实 daemon wrapper 只管理隔离 artifact／环境，不能连接、停止或污染用户正在使用的 daemon。
默认无参数 wrapper 仍引用已经退役的测试包，不作为本计划命令；不恢复旧包来凑通过。
上述 `single_connection` 是待新增场景的过滤约定，不是声称现有测试存在；0 tests 不算通过。
nextest 不运行 doctests，确有 doctest 改动时单独 `cargo test -p <package> --doc`。

### 最终交接／发布前

以根 [README](../../../README.md#验证) 当时的命令为准；当前是：

```sh
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked --offline
cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings
python3 scripts/test_client_daemon.py -- cargo test --workspace --all-targets --locked --offline -- --test-threads=1
```

失败记录完整 literal error 和所属阶段，不把 unrelated／既有失败描述成已修，也不以跳过失败
得到的计数声称 workspace 通过。所有 native／pressure／soak 测试另写环境与步骤，不能藏在
一次测试总数里。
