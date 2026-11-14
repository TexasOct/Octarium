# 调研与交付记录

## 2026-11-14 — 设计提案

范围：只读源码／运行进程观察，新增计划与索引；**未修改业务源码，未实施优化**。
工作树已有大量其他改动，本轮未 reset、未提交、未恢复旧 GPUI，也未向用户终端注入测试命令。

### 用户症状与设计方向

用户明确症状为一个程序持续刷输出即可使整个 client 卡顿，同时关注高内存；随后要求
高效 TTY 转发设计、具体实施计划和所有改动文件，并补充 Windows 与 remote daemon 场景。

因此没有把多终端 retained 内存当作已确认根因，也没有只优化 Unix socket 后宣布完成。
本轮交付共享 binary output/parsed-credit 设计、三类 adapter、文件 manifest 和分平台门禁。
原生 painter/frame 的优化仍需按同一基线继续定位。

### 设计时核实的源码（实施前）

- `pty.read` 从 bounded replay 立即返回，不是 long poll；raw bytes 经 JSON 整数数组和通用结果。
- terminal 与 workspace 的其他业务共用 RemoteClient；Unix send 存在阻塞 write/flush，
  默认 Transport timeout/shutdown 不能当作可中断保证。
- replay 当前1 MiB，read至多64 KiB，write至多16 KiB；原有gap与prelude语义需保留。
- hidden terminal仍解析；frame/mailbox已有latest-only与可见帧控制，不重复列为新优化。
- vte 0.15.0同步更新可能接纳但未应用字节，因此credit不能在收包或advance返回时无条件确认；
  每parser同步Vec初始化申请2 MiB容量，timeout150 ms，clear不释放容量。stop_sync及advance
  内部同步回放不可抢占；本提案追加压力flush与固定容量预算，不能宣称2 ms硬实时公平性。
- 当前runtime还同步发送用户输入和terminal replies，reply缓冲满/closing存在丢回复路径；
  计划必须同时分离I/O owner与parser，并用有界FIFO、预留、取消和drain barrier替代。
- daemon ledger保留最多4096项完整JSON结果；新票据需要transient策略。现有ledger淘汰后
  没有high-water防重复执行，本提案新增attach专用序列admission，不能当作已有保证。
- Windows存在无条件Unix依赖；portable-pty本身跨平台不代表调用代码已经支持ConPTY。
- QUIC已有transport切片，但新remote server和client business link尚未创建；
  TLS可选客户端认证不代表enrollment连接有business权限。

### 运行观察：不是根因结论

曾对运行中的 release client PID 63438 做只读采样：

- 5秒sample记录physical footprint约946.5 MiB、peak约1.2 GiB；Rust release symbols被strip，
  未捕获可归因于terminal painter的明确栈，不能据此确定主线程瓶颈。
- vmmap一次记录footprint约912 MiB、peak约1.2 GiB，Malloc Small resident约790.8 MiB、
  dirty约713.9 MiB。大虚拟地址空间主要为未驻留guard，不等于同量内存使用。
- 后续10秒sample前后CPU约140.1%→168.3%、RSS约1434656→1434720 KiB；
  没有确认这段恰逢受控刷屏复现，不能推断增长率、泄漏或优化收益。
- RSS、physical footprint和共享页resident口径不同，不混作一个指标。

本机临时诊断产物（非仓库验收附件、跨机器不可用）：

- `/tmp/octarium-client-terminal-perf.sample.txt`
- `/tmp/octarium-client-terminal-perf.sample-status.txt`
- `/tmp/octarium-client-terminal-perf.vmmap.txt`
- `/tmp/octarium-client-output-stall.sample.txt`
- `/tmp/octarium-client-output-stall.sample-status.txt`

下一次性能测试须在固定符号化构建和刷屏语料上建立正式基线；没有加速倍数承诺。

### 文档交付与验证

本目录六份文档，加活动计划／当前状态／代码索引入口；冻结契约和描述当前行为的规范
仍未提前改写。`files.md` 明确现存修改、新增文件、未来remote文件与外部平台前置。

本次未运行Cargo、nextest或原生性能回归：没有源码改动，未来测试target尚未创建。
已完成的文档检查：

- 六份新文档和五份索引共277个本地相对链接目标存在性检查：通过。
- manifest中118条路径记录的现存／新增／未来分类检查：通过；不表示外部前置已实现。
- 六份新文档的行尾空白、不可见字符检查：通过。
- 五份现有索引的 scoped `git diff --check`：通过。

这些检查只证明文档链接／路径与格式，不代表源码可编译、协议安全或性能改善。

### Windows 传输选型确认

讨论过 Windows 本地复用 loopback QUIC 的替代方案后，用户确认本地仍采用 Named Pipe。
保持当前设计与 manifest：Windows 本地控制 RPC 和独立 TTY output 均使用 Named Pipe；
连接 remote daemon 使用 QUIC，包括 remote Windows daemon。

Named Pipe 可利用本地 ACL，并避免本地 IPC 的 UDP 端口和 TLS 身份发现管理；代价是维护
独立 adapter。此选择不代表已有性能比较，也不改变 ConPTY 与业务传输分层。此前本地 QUIC
建议不再作为本计划实施方向；共享二进制协议、预算与消费确认设计保持不变。

### 设计阶段待决项（历史）

设计阶段曾要求冻结面版本、兼容窗口、预算及平台owner确认。随后用户要求开始本地协议
替换、Unix优先、Windows暂不验证；下面记录实际实现与尚未通过的验收，不把启动指令
写成所有平台或性能目标已验收。

## 2026-11-14 — Unix本地协议替换

### 实现范围

- 生产终端输出不再轮询JSON `pty.read`：控制RPC签发grant，同一Unix地址的独立连接
  传输raw Data；input/resize/close保留控制RPC。旧read只留诊断，不自动fallback。
- protocol/min4/4、ALPN `octarium`、wire schema/min10/10，新增frames14–21。
  与旧版直接不兼容，client与daemon必须成套升级；没有替换或重启用户正在运行的进程。
- 一次性grant、10秒TTL、origin/workspace/service/epoch约束；transient原始响应不进入
  结果缓存，重复ID拒绝、origin生命周期内保留非秘密tombstone；拒绝预留不烧ID/seq。
- observer窗口256 KiB；每origin96、全局128个grant/live stream，撤销中的pump到实际退出
  才归还名额。32 MiB是最大未解析credit，不是进程RSS或全部缓冲预算。
- parser与控制writer拆分、事件wake、4 KiB解析子块；sync pending达128 KiB主动flush，
  保留150 ms timeout。只有已应用VT字节确认credit，gap丢弃不伪造消费。
- reply FIFO满则保留回复、等writer腾位；已解析credit和sync deadline不被等待挡住。
  EOF先flush与reply barrier，再退出；clean输出EOF不清除已验证尾部。
- release/retire/Drop、控制断线、本地失效、shutdown都撤销output；旧opener不跟随新lease
  复活。detach不关闭物理PTY；Unknown输入不重放。
- 实际改动文件见 [files.md](files.md) 首节；Windows Named Pipe和remote QUIC均未实现。

### 验证结果

runner：本机macOS/aarch64；真实daemon使用独立临时socket/data/session、`/bin/sh`，
测试不连用户daemon、不向用户terminal注入命令。没有Windows或Linux原生结果。

| 检查 | 结果 |
| --- | --- |
| 受影响包cargo ck/ckt | 通过 |
| protocol/wire/transport/quic/ui-terminal lib nextest | 166/166通过（随后wire又新增2项，单包38/38通过） |
| daemon binary nextest | 48/48通过 |
| client lib `ipc::pty::output::tests`，wrapper启动真实daemon | 5/5通过 |
| workspace check `--all-targets --locked --offline` | 通过 |
| workspace clippy `--all-targets --all-features --locked --offline -- -D warnings` | 通过 |
| `cargo fmt --all -- --check` | 通过 |
| wrapper + workspace cargo test `--all-targets --locked --offline -- --test-threads=1` | 58个suite，2780通过、11 ignored、0失败 |
| rustqual compare | 命令exit0，但报告回归，不算质量门禁通过 |

全量测试记录之后仅添加了wire的2个合同测试，无生产行为改动；这2项随38项wire测试通过。
最后再次运行workspace check、clippy与格式检查均通过。文档检查覆盖11份计划／索引、
286个相对链接及实际文件manifest，均通过；scoped `git diff --check`通过。

失败与复验保留：

- 首次受影响包并行nextest：464项中463通过，terminal navigation在30秒等待处超时。
  单独复验通过（约4.98秒），随后串行全量workspace测试通过；未放宽timeout或删测试。
  并发时的偶发导航超时原因尚未确认。
- 首次workspace测试命令在240秒tool timeout处结束，未出现断言失败；延长命令期限后
  完整运行约463秒通过，不能把第一次timeout写成通过。
- rustqual对工作树的比较：findings4361→4491（+130），IOSP violations1067→1101（+34）。
  `--no-fail`下exit0不等于无回归；工作树还包含其他任务改动，未改baseline或增加suppression。

本机日志：`/tmp/tty-stream-client-tests.log`、`/tmp/tty-stream-scoped-tests.log`、
`/tmp/tty-workspace-tests-retry.log`、`/tmp/tty-final-nextest.log`、
`/tmp/tty-navigation-test.log`、`/tmp/tty-workspace-clippy.log`、
`/tmp/tty-stream-workspace-check.log`、`/tmp/tty-final-fmt.log`、`/tmp/tty-rustqual.log`。
这些是本机临时产物，不是跨机器验收附件。

### 尚未完成的验收与边界

- 没有受控刷屏前后CPU、input→echo、主线程忙时、footprint对照；不宣称整体卡顿或高内存
  已解决。未修改native painter/frame/scrollback。
- 每parser的vte同步Vec仍有2 MiB固定容量；完整动态分配、内核缓冲与总固定预算未落实，
  32 MiB credit不能替代RSS上限。4 KiB子块不构成2 ms硬实时保证。
- 超64 KiB reply缓冲显式失败，不丢回复继续；单次回复上界证明与预留仍未完成。
- 控制Unix写有2秒timeout；在途RPC仍受原130秒结果期限约束，关闭deadline可返回
  JoinPending，未实现任意阻塞RPC的即时取消。
- Linux原生、Windows Named Pipe/ConPTY、remote business/QUIC output均需独立实施或验证；
  remote共享backend seam、Windows产品宿主／manager仍由各前置owner交付。
