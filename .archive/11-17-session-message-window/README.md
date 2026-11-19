# Session message stream

**归档状态：已被替代，未整体验收。** 按用户决定停止维护本计划；审查发现与未完成的 P2 统一转入[会话历史窗口与消息流增量](../../docs/plans/11-19-session-history-stream/README.md)。本目录保留原设计与证据，已合入的实现不回退。以下状态、命令和路径为归档前记录。

截至 2026-11-19，P1 已通过生产 FIFO 超限保留正文与历史回执冲突保留原条目的回归。归档时 B5 仍待验收，P2 `StreamDelta` 尚未交付。

## 当前范围（2026-11-17）

本计划只负责 **session message stream**：

1. Pi/runtime 事件接收，producer、stream epoch 与 native entry 身份的区分。
2. domain/service 的流式状态合并、未提交内容 custody，以及
   `Streaming → EndedAwaitingCanonical → Committed` 交接。
3. daemon／wire／client 的字段补丁、增量传输、revision 校验与缺口恢复。
4. 消息行及 Markdown 的增量展示，保留原始 Copy、工具次序和稳定显示身份。
5. 直接受 stream 更新影响的阅读窗口行为：follow、锚点、历史范围恢复，
   以及离开尾端阅读时不重投影历史、不抢滚动。

会话列表及其搜索、摘要、未读／读游标、Index／Focus 观察分级、跨工作区导航
已从本计划删除，不是待恢复阶段，也不是消息流的前置依赖。独立的宿主、草稿、
Dock 和导航产品改造不在本计划内；只保留消息流更新不得破坏既有行为的回归门禁。

- [消息流身份、canonical/live 所有权与阅读窗口](design.md)
- [消息流接收、状态合并与增量传输](conversation-streaming.md)
- [实施顺序与测试门禁](implement.md)
- [历史窗口与 daemon 订阅日志方案](logging.md)
- [调研、真实 Pi 观察与已执行证据](records.md)

## 下一批

Pi 的 `AccountedPoll` 已通过多 agent 包装层接入 `RuntimeService`，服务测试 210／210
通过。Pi 原始轮询报告实际因字节额度不足而留在队首的记录计费量，包装层将该信号
传给服务。仅超过本轮剩余额度时继续调度；已证实超过整轮额度时，暂停已显式启用的
计费轮询，保留原记录并等待重新配置。真实离线 Pi 子进程回归覆盖暂停、按原顺序恢复
交付、工具事件成对保留和显式停止回执。目录运行时若延迟构造了不支持计费轮询的
adapter，会在消费任何子队列前返回 `Unsupported`，不回退到普通或仅计数轮询。
服务端另有回归确认：已关联的历史 RPC 回执不会越过受阻正文，空出额度后按原序处理一次。
自然退出的 FIFO 顺序及持续受阻时控制回执的可达范围仍是生产启用门禁。
服务端回归已证明：历史回执即使关联正确、producer 和完整正文也吻合，缺少独立
持久化证据仍会保留 live 正文及其预算占用。晚到历史回归已验证：最后一次读取为空后，
静默结算和后续启动不发起读；下一次有效 `MessageEnd` 从已确认游标补齐，两条晚到记录
各出现一次。若没有新的触发，则没有自动补齐保证。Codex 离线 fixture 已验证 live 与
重开历史的条目键、父节点和 typed payload 对应。历史回执中同一条目 ID 的 typed 正文
冲突时，服务保留原始待确认条目，同批无冲突条目仍可推进游标。Pi 真实文件分页回归
确认：即使能读到后来写入的相同 typed 正文，缺少 producer 对应证据时，仍保留原 live
正文及其预算占用。上述证据均不授权释放单独保留的 live 正文。
各批次的交付物与验收条件见 [P1 执行顺序](implement.md#p1-执行顺序)。

## 当前事实与验收边界

- 生产 FIFO 在路由前预检 128 条 preview／8 MiB typed 正文预算，超限时原事件与后缀
  留在原队列。服务在收到批次时记录当前 owner、generation 与 history source，
  换源后的后缀保持原顺序。同源不同 producer 与同批 `get_state` 文件确认均有生产入口回归。
  Pi、sessions、service 联合测试 1021／1021 通过。随后 Pi raw poll 增加条数与
  字节预算。JSONL 暂存缓冲的扩容请求不再超过单条记录上限，主工作树 Pi lib 276／276
  通过。生产有界拉取保持关闭，全流程内存峰值仍需实测。
- 历史窗口与 daemon 订阅的分级日志已合入。
- 快滚时的历史分页已接入限次重试与锚点保护。上滑测量期间追加尾行仍发出一次分页请求。NSH
  挂载回放中，插入 8 条旧消息后，同一可见文本的纵向位移小于 1 点。见
  [快滚分页验收](records.md#2026-11-18-快滚历史分页验收)。
- 用户确认当前实现中首条 User 消失和冷开／重启后重复尾段均已消失。两项退出专项排期，
  在完整消息流验收中按常规回归验证。[用户反馈记录](records.md#2026-11-18-当前实现的用户反馈)
- 按会话脏集发布、conversation 字段补丁、section-owned Markdown preparation
  复用已有定向验证；这不等于整个链路已实现 O(delta)。
- Markdown 仍有完整 AST 分析和原生 Block 克隆；部分片段未增量化。
- Pi `responseId` 仍不能直接当作 native entry ID；当前 reconciliation 行为
  不等价于精确 producer／canonical 交接。
- 当前历史读取仍有 tail／older 限制，不能把已有 reader 改名成 After／Around。
  positioned history 仅作为消息阅读窗口恢复所需的底层能力推进。
- 真实探针已覆盖 SDK/provider/tool/persistence → Rust decode/reducer/pager，
  **未覆盖 daemon → IPC → client window → NSH 原生滚动的完整业务链路**。
- 全量 workspace 红门禁、原生几何和性能计数均须单独出证据，不能由编译或
  定向单测替代。已执行的其他改动只记入历史，不进入当前排期。

本次范围整理不回滚既有生产代码，不覆盖当前工作树的其他未提交实现；
此前超出当前范围的设计与执行结果以 [records.md](records.md) 为历史证据，
不再作为继续实施的指令。

## 与其他计划的关系

[滚动与内存计划](../../docs/plans/11-14-scroll-memory/README.md)负责通用文本／图片／terminal
资源及双宿主性能。本计划只负责消息流的状态、传输、增量展示与相关阅读窗口
连续性；不承担通用窗口管理或会话导航产品。
