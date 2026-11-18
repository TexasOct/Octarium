# Session message stream

**状态：部分基础改动已合入；流式增量链路、精确 canonical 交接与原生验收仍未完成。**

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

## 当前事实与验收边界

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

[滚动与内存计划](../11-14-scroll-memory/README.md)负责通用文本／图片／terminal
资源及双宿主性能。本计划只负责消息流的状态、传输、增量展示与相关阅读窗口
连续性；不承担通用窗口管理或会话导航产品。
