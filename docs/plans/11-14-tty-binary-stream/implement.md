# 实施顺序与门禁

状态：Unix本地协议替换已实现并通过macOS本机功能回归；性能与完整资源预算未验收。
本页是本计划唯一验收清单。Windows Named Pipe／remote QUIC adapter未实现，
未进行Windows验证；Linux原生验证也尚未进行。

## 当前实现检查点

- [x] protocol4/schema10、binary codec、Unix独立output连接已接入生产runtime。
- [x] grant一次兑换、transient不留秘密、序列防重、失败预留不消耗ID、撤销中live quota保留。
- [x] 有界inbox、按VT应用确认credit、gap reset、sync timeout与压力flush、EOF reply barrier。
- [x] 实链路覆盖credit耗尽、显式gap、退出尾部、detach、release/reacquire、控制断线、clean EOF。
- [x] macOS工作区check、clippy、格式及全量测试通过；末次wire新增测试38/38通过。
- [ ] 受控单终端刷屏的CPU／延迟／footprint对照，以及原生交互验收。
- [ ] 固定VT容量、内核缓存、全部copy的整体预算；单次reply上界证明；在途控制RPC即时取消。
- [ ] Linux原生、Windows、remote各自的平台门禁。
- [ ] rustqual回归清理：命令exit0但报告增加findings，不能记为质量门禁通过。

详细执行与失败复验见 [records.md](records.md)。下面S0–R2仍保留完整验收目标；
未勾选的组合项可能已有部分实现，不表示Unix功能尚未开始，也不由本检查点替代。

## 顺序

```text
S0 基线 + 冻结面评审
          ↓
S1 协议 + 有界内存合同测试
          ↓
S2 Unix daemon/client/runtime 端到端
          ↓
S3 Unix 性能与生命周期回归
          ├─ W0 Windows 平台前置 → W1 Named Pipe + ConPTY
          └─ R0 11-10 business 前置 → R1 QUIC output
                         W1 + R1 → R2 remote Windows daemon
```

W0/R0 可以在协议 seam 冻结后按独立 owner 提前推进；不得并发写同一目录／工作树。
shared Cargo、module exports、协议号和冻结契约由集成 owner 单写。
本计划不给未经授权的并行 agent 分配写任务。

## S0 — 基线与设计冻结

- [ ] 固定一个可重复的有限刷屏程序：plain、ANSI/style、UTF-8/宽字符、alt-screen、
  synchronized update、大 burst 后立即退出；禁止向用户正在运行的 terminal 擅自注入负载。
- [ ] 在0/1/4/16个 observer 下记录 CPU、应用/内核排队字节、allocation、footprint/RSS、
  idle wakeups、PTY→parser 与 input→echo p50/p95/p99；输出速率、终端大小、可见性和窗口数固定。
- [ ] 真窗口重现“一个终端持续刷输出导致整个 client 卡”，采集符号化主线程与线程栈。
  release profile 保留符号，构建／语料／测量指标全程一致；不要把线程采样次数当CPU百分比。
- [ ] 协议 owner 批准 protocol4/schema10、直接拒旧的兼容窗口例外、新kind、transient outcome；
  ALPN遵循冻结目标 `octarium`，同步 files.md 所列冻结文档，不绕开11-10变更流程。
- [ ] 冻结 output/input split、取消、receipt/drain barrier 签名与reply上界；批准同步压力flush
  对显示原子性的影响，测量不可抢占回放；冻结附带固定VT容量的总预算和attach admission锁序。
- [ ] 平台 owner 确认 Windows headless 与产品范围、remote backend composition seam。
  尚无冻结的抽取文件路径，作为 blocker 记录，先补 manifest 再开始该范围源码。

性能目标按基线冻结，不预先承诺某个加速倍数。安全、无损顺序和有界预算是硬门禁，
不能用“更快”豁免。采样未捕获刷屏时，只能报告未复现，不能宣布根因确认。

## S1 — 共享协议与 fake adapter

- [ ] 所有 Output* 帧有 roundtrip、长度／方向／整数溢出／未知 kind／版本拒绝测试。
- [ ] 最大 payload 在分配前限制；prelude/metadata/bind 有独立上限；秘密不进入 Debug/日志。
- [ ] 有界 fake lane 可模拟半包、阻塞 writer、credit 用尽、取消、EOF 与错误。
- [ ] 严格消费窗口：接收／出 inbox 不释放 credit，重复 ACK 不增加 credit。
- [ ] grant 签发、兑换、revoke 原子；不同主体／会话／租约 incarnation 无法兑换。
- [ ] transient重复请求、并发等待者、outcome查询、ledger淘汰后不泄票据、不重复签发；
  覆盖同ID改参、新ID+新seq重试、QUIC乱序/迟到、预留失败、executor拒绝/abandon，活跃
  origin的high-water不可因容量淘汰；所有失败是否消耗seq符合design.md事务规则。

## S2 — Unix 实链路与 parser 公平性

- [ ] 同 Unix listener 的第二连接先 classifier；普通 Hello 不丢首帧；output 不创建 origin。
- [ ] 注册 wake 与重查无竞态；append/exit/credit/metadata/revoke/disconnect 均能唤醒。
- [ ] parser不进行阻塞read/write/resize/close/ACK send；唯一I/O owner按有界FIFO发送输入
  与reply，慢控制链路不阻塞解析/取消，已接纳项保留真实receipt；reply满不能静默丢弃。
- [ ] 同步更新ACK不越过buffered bytes；128 KiB压力flush避免256 KiB credit耗尽后挡住ESU，
  deadline无后续输出仍可flush。统计2 MiB Vec固定容量、parser持有块/同步内容reservation。
- [ ] 小advance内部结束同步也可能整段回放；测最坏耗时和输入延迟，不把2 ms目标当硬保证。
- [ ] prelude 不计 cursor；UTF-8/CSI 跨帧正确；gap reset 不把 discarded bytes 伪装 consumed。
- [ ] EOF数据／stop_sync／reply drain barrier／final ACK／退出状态顺序正确，尾部不丢；
  reply预留覆盖prelude/advance/flush，超硬上限显式失败，关闭取消不静默丢完成结果。
- [ ] OutputEnd 后 metadata 更新可达，detach 后不会挂死 reader 或留下 metadata 轮询。
- [ ] release/retire/Drop、origin EOF、registry removal、重新 acquire、shutdown 均测试撤销；
  detach 不杀 PTY，显式 close 的旧语义不改变。
- [ ] 真实 daemon 子进程测试覆盖正常、慢读、超预算、退出 burst、半连接和并发终端。
  用临时独立 runtime/data/session 目录，子进程专用环境；Unix 路径短于平台 socket 限制。
  guard 始终 kill+wait，不连用户 daemon，不使用全局进程环境修改制造测试竞态。

## S3 — 性能 gate 与 Unix 范围交付

- [ ] 相同基线下证明 Data 不再经过 JSON byte array／通用请求 ledger，wire bytes与分配可解释。
- [ ] 慢 reader/解析器下内存稳定在预算加固定开销；repeat attach/detach 后回收 queue、grant、
  reader/writer、observer。统计总内核/QUIC缓存，不能只看 inbox 长度声称 RSS 有界。
- [ ] 单终端持续刷屏时输入延迟、主线程忙时与footprint对照可复验；若整体卡顿仍在，明确
  标记未解决，给出后续 painter/frame 阶段，不把 relay-only 通过写成用户症状消失。
- [ ] files/Git/control 并行、多个终端、公平调度、隐藏解析与导航保留语义不回退。
- [ ] 真窗口检查选择、复制、IME、宽字符、resize、退出显示。headless不覆盖这些。
- [ ] Unix 交付状态明确 macOS 与 Linux 的实际证据；没有 Linux 桌面宿主只报告 headless。

## W0/W1 — Windows 独立 gate

- [ ] 先跑 headless daemon/transport/bootstrap 的 Windows 依赖闭包，记录额外 blocker。
  不能仅让 Unix 源码不编译就宣称支持；依赖和新增文件先补 files.md。
- [ ] Named Pipe 身份、DACL、远端拒绝、名称抢占、跨用户／会话、partial IO、取消／timeout通过。
- [ ] store 单写者／重复启动、private runtime/token ACL、secure random 真实通过。
- [ ] ConPTY 默认 shell/cwd/env、Unicode、输入、Ctrl+C、resize、exit尾部、关闭进程树通过；
  output drain 和 pseudoconsole teardown 无死锁，无 orphan process。
- [ ] Windows 本地和 remote-only client 的平台注册均正确；未完成 daemon manager/NSH Windows
  宿主前，仅交付 headless relay，不能报告完整 client 平台完成。

Windows native runner 上至少运行：

```sh
cargo ck -p octarium-protocol -p octarium-wire -p octarium-bootstrap -p octarium-transport
cargo ck -p octarium-daemon
cargo ckt -p octarium-daemon
cargo nextest run -p octarium-daemon --test pty_output_windows
```

Windows client 门禁只有在平台 owner 交付宿主后添加并实际运行，不能用 macOS交叉check替代。

## R0/R1/R2 — Remote 独立 gate

- [ ] R0：11-10 task01/02/05/06 真实 business link、授权/allowlist、租约、epoch、
  reconnect owner 可用。生产身份部署路径还需03/04，不以测试证书替代 enrollment 验收。
- [ ] R1：OutputBind 在确切已认证 business connection 上；enrollment-only、错误主体、
  被撤销证书、旧 session/epoch 全部拒绝，reset 不影响别的 observer。
- [ ] 控制/request保留资源，多终端+bulk+慢output不会耗尽全部QUIC连接credit或stream slots。
- [ ] 注入0/50/150 ms RTT、带宽限制、丢包、断线／重连，记录吞吐与 input→echo 延迟。
  窗口调参有硬上限与预算证据，不宣称单一256 KiB适合所有网络。
- [ ] 恢复重新 acquire/attach，从有效 cursor 重放或显式 gap；不重放Unknown输入。
- [ ] remote Linux/macOS daemon与各可运行client分别验收；Windows client可先headless协议测试。
- [ ] R2：W1+R1后跑 remote Windows daemon 矩阵，不能由 remote Unix 成绩推断 ConPTY正确。
- [ ] 如果对外承诺跨daemon generation保活，另外要求task07通过：同一物理进程、cursor层次
  分离、任务托管/业务授权不混合；普通断线恢复不自动获得此能力。

只有 task05 创建 app 后才能运行相应命令：

```sh
cargo ck -p octarium-quic -p octarium-server -p octarium-client
cargo ckt -p octarium-quic -p octarium-server -p octarium-client
cargo nextest run -p octarium-quic --lib
cargo nextest run -p octarium-server --test pty_output
```

## 开发验证与交付

每次源码编辑仅检查受影响包，测试变化再 ckt；合并时才跑完整workspace：

```sh
cargo ck -p <affected-package>
cargo ckt -p <affected-package>
```

当前Unix测试入口如下；执行结果以records为准：

```sh
cargo nextest run -p octarium-protocol -p octarium-wire -p octarium-transport --lib
cargo nextest run -p octarium-ui-terminal --lib
cargo nextest run -p octarium-daemon --bin octarium-daemon
python3 scripts/test_client_daemon.py -- cargo nextest run -p octarium-client --lib -E 'test(ipc::pty::output::tests)'
cargo nextest run -p octarium-client --bin octarium-ui
```

如新增公开 rustdoc 示例，另跑 `cargo test -p <affected-package> --doc`，nextest不跑doctest。
完整交付前以根 README 为准，当前工作区命令为：

```sh
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked --offline
cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings
python3 scripts/test_client_daemon.py -- cargo test --workspace --all-targets --locked --offline -- --test-threads=1
rustqual . --no-fail --compare rustqual-baseline.json --fail-on-regression --fail-on-warnings
```

若 wrapper或退休target与当前源码不一致，记录实际blocker，由 owner 修复，不能删测试或把
未执行记为通过。各平台独立记录runner/构建/命令/结果；本轮只运行macOS本机门禁。
尚未创建独立daemon `--test pty_output` target，不把原设计命令当现存入口。
