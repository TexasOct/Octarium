# Client 连接可靠性、多 daemon 与诊断日志

[活动计划](../README.md) · [分析与设计](design.md) · [心跳](heartbeat.md) · [后台同步](background-sync.md) · [实施与门禁](implement.md) · [证据记录](records.md)

**状态：P0 诊断／故障顺序与 P1 诊断性心跳部分实现；多 daemon 注册流程已实现，远程连接／多节点 UI／后台同步未完成。**

2026-11-15：针对长时间运行后出现的 `client.worker.failed stage=events` 分析当前
观察、连接和日志路径，并准备多 daemon 的连接、保活、恢复及非前台会话状态／内容同步。
初始调查只新增计划文档；2026-11-16 开始按用户授权实施。当前仍保持显式重连契约，
不宣称已定位或修复原现场间歇故障。具体已实现边界与验证见 [证据记录](records.md)。

## 当前结论

- `events` 失败表示工作区观察不可用，不代表 client 线程崩溃，也不必然代表 daemon 已退出。
- 原现场日志不足以区分 EOF、传输故障、观察重同步失败和服务端背压。现已补充 typed cause、
  API code、恢复类别和 run-local service/workspace/request 引用；不记录原始错误或敏感内容。
- 现已增加唯一 reader 配合的 nonce Ping/Pong、发送／响应期限和休眠后重探测。它只报告健康降级，
  不因漏 Pong 自动断连。client 已在完整请求分片之间服务 Ping，daemon 已有有界、限 burst 的独立 Pong 队列；
  同步 routing、物理写耗时和旧 peer 兼容矩阵仍未闭环。200 ms receive timeout 仍只是轮询。
- 按用户 2026-11-16 的范围调整，多 daemon 当前只交付注册流程：离线增改删、版本化持久化、
  本机 attach-only 校验／BackendId pin 和 `--daemon ID` 显式选择。远程条目可以保存，
  连接明确 Unsupported，不模拟在线、不实现 pairing／部署。独立 owner 的双 daemon 隔离已有测试；
  当前 UI runtime 仍只有一个前台 BackendOwner 和一个 observation，不宣称多节点同时在线 UI。

## 当前交付边界（2026-11-16 更新）

用户最终收敛本次要求：保留能立即开始多 daemon 适配的框架，先保证 local daemon 正常连接；
多节点实际接入延后。默认 managed 本机启动不读取注册表、不要求预先 check；显式 socket
仍 attach-only，只有可选 `--daemon ID` 使用已验证注册。其他 workspace 可先消费注册信息展示。
当前保留注册／持久化／校验与显式选择入口，不继续扩展多节点运行时接入；现有本机
attach-only 校验和隔离测试不代表多节点 UI 已接通。下游展示读取 `ProfileCatalog`／
`ProfileRecord`；ProfileId 是注册身份，未验证的 expected_backend 为 None，不能用 endpoint
或显示名替代 BackendId，也不能把已保存／已验证当作在线。remote 状态固定 Unsupported；
是否有 live connection 只能由实际持有连接的 owner 报告，离线列表不推断后台在线状态。

## 推荐顺序

1. **P0：诊断和最小修复。** 保留 typed cause、增加作用域与关联日志、建立故障注入回归；
   根据捕获到的具体原因修复事件／传输问题，不先扩大 timeout 或队列。
2. **P1：单 daemon 连接生命周期。** 提取 transport-neutral link owner，实现保活、可取消的
   有界退避和只恢复观察的流程；不自动重发业务操作。当前切片尚不启用自动恢复。
3. **P2-F：多 daemon 注册流程（当前交付）。** 持久 profile registry、离线增改删、本机校验及
   显式选择；远程入口只注册不连接。完整 P2 的多节点 UI／路由／恢复留待后续，不因 remote 未就绪
   阻塞注册流程，也不新建进程管理器。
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

- 2026-11-17 后续改造：[通信抽象与 Workspace 会话同步](../11-17-single-daemon-connection/README.md)。
  后续已从强制单物理连接调整为业务／应用通信／原生承载隔离，首批实现与定向回归见其记录；
  不再替代本计划 design §4.3 的非固定单 socket 选择，原诊断、心跳和注册流程状态不变。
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
- 心跳当前仅实现诊断子集；硬失联阈值、重试、同步频率和缓存预算仍是目标初值，
  需经过故障／负载／休眠测试确认，不是当前实现保证。

阶段状态只以 [implement.md](implement.md) 为准。当前工作树存在大量其他未提交改动；
本计划不提交、回退、暂存或格式化那些改动。实施前重新核对 owner、基线和最新源码。
