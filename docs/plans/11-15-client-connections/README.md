# Client 连接可靠性、多 daemon 与诊断日志

[活动计划](../README.md) · [分析与设计](design.md) · [心跳](heartbeat.md) · [后台同步](background-sync.md) · [实施与门禁](implement.md) · [证据记录](records.md)

**状态：分析与设计提案；尚未实施，尚未获得自动恢复行为的产品确认。**

2026-11-15：针对长时间运行后出现的 `client.worker.failed stage=events` 分析当前
观察、连接和日志路径，并准备多 daemon 的连接、保活、恢复及非前台会话状态／内容同步。
本轮只新增计划文档，
不改变现有显式重连契约，不宣称已定位或修复该次间歇故障。

## 当前结论

- `events` 失败表示工作区观察不可用，不代表 client 线程崩溃，也不必然代表 daemon 已退出。
- 现有日志在 typed error 转成字符串／通用 worker 日志的过程中丢失原因、作用域和身份上下文；
  该次日志不足以区分 EOF、传输故障、观察重同步失败和服务端背压。
- 现有 Ping/Pong 没有完整的主动探活、关联和 deadline；200 ms receive timeout 只是轮询。
- 多 daemon 已有可复用的 BackendId、WorkspaceKey 与 manager 绑定，但当前 UI runtime 仍只有
  一个 profile/control 和一个前台 observation，不能简单添加 socket 列表就宣称多连接完成。

## 推荐顺序

1. **P0：诊断和最小修复。** 保留 typed cause、增加作用域与关联日志、建立故障注入回归；
   根据捕获到的具体原因修复事件／传输问题，不先扩大 timeout 或队列。
2. **P1：单 daemon 连接生命周期。** 提取 transport-neutral link owner，实现保活、可取消的
   有界退避和只恢复观察的流程；不自动重发业务操作。自动恢复产品规则需确认。
3. **P2：多 daemon。** 持久 profile registry、独立 backend owner、故障隔离、资源预算与路由，
   接入既有 manager 和 QUIC 边界，不新建进程管理器。
4. **P2S：后台同步。** 每 backend 的轻量状态流，Hot/Warm/Cold 内容分级、有界 tail/range、
   未读／缓存 watermark 与切回补齐；窗口隐藏不暂停状态同步，不无限加载所有 history。
5. **P3：联合验收。** 单／多 daemon 故障矩阵、休眠恢复、长稳运行、双 NSH 宿主与隐私检查。

## 不做

- 不因连接超时重启、停止、接管或删除 daemon；`--socket` 保持 attach-only。
- 不重放发送、权限决定、关闭、文件保存等结果不明的原始操作。
- 不把旧 service、workspace lease、permission/recovery grant 或 PTY observer 搬到新连接。
- 不以 NSH GPUI 宿主下的 AppKit glyph/window 警告直接推导本次 IPC 故障原因。
- 不在本计划实现远程首次配对、SSH 初始化、热升级或 task-host 进程托管。

## 协调与待确认

- 复用 [QUIC client-link](../11-10-quic-direct-remote/tasks/06-client-link.md) 的 BackendLink、
  identity/epoch 与 outcome 恢复边界；Unix 和 QUIC 不能各长出一套重连语义。
- 复用 [统一 daemon 管理](../11-07-unified-daemon-management/design.md) 的权限、启动与隔离规则。
- [Workspace / Session / Files 计划](../11-15-workspace-session-files/README.md) 只消费主机身份和状态，
  不在 sidebar 或 composer 中拥有 socket、重试、凭证或 profile 生命周期。
- 建议确认：默认自动恢复只读观察；结果不明的业务操作只查询／核对；重试预算耗尽后显式离线，
  默认不无限后台重试；多 profile 展示独立状态，不用单个全局「已连接」覆盖局部故障。
- 心跳规则／初值以 [heartbeat.md](heartbeat.md) 为准；后台同步以
  [background-sync.md](background-sync.md) 为准。当前只选中 workspace 内持续同步，其他 workspace
  不应被标为实时。全 backend 的轻量 metadata stream 与 byte-bounded 内容分页都需要协议扩展。
- 建议后台 Warm 会话同步有界 tail，Cold 只同步状态与 revision；后台不 mark-read、不自动 Open／
  hydrate provider、不领取审批／恢复 grant。完成只报告有权威证据的 turn outcome，不把 Idle 当任务完成。
- 心跳、重试、同步频率和缓存预算均是设计初值，需经过故障／负载／休眠测试确认，不是当前实现保证。

阶段状态只以 [implement.md](implement.md) 为准。当前工作树存在大量其他未提交改动；
本计划不提交、回退、暂存或格式化那些改动。实施前重新核对 owner、基线和最新源码。
