# 实施与验收门禁

[入口](README.md) · [设计](design.md) · [记录](records.md)

**唯一阶段门禁；已获用户实施授权，P2-F 注册流程单独交付，P0／P1／完整 P2／P2S／P3 尚未退出。**
已完成的注册／诊断子集不等于远程连接、多节点 UI、自动恢复或后台同步已交付。

2026-11-16 当前切片：typed 原因与安全日志、坏 payload fail-closed、原请求 Unknown 结算、
输出撤销／同步 callback 顺序、观察级重同步失败隔离、取消 resync 不误关 lane；
诊断性心跳及 BackendOwner 提取已落地；client 在完整请求分片之间发送待发 Ping，daemon
使用有界 Pong reserve 与限 burst writer。同步 routing／总写期限仍未闭环。证据与未验证项见 [records](records.md)。

## P0 — 原因保真、诊断和具体故障最小修复

依赖：重新核对 dirty worktree、logging schema/privacy 和 current source；不回退其他修改。

- [ ] 定义局部观察／link／request／output 的 typed failure，并保留到 runtime 和通知边界。
- [ ] 替换含糊 worker 日志，增加 service/workspace/link scope、duration、原因和恢复类别。
- [x] daemon 的非正常 EOF／writer／barrier／subscription-loss 默认可见，正常释放不刷 WARN。
- [x] UI queued/deduplicated 不再二次 ERROR；终结事件不 advisory-coalesce；privacy 和 inventory 测试通过。
- [ ] 实际 Worker 使用隔离 daemon fixture：进入 live workspace 后只停 fixture daemon，验证
  ObservationUnavailable、权限撤销、stale reading 和故障 context 发布先于阻塞 cleanup。
- [x] 注入 resubscribe 失败但保持 transport 活着，验证只撤销目标 observation；另一 RPC 正常。
- [ ] 补充坏帧、64→65 overflow、barrier 饱和和刷新总 deadline 的红绿回归；只有明确失败断言才能
  宣称捕获一个根因，已有 PASS 不能当作复现原现场。
- [ ] 用新版诊断捕获实际长稳失败或同机制可重复故障，按 typed cause 做最小修复，复测原断言。

**退出条件**：至少能从一次故障日志直接区分作用域、原因类别和下一步；具体代码修复有红绿证据。
如果原现场仍未复现，允许交付「诊断增强」，不能标成「间歇故障已修复」。

## P1 — 单 backend link、保活和观察恢复

依赖 P0 的 typed contract；与 QUIC task 06 owner 冻结接口；确认自动恢复产品规则。

- [ ] 复用 BackendLink owner；Unix 先行，网络／文件 I/O 和 probe 不在 UI thread。
- [ ] 按 heartbeat.md 实现 nonce/generation、单调时钟、idle probe/deadline；保持唯一 reader。
  诊断子集已实现且测试通过；硬失联／恢复仍未启用，不能据此关闭此门禁。
- [x] client 保持业务 batch 顺序，在完整 frame 边界服务待发 Ping；daemon 为 Pong 提供独立有界
  reserve，最多连续四个 Pong 后让出一个已排队业务 frame。写失败封闭 lane，不继续剩余 batch。
- [ ] 解决 daemon 同步 routing 饥饿，验证 control admission 与 send 总 deadline；不抢占正在进行的
  物理写。有效业务入站但缺 Pong 不误断活链路；旧 peer capability 和独立 lane 明确。
- [ ] 注入 clock/random/connector 以确定性测试 jitter、sleep/wake、budget、cancel、stale callback。
- [ ] 多维健康投影；Pong 不提升 observation ready；独立 output lane 不由控制 Pong 背书。
- [ ] 重新握手校验 identity；拒绝 auth/identity/compatibility 自动重试；有限退避和明确 exhausted 状态。
- [ ] service/epoch 与 connection grants 分开；重新 acquire 和原子 snapshot+subscribe；cursor gap 显式全量同步。
- [ ] 原操作 owner 保留；outcome 查询不支持／过期就 Unknown，不自动 replay。
- [ ] PTY attach/gap/reset 测试；重连不重启进程、不重复输入。
- [ ] 更新 client README 的显式重连旧契约，清楚区分当前实现与目标设计。

**退出条件**：单 daemon 的 disconnect、half-open、背压、重启、休眠矩阵通过；
观察恢复无重复 mutation、无跨 epoch 权限、无 UI 阻塞；参数有实测证据。

## P2-F — 注册流程（2026-11-16 用户收窄的当前交付）

用户最终收敛为框架就绪 + local daemon 正常连接；不扩展多节点实际接入。
remote daemon 尚未就绪，只实现流程；不依赖完整 P1 恢复，也不假装 remote 已在线。

- [x] 默认本机 managed 启动不依赖注册／check；显式 socket 保持 attach-only。真实隔离
  supervisor 按需启动 worker，完成 registry 读取；无注册目录，重连复用一个 worker。
  此回归显式持有 fixture supervisor，不覆盖 detached supervisor 启动分支。

- [x] 离线 local／remote 注册、编辑、删除、列表；ID／label／endpoint／可选 SPKI 校验。
- [x] 版本 1、64 KiB／64 entries 上限、稳定 lock、revision CAS、0600 原子替换与目录持久化；
  corrupt／future／未知字段保留报错，unsafe ancestor／symlink 文件拒绝，读取不 mkdir／chmod。
- [x] 本机 check 为真实 attach-only 连接，验证 registry 后先持久 BackendId，再发布 owner；
  stale edit／重复 backend／wrong identity 拒绝；新 manager 在管理写入前检查已有 pin。
- [x] `--daemon ID` 显式选择已验证本机条目，和 socket／diagnostic 互斥；错误不回落 managed。
  AppKit／GPUI 共用解析与注册命令，GUI 本身仍单前台 backend。
- [x] remote 条目 Unsupported，不发起网络请求、不虚构在线；check 完成即释放，不冒充后台驻留。
- [x] headless 双本机 daemon 回归：独立 connect／disconnect／remove、原 lane custody 和另一个节点不受影响。

**交付边界**：CLI／headless API 的注册、校验和选择流程；没有 native 管理面板、remote
transport／pairing／部署、同时在线多节点 UI 或跨 workspace 后台同步。全 workspace gates 的
当前阻塞与测试证据写入 records；不以定向通过冒充原生／远程验收。

## P2 — 完整多 backend 隔离（后续）

按用户最新范围，实际接入暂缓；其他 workspace 可先消费 P2-F 的注册信息做展示，
不要求 remote daemon 或多节点 runtime 就绪。恢复本阶段时依赖 P1；P2-F 不替代本阶段。
先冻结 registry identity/rights 和 UI 路由契约，不在业务层散落 endpoint 判断。

- [ ] 版本化 registry、原子写入、credential ref；显式管理 connect/disconnect/remove。
- [ ] 多 profile 绑定 BackendId；重复 backend／不同 credential 不静默合并授权。
- [ ] 每 backend 独立 control/link/重试预算/workspace owner；全局仅索引与并发／内存预算。
- [ ] 审计 terminal/editor/snapshot/draft/session close/create/recovery/permission 的完整路由与 receipt owner。
- [ ] UI 前台选择和后台连接独立；故障只影响所属 backend，通知标明作用域且去重。
- [ ] 三 daemon 联测：同名 workspace、不同 epoch、一个卡死／一个失联／一个正常。
- [ ] attach-only 不启动、不写管理文件；managed 恢复继续使用原 pinned deployment 与管理权限。
- [ ] remote 连接复用 QUIC 任务和现有 pairing 设计，不绕过认证或另起 SSH 常驻通道。

**退出条件**：identity 与权限隔离、后台探活、选择 fencing、global budgets 全通过；
单节点故障不清空其他节点资源，不影响其他节点操作完成。

## P2S — 非前台会话状态／内容同步

契约设计可与 P1 并行，单 backend 先验证；多 backend 和多窗口验收依赖 P2。
所有策略与初值以 background-sync.md 为准；这是一项明确的新增协议／sync owner 工作。

- [ ] 核实 backend 观察权限范围；冻结 metadata index 的 snapshot/service/cursor、分页、gap/resync
  与 transition coverage；不 compose 全部 workspace、不 Open 冷 session、不领取 responder/recovery grant。
- [ ] 实现每 backend 一个轻量状态流和版本化 metadata，复用原始 runtime/conversation 事实；
  Idle／Settled 不伪装为任务完成，非权威缺失不作为删除。
- [ ] 实现 Hot/Warm/Cold／hidden 调度、revision watermark、byte-bounded tail/range、oversize entry
  与 source reset；当前 History since 不能冒充有界分页。旧 peer 明确仅状态／按需读取降级。
- [ ] global/per-backend concurrency 与 cache byte budgets 可注入测试，Warm 公平调度，不阻塞 Hot/probe；
  draft/native/Unknown receipt 不参与可丢弃 cache LRU。
- [ ] 窗口隐藏后继续状态和原结果结算，停止无意义渲染；切回 cached/syncing→live，后台不 mark-read。
- [ ] 同步源 service/opening fence 与原 native host/draft/custody 不变，增量去重，不拼接跨来源内容。
- [ ] 最小化／其他 workspace／其他 daemon／多窗口、权限受限、断流、page gap、source reset、
  大 entry、资源耗尽、审批／结束通知、切回追平全部有行为断言。

**退出条件**：后台状态有明确 coverage；内容分级和预算实测有界；切回补齐且不误清未读；
后台同步不启动会话、不越权、不丢原操作，不以 heartbeat live 冒充内容最新。

## P3 — 稳定性、兼容性和交付

- [ ] 两个 NSH 宿主：AppKit 与 GPUI Fast；检查交互 responsive，原生 glyph 问题独立记录。
- [ ] 本机 Unix；QUIC 对接可用后跑等价矩阵，不用 Unix PASS 代替 remote 验收。
- [ ] 连续运行至少 8 h：idle、事件突发、PTY 大输出、workspace 切换、系统 sleep/wake；记录
  检测／恢复分布、队列峰值、线程／FD／内存趋势、Unknown 数量和所有异常事件。
- [ ] 对应时间窗 client/daemon 日志能关联；正常心跳没有 INFO 洪泛；隐私测试包含伪 token、路径和 prompt。
- [ ] 新旧 peer capability 与不支持 outcome 的降级测试；冻结前不得自行升 protocol/schema。
- [ ] 独立评审代码／契约／并发与隐私，随后完整 workspace gates，记录失败和未验证平台。

## 必测故障矩阵

| 注入 | 预期边界 |
| --- | --- |
| 单 workspace resubscribe 拒绝／超时 | 该观察 unavailable，其他 link／workspace 不被清空 |
| client 队列满、server hub overflow | 明确 barrier + snapshot 原子切换，无重复／跳接事件 |
| writer 队列持续满、peer 不读 | 有界等待后终结 lane，原因可见，pending 保持 Unknown |
| EOF/reset/坏帧 | typed cause 与全连接失效顺序正确，旧数据不能重新成为 live |
| Pong 丢失／错误 nonce／旧 generation Pong | 正确 suspect/lost，陈旧响应不能救活新连接 |
| 系统休眠后唤醒 | 不累计虚假丢包；重新验证 readiness，UI 不挂起 |
| 运行中 daemon 重启、同身份新 epoch | 重新握手／获取 grants；不重放命令，不复用旧权限 |
| endpoint 被另一个 backend 占用 | identity_mismatch blocked，不自动接受、不启动覆盖 |
| 操作已接受但响应丢失 | outcome 查询或 Unknown，执行次数为一，不推断失败重试 |
| 自动重试预算耗尽、手动 offline、移除 profile | 定时器可取消，无无限线程／重试／资源泄漏 |
| A 故障、B/C 正常、同名 workspace | 仅 A 受影响，B/C 路由／draft／receipt／终端隔离 |
| 多 profile 指向同 backend、权限不同 | 无隐式双 owner 或权限合并，显式可解释处理 |
| 后台 session 运行／待审批／turn 结束 | metadata 持续，Warm 有界内容，不以 Idle 推断任务完成、不清未读 |
| 窗口最小化／切到其他 workspace/backend／多窗口 | 状态与结果结算继续；内容分级，切回补齐，不换 native/draft owner |
| content anchor 丢失／大 entry／source reset／page gap | byte budgets 有效，明确 gap/reset，不拼接不连续数据 |
| 无完整观察权限的后台 client | metadata 按授权过滤，不隐式领取 responder/recovery grant 或 OpenSession |

## 验证命令

内循环按实际改动 package 执行，不在每次编辑跑全 workspace：

```sh
cargo ck -p octarium-client
cargo ckt -p octarium-client
cargo nextest run -p octarium-client --lib --locked --offline
cargo ck -p octarium-daemon
cargo ckt -p octarium-daemon
cargo nextest run -p octarium-daemon --bin octarium-daemon --locked --offline
cargo nextest run -p octarium-transport --lib --locked --offline
cargo nextest run -p octarium-daemon-manager --lib --locked --offline
cargo nextest run -p octarium-logging --lib --locked --offline
```

真实 daemon fixture 的 client 定向测试用 artifact wrapper；不要直接要求已有外部 daemon：

```sh
python3 scripts/test_client_daemon.py -- cargo nextest run -p octarium-client --lib --locked --offline -E 'test(unix_control_disconnect_revokes_output_before_buffer_can_be_pulled)'
```

当前 `octarium-daemon` 是 binary target，`--lib` 不适用。
初始调查的 client headless logging feature-gating 编译错误已修复；
`--no-default-features` 需单独验证，涉及 GPUI host 另测 `nsh-gpui`。

交付完整业务实施前执行 root README 的工作区命令，并核对届时命令是否更新：

```sh
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked --offline
cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings
python3 scripts/test_client_daemon.py -- cargo test --workspace --all-targets --locked --offline -- --test-threads=1
```

nextest 不跑 doctest；改动公开 crate 文档／API 时另跑该 crate 的 `cargo test -p <crate> --doc`。
所有命令结果只写入 records，不因编译通过关闭尚未完成的行为验收门禁。
