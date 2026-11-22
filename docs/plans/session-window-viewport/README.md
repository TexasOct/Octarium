# Session 阅读位置与 Workspace 切换

状态：主要阅读路径已实施，尚未整体验收。基线：本地 `main@dd8fc95e`。仅覆盖普通对话，不改变终端滚动。

### 分支交付记录

- Workspace 选择先发布目标布局几何；待控制状态确认后再绑定 tab 和命令。每个已打开的逻辑 Session 有独立于原生 Composer 宿主的 reader 身份。关 tab 保持原 Daemon Close 的确认语义。
- 上翻预取在到顶前受理；在等待页期间抵达硬顶，按旧列表第一行的屏内位置修正。挂载回归覆盖不重复请求和稳定布局后 ≤1 pt 偏差；这不替代原生逐帧证据。
- 书签与可显示摘录使用独立的有界本地文档；过期摘录不能覆盖更新的书签。恢复时先解析当前正文，深读点再走严格的 `SessionHistoryAround`。证实来源、当前分支和目标行后才提交；失败保留近期正文并提供“跳到最新”。Client 和 Daemon 需成对使用 wire schema 26。
- 真实 Daemon 测试覆盖 Pi 保存读点、客户端和 Daemon 重启、原生文件追加 360 条后首个 live 读面恢复到原块。后台 Workspace 的运行和权限状态按摘要更新，不以保活详情实现。
- 已定位并修复一种 Pi 深历史重启失败：Daemon 连续两次因 registry 争用拒绝只读查询时，原实现会耗尽一次重试并回到最近 300 行。现在来源就绪、退避和在途读取共用 2 秒总预算；只有接纳拒绝或已确认终态的 `Busy`/`QueueFull` 才重新提交，观察原回执时的 `Busy` 不重复发单。超时保留书签并提示重新打开可重试；换源或明确拒绝不再重试。Workspace 打开阶段的 registry 争用是另一条路径，不在本修复范围。
- 尚缺：让所有调用方可显式传入 `Resume / FollowLatest / At` 的统一打开接口；完整 Session 命令归口；Codex 深历史重启专项；原生宿主逐帧、IME/选区及切换 p95。以下方案与门槛保留作为验收依据。

## 已确认的归属与生命周期

- 同机同一 Workspace 只有一个实例，管理 pane 分布、tab 顺序和选中项；Session 只有一个 tab 和一个阅读视窗。重复打开聚焦已有 tab，移动 tab 不执行 Close/Open。
- Workspace 的 Sessions 入口负责创建与复用。目标 SessionInstance 归属该 Workspace，按完整 SessionKey 管标题/rename、草稿与回执、运行状态、正文和唯一阅读位置。Composer 聚焦、变高、发送或 ACK 不切换跟随意图；主动上翻停读，回到底部或点击“到最新”恢复。
- 保持现有 `details::Lane` **独立**：由当前 workspace 的详情观察按可见性/检查需求订退，不因侧栏状态创建或保活；切走只撤可撤观察，不丢在途业务回执。关 tab 才针对原 opening 和运行代次请求 daemon Close，确认后回收实例和布局引用；不是归档或删除历史。结果不明时核对原请求，不盲重放。
- 左侧 workspace 行只读经授权成员发布的会话摘要：运行/待处理证据经 SessionLane 摘要槽按完整 key 汇总。选中 B 时 A 的状态仍可更新，不需 A 的正文或操作权。无法确认任务结果时显示未知；进程退出、关闭和发送 ACK 均不等于成功。

## 用户能依赖什么

1. 上翻时提前取历史；历史加在前面，不把正在读的内容推走。这里的“绝对位置”是**同一内容点在视窗中的纵坐标**，不是当前已加载列表的 `scrollTop`，也不是滚动条百分比。例：原来 M42 上沿在屏内 y=0；前面补了 900 pt 后，M42 仍应在 y=0，此时局部 offset 应增加 900 pt。整段历史未加载时，不承诺从会话起点算出的总像素数。
2. 打开、切回 tab、切回 workspace、重启后重新打开，走同一套阅读意图：原来跟随末尾就继续跟随；原来停在历史就回到阅读点，不先画最后一条再跳回去。用户在恢复过程中做的新导航优先。
3. Workspace 的导航和布局不等待任何 Session 正文、历史分页或书签定位。热返回不闪空；冷返回只允许对应 pane 延迟，不显示上一个 workspace 的正文，不把“未加载”画成“没有消息”。这不意味着离线或首次打开时能立刻显示真实正文。

## 从哪些现有实现接入

| 已有实现 | 本次处理 |
| --- | --- |
| [transcript](../../../ui/message/src/view/transcript.rs) 是单外层 scroll + keyed 虚拟列表；[paging](../../../ui/message/src/view/transcript/paging.rs) 已在向上且距顶 `max(0.75 × 视窗高度, 64 pt)` 内发需求，硬顶无位移时也能接收向上滚轮。已有 burst 去重、硬顶锚点和 JumpLatest 取消逻辑。 | 保留阈值、分页所有者、原生非零 offset 补偿。重点补“请求时尚未到顶、数据返回时已在顶”的提交时机与逐帧验证，不再造滚动容器。 |
| [HistoryPager](../../../ui/sessions/src/controller/history.rs) 管已接纳的历史和游标；[viewport](../../../ui/message/src/transcripts/viewport.rs) 能把部分已提交原文映射到原生 entry/block；[viewport cache](../../../apps/octarium-client/src/runtime/viewport_cache.rs) 存有界摘录。 | 摘录只是经当前来源验证后才可展示的预览，不是书签、历史权威或数据查询入口。进程内 `RowId` 不是跨重启 ID。 |
| [workspace selection](../../../apps/octarium-client/src/nsh/window/workspace.rs) 已批量发布目标并清旧绑定；[Dock 恢复](../../../apps/octarium-client/src/nsh/window/persistence.rs) 和[可见详情订阅](../../../apps/octarium-client/src/nsh/ui/pages/workspace.rs) 分开。 | 保留权威绑定门槛；把能提前绘制的目标布局和必须等权威才能执行的操作分开，不用全窗 Loading 等最慢的 pane。 |

## 1. 分页：请求资格和位置补偿分开

- **什么时候取**：仅活动且可见的 reader、有更早游标、收到真实向上阅读输入时预取。沿用每个向上输入 burst 最多一次、同一来源/游标只允许一个在途需求；在硬顶即使 offset 不变也能受理。初次布局、程序复位、页到达及图片改高不算用户输入。失败保持原内容和游标，走现有重试；不循环取页填满窗口。
- **保哪个位置**：按页发出时的 session/source/cursor 拒绝陈旧响应；按**应用该页前最后一个有效视窗**决定补偿，不能把网络请求发起时的锚点当作最终读点。非零 offset 沿用原生 keyed splice；硬顶记录旧可见行 `RowId`、行内位置及相对屏幕 y。用旧投影采样、把可见行 pin 到提交完成，在新投影测量同一个内容点，再无动画对齐。两条补偿路径互斥，不按页的估算高度二次加 offset。
- **何时画出来**：不发布一帧未补偿的新页首。优先在同一布局/呈现事务内定位；宿主若只能异步返回测量，暂留当前 reader 已呈现的正文，拿到匹配的新布局再替换。只在当前可见读点、当前投影及用户导航代次仍匹配时修正；新输入、离开、JumpLatest、来源替换取消旧修正。延迟变高的图片/展开区域按实测几何复核，不做无限轮询。内容不足一屏、目标几何不可达时钳制到最近合法 offset，不凭空加空白伪造对齐。

## 2. 打开：把阅读意图作为展示参数

建议在现有阅读导航入口归一化为 `OpenViewport = FollowLatest | Resume | At(bookmark)`，缺省 `Resume`。它是 **client 展示参数**，不是给 daemon 的 Open/启动 Agent 命令。`At`/`FollowLatest` 优先于上次位置；`Resume` 优先复用同一视图的驻留 reader，其次使用书签；从未有过位置才默认跟随末尾。

- **进程内**：每个打开的 Session 持有唯一的跟随状态、可见行和行内偏移。移动 tab 只改变布局，聚焦已打开的 Session 不创建第二个视窗。挂起并返回时尽量不卸载原生节点。
- **跨重建**：新增有版本的 client 本地展示记录，按完整 `SessionKey` 关联；布局只记录该 Session 在哪个 pane，不用 tab 序号作为阅读身份。普通关闭 tab 保留该缺省书签。跟随只存模式；暂停只存可验证的来源绑定、原生 committed entry ID、block 定位和块内偏移，不存文本、行号、`RowId`、分页游标或全局像素。采样合并、异步有界写；离开前用最近有效样本入队，不等磁盘。无稳定身份的 live-only 行只支持热恢复，不能覆盖最后一个有效持久锚点。
- **载入与定位分开**：先用已接纳的实时投影解析。宽度、字体变化时先找同一块再按新几何定位；能取得稳定文本位置时优先保存文本位置，否则只承诺同块及可表示的偏移。预览到正文只在来源已验证、定位唯一、用户未移动时交接；不可为了快先闪一下末尾。
- **旧书签在当前页外**：现有 [`SessionHistoryPage.anchor`](../../../crates/api/src/queries.rs) 是 *exclusive-before*，找不到可回落 EOF，不能作为“找到了书签”的证明。若要承诺跨重启恢复很久以前的读点，需要新增显式、只读、有界、可取消的 **around-anchor 查询**：验证当前 workspace/session 的原生来源和分支，返回包含目标及少量上下文的窗口与分页证据，或明确 `Missing / SourceChanged / Unsupported / BudgetExceeded`。Pi 和 Codex 各按自己的原生身份验证，不能按标题或消息文本模糊命中。只有有效恢复意图在当前可见 pane 上可触发一次定位；普通缓存 miss 不触发历史遍历。协议扩展须 client/daemon 成对更新并验证兼容拒绝。它不发 Open、Send 或 EnsureRuntime。
- **恢复失败**：缺失/来源替换/超预算时结束本次定位，已有权威读面则保持它，否则展示正常已接纳的近期窗口，给出轻量“无法恢复上次阅读位置”和明确的“到最新”。不把 fallback 报成恢复命中，不用未确认画面覆盖旧书签。用户选“到最新”后才记录新的显式意图。

## 3. 切 workspace：先显示目标，再赋予操作权，最后填正文

| 阶段 | 对用户可见 | 不得等待 / 不得做 |
| --- | --- | --- |
| 选择被接纳，下一次 UI 提交 | 一个批次更新目标、侧栏选中和目标 workspace 已知的只读 Dock 框架；没有本地布局则显示稳定的目标框架。出站 reader 可停放但不得以新目标身份绘制。 | 不等磁盘保存、workspace RPC、详情或历史。保留现有 IME/文件激活导航保护；未获准离开时仍显示原目标。 |
| 接受目标 workspace control | 按当前 request、WorkspaceKey、service 校验并恢复真实 Dock 绑定；允许已取得权威的交互。可见 pane 各自请求详情，隐藏 tab 不因切换全部加载。 | 只读的本地布局不能授予旧会话命令、terminal、编辑器或 composer 的操作权。 |
| 各 pane 自行就绪 | 同身份且仍有效的驻留 reader 优先；其次是经验证的摘录；否则仅在该 pane 保留占位。真实正文按锚点接替，详情为空且已确认才显示空状态。 | 不等兄弟 pane，不重新挂载 composer、不抢焦点、不代发消息。失败可在对应 pane 重试，不阻塞侧栏与再次导航。 |

用现有 workspace request + 完整 `SessionKey` + service/source + 视图实例 + 投影修订/用户导航代次组成提交条件；按效果检查相应字段，而非新造全局 Session Manager。A→B→A 即使最终 key 又是 A，前一轮 A 的详情、页、验证结果或测量也不得提交到后一轮。若用户已经开始阅读/选择文本，迟到的预览不再替换现有读面。后台保留的草稿、IME、送达回执继续由原 owner 管理。

## 实施与验收门槛

1. **先建观测和红测**：记录 `switch_admitted → target_shell_presented → control_accepted → pane_readable` 的独立时间、逐帧锚点偏差、page 请求数、stale drop 和恢复结果类别。不记录对话文本或持久 ID。先区分是分页、布局还是详情慢，再改对应模块。
2. **先做热路径**：在现有 reader 上实现提交时补偿与统一打开意图；分离目标框架与操作绑定。之后再做本地书签和按原生锚点定位的冷路径。新查询未实现前不宣称能恢复任意深历史；不开启无限回翻替代它。
3. **验收用可控延迟，不靠肉眼感觉**：

| 场景 | 建议门槛（目标，非当前实测） |
| --- | --- |
| 阈值前后、直接硬顶、请求途中才到顶、短列表、混合高度和异步图片 | 有资格的上翻在到顶前发出；硬顶上翻也只发一次。几何可达且用户未再移动时，第一页可见更新及布局稳定后，同一内容点的屏内 y 与提交前差 ≤1 pt；无中间闪页首，无程序回调连拉。 |
| 加载中反向滚动/跳最新；尾部追加与 prepend 并发 | 新意图胜出；停读不被拉到底、跟随态保持跟随；无双重补偿、无游标重复消费。 |
| tab / workspace 热返回、跨 pane 移动及重复打开同 Session、关闭再开、client/daemon 重启、改宽、失效或无 ID 书签 | 热返回恢复原读点；重复打开聚焦唯一 tab；冷命中要证明是同来源同块；冷未命中按约定降级。暂停读面不出现先到底再回跳。验证 Pi、Codex 及不同 backend 同名 Session。 |
| A→B→A，冻结 B 的 detail/history 2 s，同时打乱旧页/校验/测量到达顺序 | 选择被接纳后下一次呈现就出现 B 框架，侧栏仍可立即切回；热切换目标为一帧（60 Hz 参考约 16.7 ms，实机记录 p95）。pane B 慢不影响其他 pane。无错 workspace 内容、无旧结果落入新 reader、无误发命令。 |
| 原生交互 | 覆盖触控板惯性、键盘/滚动条到顶、缩放/换行、选区与复制、输入法组合和焦点。若某种输入没有 wheel 事件，需用真实导航信号，而非把布局事件当作输入。 |

复用 [paging 单测](../../../ui/message/src/view/transcript/paging/tests.rs)、[mounted conversation 测试](../../../apps/octarium-client/src/nsh/ui/conversation/tests.rs)、[runtime 测试](../../../apps/octarium-client/src/runtime/tests.rs) 与 [Dock restart 测试](../../../apps/octarium-client/src/nsh/window/persistence/tests/restart.rs)。纯状态测试用假时钟和乱序回应；“不闪、不跳”必须另有原生宿主逐帧采样和人工交互证据。若异步定位确实跨过一帧或几何不可达，单独报告，不以最终 offset 正确代替视觉验收。
