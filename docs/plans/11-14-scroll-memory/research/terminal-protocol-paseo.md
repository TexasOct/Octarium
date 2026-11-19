# Terminal 协议调研：借鉴 Paseo 的中继，但不直接替换现有终端

**日期：2026-11-15。状态：仅调研／候选设计，未做生产代码适配，未运行原生复现或性能 A/B。**

问题：复制、拖选、粘贴等操作仍可能触发 terminal 输入队列满。希望参考 Paseo 的远程机器终端中继，判断 Octarium 应如何改造渲染和交互协议。本次检查的是当前工作树，不代表正在运行的二进制；工作树还有其他并行修改。

## 1. 结论

优先调整**交互分类、排队和回执语义**，再按测量结果增加二进制输入流；不建议首先更换渲染器或把 emulator 搬到 daemon。

1. **本地选择／Copy／视口操作不要排在 PTY 写入回执之后。** 目前 Select 本身不写 PTY，却与 Paste、Key、远程 Mouse 共用 host 串行执行路径。连续 Select 没有端点去重或尾部合并；慢写入期间能积压无须远程执行的事件。
2. **保留已有二进制输出和 parser credit。** Octarium 已经将原始 PTY 输出与 JSON RPC 分离，且只有解析消费后才归还字节额度。这不是需要从 Paseo 重做的部分。
3. **输入改为有界字节流，而不是单纯放大事件队列。** 先优化现有 RPC 路径；下一阶段可增加带授权、序号、字节 credit 和明确 ACK 层级的二进制输入 lane，减少大粘贴的逐块 RPC 往返。
4. **Paseo 的快照追赶不能直接照搬。** 它的 worker 持有权威 headless xterm；Octarium 的 emulator 在客户端，现有 gap prelude 只是协议／模式状态，不是完整屏幕快照。丢弃原始输出再继续解析不等价于恢复终端。

这能解释一种可信的积压机制，**尚不能确认用户这一次“复制打满”的实际触发链**。尤其要区分拖选、系统 Copy、Ctrl+C、Paste 和程序启用 mouse tracking 后的拖动。

## 2. 当前实现：哪些地方已经有边界，哪些地方仍耦合

### 2.1 Copy、拖选和 Paste 不是同一种输入

| 操作 | 当前可证实路径 | 是否写 PTY |
| --- | --- | --- |
| 普通左键拖选，或 Shift 绕过 mouse tracking | 原生 Select → host worker → emulator selection | 否，但占用 host 普通命令槽 |
| 程序启用 mouse tracking 的捕获拖动 | Mouse → 协议编码 → write_pointer | 可能写，必须保留 press/release custody |
| macOS Cmd+C | 交给 superclass／原生快捷键链 | 检查的路径没有证明它写 PTY，也没有证明系统 Copy 已成功 |
| Ctrl+C，无 IME composition | Key → 编码为 `0x03` → PTY | 是；不是 Copy，也不是客户端直接发 signal |
| Cmd+V／Paste | 读取剪贴板 → Paste → bracketed-paste 编码 → 分块写入 | 是 |

依据：`crates/ui/ui-terminal/src/view/platform.rs:319–357`、`crates/ui/ui-terminal/src/view/platform.rs:530–642`、`crates/ui/ui-terminal/src/view/platform.rs:696–718`、`crates/ui/ui-terminal/src/view/host.rs:877–954`、`crates/ui/ui-terminal/src/view/host.rs:1009–1063`、`crates/ui/ui-terminal/src/controller/runtime.rs:455–468`、`crates/ui/ui-terminal/src/input_protocol.rs:151–165`。

当前 native Command 枚举没有 Copy 查询；本次没有找到终端 selection → 系统剪贴板的完整已验证链。因此不能将“未找到专用 handler”写成“系统一定不能 Copy”，更不能认定 Copy 会把文本写入 PTY。后续原生复现必须记录 responder/action 路由。

### 2.2 host worker 存在队头阻塞，但不是 UI 线程等待满队列

- host 命令容量 `64`，普通事件到 `63` 就拒绝，最后一个槽保护原捕获 stroke 的 release。
- 只有相容的相邻 Wheel 尾部能合并；Select 没有端点去重或尾部合并。通用 sequence 去重不能减少内容相同、sequence 不同的拖动事件。
- 单 host worker 等待原操作回执；本地 Select 会排在前面的远程写入之后。
- runtime 写入队列另有 `8` 个槽；满时 `try_send` 拒绝，不是以阻塞 UI 的方式等待空间。后台 control worker 的阻塞 RPC 会降低消费速率。

依据：`crates/ui/ui-terminal/src/view/host.rs:42–44`、`crates/ui/ui-terminal/src/view/host.rs:454–548`、`crates/ui/ui-terminal/src/view/host.rs:817–858`、`crates/ui/ui-terminal/src/view/host.rs:1112–1124`、`crates/ui/ui-terminal/src/controller/runtime.rs:37–65`、`crates/ui/ui-terminal/src/controller/runtime.rs:97–155`。

既有[队列压力记录](../terminal-queue-pressure.md)中的受控实验表明，临时从 64 扩到 256 只推迟拒绝，不能提高持续吞吐；该实验不是这次原生 Copy 故障的复现。不要再以增大队列作为主要修复。

### 2.3 大粘贴是有界的，但会长时间占用串行执行路径

- Text／Paste 原始 UTF-8 上限各 `1 MiB`，拒绝超限编辑，不应部分接纳超限源事件。
- host 将编码后的输入按 `16 KiB` 提交，每块等待原回执后再提交下一块。
- CRLF／CR 会规范化；bracketed paste 增加 12 bytes。无规范化缩减的 1 MiB 文本因此可能产生 **65 次写入**，而不是恰好 64 次。
- 这是逐块执行，不是一次往队列塞 65 个事件；问题是 worker 占用时间与逐块 RPC 成本。
- native Event 仍经 JSON；`WirePtyWrite.bytes: Vec<u8>` 也通过普通 JSON RPC 表达，属于字节数字数组，不是 base64。PTY 输出则已经是另一条二进制连接。

依据：`crates/ui/ui-terminal/src/view/protocol.rs:19–24`、`crates/ui/ui-terminal/src/input_protocol.rs:187–195`、`crates/ui/ui-terminal/src/view/host.rs:1112–1124`、`crates/ui/ui-terminal/src/view/platform.rs:138–143`、`crates/wire/src/pty.rs:244–248`、`apps/octarium-client/src/ipc/pty.rs:293–315`。

### 2.4 当前写入成功不等于程序已消费

现有 `Pty::write` 的契约是 **queued once，never replayed**。客户端收到成功时，daemon 已接纳进有界队列；不保证字节已经写到内核 PTY，更不保证 shell／agent 已读取。

daemon worker 还有独立 `1 MiB` pending-byte 预算，之后通过 `writer.write` 逐步排空。当前没有对外暴露逐输入的实际 write cursor；resize 的处理也不能被当作“之前所有 pending bytes 已写完”的屏障。

依据：`crates/ui/ui-terminal/src/pty.rs:65–66`、`crates/ui/ui-terminal/src/controller/runtime.rs:97–101`、`apps/octarium-daemon/src/backend/pty.rs:367–416`、`apps/octarium-daemon/src/backend/pty.rs:817–870`。

操作回执／RequestId 不等于跨重连永久 exactly-once。现有 Unknown outcome 不允许自动重放；新协议也必须保留这一边界，不能将 socket send 成功改名为“执行完成”。

### 2.5 输出和显示帧已经是不同的协议

- 原始输出：单次授权的独立二进制连接；`Data` 带 generation、连续 offset、raw bytes。窗口 `256 KiB`，Data 最大 `64 KiB`，当前 server 读取块不超过 `16 KiB`。
- `Consumed{generation,next}` 在 parser 消费后返还额度，尚在 synchronized-update 缓冲中的字节不算已消费。收到 socket 数据、出队和画面呈现都不是这个 ACK。
- gap 明确换 generation、重置 parser，并从 retained tail 恢复；`replay_prelude` 不推进 cursor，也不是完整 screen/history 恢复。
- 显示：进程内 revocable mailbox 共享最新不可变 typed `Arc` frame；NSH JSON prop 只有 `{mount, sequence, generation}`。目前是完整帧，不是逐 cell JSON。
- 最新完整显示帧可以覆盖旧帧；原始 VT 字节不能用同样方式随意覆盖。

依据：[ui-terminal README](../../../../crates/ui/ui-terminal/README.md)、[protocol README](../../../../crates/protocol/README.md)、`crates/protocol/src/pty_output.rs:10–17`、`apps/octarium-client/src/ipc/pty/output.rs:206–274`、`apps/octarium-client/src/ipc/pty/output.rs:458–484`、`apps/octarium-daemon/src/ipc/pty_output.rs:96–111`、`apps/octarium-daemon/src/ipc/pty_output.rs:192–277`、`crates/ui/ui-terminal/src/controller/runtime.rs:844–889`。

## 3. Paseo 实际做了什么

外部源码固定到 commit **`1c175b36b3cdf139c048b6eba8101e170282e0df`**，提交时间 `2026-11-15T14:51:37Z`。以下引用不依赖会变化的 main。

### 3.1 有价值的中继分层

Paseo 的输出路径是：

```text
PTY → 独立 worker/headless xterm
    → worker output coalescer → 本地 framed socket
    → daemon 的每订阅 coalescer → terminal binary frames
    → 远端客户端 emulator
```

- terminal binary header 是 `[opcode:uint8, slot:uint8]`，其后是 raw bytes；resize／replay metadata 等控制载荷另有 JSON 结构。这个二字节 codec 本身没有 seq／ACK／credit，不能据此声称整个系统没有压力控制。[P1]
- coalescer 使用 leading + trailing：空闲后的首块同步立即发，持续突发再通过默认 `5 ms` 尾部 timer 合并。非输出边界先 flush，避免快照／退出等越过已有输出。[P2][P3][P4]
- `5 ms` 不是所有输入都延迟 5 ms；源码也不意味着所有消息严格至多每 5 ms 一条。leading、手动 flush 和非输出屏障都要纳入理解。[P3][P4]

### 3.2 慢客户端不是无限堆积

- 文档规定：累计超过 `256 KiB` 输出后，只有 transport 已排队超过 `4 MiB`，或拿不到压力读数，才进入 snapshot catch-up；健康客户端持续 streaming，不因每输出 256 KiB 固定重建快照。[P2]
- 压力恢复最多最近 `500` 行 history 加 screen，保留更小显式需求（包括 0）；不更改订阅原有历史需求，后续 reconnect 按原配置恢复。[P2][P5]
- worker 持有权威 headless xterm，默认保留 `10,000` history 加 screen，不保留无限 lifetime byte log。replay 按 begin/data/end 发送、data 不超过 `64 KiB`，靠快照 revision/cut 与有界 live tail 衔接。[P6]
- worker socket 与单 replay live tail 有 `4 MiB` 边界；当前通用 physical socket helper 上限是 `64 MiB`，不是历史 PR 中的 8 MiB。这些数字处在不同层，不能照抄为 Octarium 每终端预算。[P6][P7]
- chunked replay 仍会先生成完整 ANSI string／UTF-8 bytes；分块不等于消除了快照构造峰值。[P2]

### 3.3 不能从 Paseo 推导的保证

- terminal-session-controller 对 Input 做 slot/source 检查后交给 session；该链没有提供“目标程序已消费”的 ACK。[P8]
- socket send callback／Promise 完成不等于 PTY 已写入或程序已执行。[P7]
- coalescer 本身不是字节预算：仅移植 timer + concat 而不移植外层限制，会产生新的积压。[P3]
- source-owned size 更新可作为参考，但 writer／resize ownership、重连再授权都要显式设计，不能靠短 slot ID 当稳定身份。[P8][P9]
- 文档中的 echo／browser benchmark 是 Paseo 特定环境的观测，不是本项目可获得的性能承诺；本次没有复跑这些基准。[P2]

## 4. 适合 Octarium 的候选协议

这是分阶段设计，不要求一次迁移所有 lane，也不意味着每条 lane 都要新建 socket。

### 4.1 先分清三类操作

```text
原生事件／IME
  ├─ local lane: selection / Copy / viewport
  │    → 同一个客户端 emulator 的本地状态或不可变快照
  ├─ ordered PTY input lane: Key / Text / Paste / remote Mouse / VT replies
  │    → 有界 bytes + admission/write progress
  └─ control lane: writer lease / geometry / resize / close / recovery
       → 明确的因果屏障和原始回执

PTY output → 现有 binary output + parser credit → emulator
emulator → 最新完整 render frame → native paint
```

local lane 不能在 UI 线程长时间持有 parser 锁，也不能复制一份独立的 selection 真相。目标是解除对**远程写入完成**的等待，而不是取消 emulator 的线程安全与顺序约束。

#### Selection／Copy

- 原生同一 cell、同一选择端点、同一模式的重复 motion 尽早去重。
- 只合并相邻、同 mount/generation/geometry、同手势／模式且尚未执行的可替代 Select；保留 drag origin、最终端点和 block 语义。
- Copy 是独立本地查询：携带明确 selection revision，先在本地落实到该 revision，再取不可变选中文本并写系统剪贴板。不能绕过尚未应用的选择，也不必等待此前 Paste 的网络回执。
- Copy 结果需要大小上限；应用前再次验证原用户动作、mount／焦点与请求有效性，取消或过期不能在切换终端后覆盖剪贴板。
- 系统 Cmd+C、编辑菜单 Copy、Ctrl+C 必须区分；OSC 52／程序请求不能借用用户 Copy 的权限。
- 不把 tracking Mouse 当 Select 合并；不得跨 press/release、模式改变、geometry、Copy barrier、epoch／Resume 边界合并。

这些是候选设计，尚未实现终端 Copy handler 或改变系统 responder。

### 4.2 二进制输入流：借鉴 relay，但定义更严格的回执

建议先通过 feature negotiation 引入候选 `pty.binary_input.v1`，名称和 schema 最终在实施时确定；不硬编码下一版本号，不在不支持的 peer 上静默退回不同交付语义。

| 消息／事实 | 候选含义 |
| --- | --- |
| `InputBind` / `InputReady` | 使用短期、可撤销、一次兑换的 grant；绑定已 acquire workspace、service incarnation、terminal、writer 身份与 input epoch。输出 grant 不自动授予写权限 |
| `InputData(epoch, offset, bytes)` | 原始字节，单调连续 offset；初期可沿用 `16 KiB` chunk 作为实验起点，不把它当最终最优值 |
| `Accepted(next)` | daemon 已接纳到有界队列的累计 cursor；不是程序消费，也不能立即假装这些 bytes 不占预算 |
| `WrittenToPty(next)` | 对应字节已由实际 `write` 返回计入累计 cursor；可以释放本层 pending-byte credit，仍不代表 shell 已读取／执行 |
| `InputWindow` | 限制所有已接纳但未释放的 bytes；同时限制事件数、单操作源缓冲和跨终端总预算，避免把积压搬到下一层 |
| `InputClosed` / Unknown | 分别表达确定拒绝、已知接纳前缀和不确定区间；Unknown 不自动重发，epoch 改变不等于获准重放 |

- 用有界 pipelining 代替每个 16 KiB chunk 的同步 RPC 往返；credit 来自实际下游进展，而非网络收包。
- 保留 terminal identity、mount／generation fences 与原始操作 custody；slot 只是短期路由，不是持久身份。
- writer 的共享／独占策略要沿用产品授权规则，显式协商；不要直接采用“最后连接覆盖前一个 writer”。
- 原始用户 Key、IME commit、Paste 和 VT replies 仍经**一个最终有序 writer**。可合并相邻字节的 transport frame，但不改变字节顺序或丢掉操作边界。
- resize 的“已接纳”和“已生效”分开。坐标相关操作引用已确认 geometry；control 不可为了响应快而越过其必要写入屏障。
- Close／release／原操作结果观测应有独立控制进展，不能被 byte credit 饿死；但优先处理 Close 不允许把 Unknown 的原始输入伪装成未执行。

### 4.3 Paste 是一个有界操作，不是可重试的散块

- `PasteBegin` 在当前模式下编码，固定 bracketed-paste 语义，检查源和编码后大小，并为完整有界操作保留本地 admission 预算。
- 接纳后再按 credit 流式发 `PasteData`，最后 `PasteEnd`；实际 transport 接纳进度单独记账，不能谎称远端一开始就原子接纳了整段。
- begin/data/end 的字节不能被后来的 Key、其他 Paste 或 VT reply 插进 bracketed payload。VT replies 的 staging 和长粘贴等待仍须有界、可观测，不绕过 writer 顺序。
- 超限源操作整体拒绝；执行中断则报告已知前缀／Unknown，**不重放整段**。PTY 不支持回滚，不能承诺 all-or-nothing 执行。
- 平台编辑、host source、encoded bytes 和 daemon pending 的多份驻留都要计入预算；只限制在途网络帧不足以限制内存。

### 4.4 渲染协议暂时保留完整 latest-only frame

现在没有理由为了“输入队列满”先把已有 typed frame 改回 raw VT 中继或逐 cell JSON。

若性能采样证明 capture／paint 才是主瓶颈，可另做行级复用、damage 与字形缓存；参见[渲染器调研](terminal-renderer-alternatives.md)。只有确需跨进程／远程 grid 传输时，再评估 `FullFrame(seq)` / `Delta(base_seq, seq, damage)`。

Delta 必须验证 base；丢帧／缺 base 时请求 full resync，不能将有依赖的 delta 放进现有 latest-only mailbox 后随意覆盖。parser cursor、render seq、presented seq 和 input epoch 必须分开。

## 5. 暂不采用 Paseo 的哪些部分

| 不直接采用 | 原因 |
| --- | --- |
| 慢客户端丢 raw output 后发 ANSI snapshot | 当前 daemon 没有完整权威 emulator；现有 prelude 无法替代 screen/history |
| 仅 opcode + 8-bit slot 的最小格式作为全部协议 | 不足以替代现有 service/workspace 授权、epoch、cursor、Unknown custody |
| 固定照抄 5 ms／4 MiB／64 MiB | 场景和层级不同；需要本机／远程、单终端／多终端独立预算 |
| 只加 timer coalescing 或把 host queue 扩到 256 | 不改变持续消费速率，可能扩大源缓冲、concat 与排队内存 |
| 先把 emulator 搬到 daemon 或改 GPU renderer | 生命周期、IME、选择、快照 fidelity 的改动很大，不能直接解决本地事件排在远程回执后的问题 |

未来确有多设备远程终端需求时，可以独立设计 daemon authoritative state + snapshot cut/revision + bounded live tail + mode/size restoration。届时须验证 ANSI、alternate screen、scrollback、宽字符、颜色和输入模式的恢复 fidelity；不是本轮交互解耦的前置条件。

## 6. 改造顺序和验收

### 阶段 A：先定位与拆本地路径

1. 在原生窗口分别复现：只拖选、Cmd+C、菜单 Copy、Ctrl+C、Cmd+V；分别启闭 mouse tracking，分别测试本地与慢远程链路。
2. 采集内容脱敏的计数／耗时：事件 kind、host queued、Select 合并／拒绝数、runtime input depth、encoded bytes、RPC 等待、daemon admitted/written bytes、原始 receipt 状态。禁止记录剪贴板、键入文本或终端输出。
3. 实现相容事件去重／有界尾部替换，并使本地 selection／Copy 不依赖远程写入回执。保留 stroke release、geometry ACK、IME、mount/epoch、paused/Resume fences。
4. 复用[既有队列压力实验](../terminal-queue-pressure.md)，增加慢写入期间拖选 + Copy：验证选择最终端点正确、复制的是同一 revision、不产生 PTY bytes，也不影响已有输入的原始回执。

### 阶段 B：需要时改 binary input

- A/B 比较现有 RPC 与有界 binary pipelining：1 byte 交互、连续 IME 提交、1 MiB bracketed paste、持续输出并发输入、多终端、公平性、慢／断链 daemon。
- 记录 p50/p95/p99 queue wait、RPC／flush 次数、admitted/written/present 延迟、reject 数、峰值 buffered bytes、RSS／CPU。先形成基线，再设阈值；不借用 Paseo benchmark 数字当验收线。
- 故障注入覆盖部分写、断链、超时 Unknown、过期 grant、旧 epoch、重复 offset、关闭、resize 与捕获 release；验证**未重放、未越权、未打乱字节**。
- 保留现有 output parsed-credit、sync pressure/deadline 和 EOF replies-drain 测试，避免输入改造造成双向死锁。

### 阶段 C：独立验证绘制与菜单命中

输入协议吞吐提升不代表 AppKit paint 变快，也不代表“菜单可见但不能交互”已修好。后者仍须独立记录 overlay/native hit test、occlusion、focus 与事件接收者；参见[渲染器／命中调研](terminal-renderer-alternatives.md)。

**本轮产物只有调研文档与索引；未更改生产协议、队列容量、Copy 行为、渲染器或输入授权。**

## 7. Paseo 一手来源

- [P1：terminal binary codec](https://github.com/getpaseo/paseo/blob/1c175b36b3cdf139c048b6eba8101e170282e0df/packages/protocol/src/binary-frames/terminal.ts)
- [P2：terminal performance / backpressure policy](https://github.com/getpaseo/paseo/blob/1c175b36b3cdf139c048b6eba8101e170282e0df/docs/terminal-performance.md)
- [P3：output coalescer](https://github.com/getpaseo/paseo/blob/1c175b36b3cdf139c048b6eba8101e170282e0df/packages/server/src/terminal/terminal-output-coalescer.ts)
- [P4：coalescer tests](https://github.com/getpaseo/paseo/blob/1c175b36b3cdf139c048b6eba8101e170282e0df/packages/server/src/terminal/terminal-output-coalescer.test.ts)
- [P5：restore policy constants](https://github.com/getpaseo/paseo/blob/1c175b36b3cdf139c048b6eba8101e170282e0df/packages/server/src/terminal/terminal-restore.ts)
- [P6：terminal worker ownership / replay](https://github.com/getpaseo/paseo/blob/1c175b36b3cdf139c048b6eba8101e170282e0df/docs/terminal-worker.md)
- [P7：bounded physical socket helper](https://github.com/getpaseo/paseo/blob/1c175b36b3cdf139c048b6eba8101e170282e0df/packages/server/src/server/websocket/physical-socket.ts)
- [P8：terminal session controller](https://github.com/getpaseo/paseo/blob/1c175b36b3cdf139c048b6eba8101e170282e0df/packages/server/src/terminal/terminal-session-controller.ts)
- [P9：terminal size ownership](https://github.com/getpaseo/paseo/blob/1c175b36b3cdf139c048b6eba8101e170282e0df/packages/server/src/terminal/terminal-size-ownership.ts)
