# Client 管展示与观察，daemon 管会话事实与共享资源

**提案，待评审。** 同一 workspace 在两个 client 上可以有不同的布局、显示顺序和打开的面板；两边对同一 session 的成员身份、任务结果和资源版本不能各有一套事实。切换 workspace 改的是一个窗口想看什么，不是 daemon 要运行什么。

## 1. 切换策略：一个协议、一种存储格式、一条生产路径

Client 与 daemon 成对切换。握手要求精确匹配本设计的业务协议代次；不匹配即在打开业务资源前拒绝，并提示成对升级。不发布旧 RPC 别名、旧帧处理器、兼容 reader、双写或运行时切回旧实现的开关。独立 PTY 承载、大 diff 按需查询和断线后重新订阅是新契约的正常行为，不是兼容分支。

以下是重构落点，而非保留接口的承诺：

| 当前证据 | 设计上的后果 |
| --- | --- |
| [client 偏好开存储](../../../apps/octarium-client/src/preferences.rs)、[本地 Dock 快照及缓存](../../../apps/octarium-client/src/nsh/window/persistence.rs)、[偏好写协调器](../../../crates/store/src/persistence/split_store/coordinator.rs) 已存在 | 保留本地先读、在线校验、原子写与确认语义；客户端只发布新 Store 写端和新格式。把跨窗口可共享的缓存从视图移进 Store。 |
| [client workspace 订阅与 command_loop](../../../apps/octarium-client/src/ipc/backend.rs)、[reader](../../../apps/octarium-client/src/ipc/remote/reader.rs)、[daemon 订阅](../../../apps/octarium-daemon/src/ipc/connection/subscription.rs) 已按请求／订阅分流，但默认会话观察按 workspace 收基线和补丁 | 用按 SessionKey 的详情流替换 workspace 正文聚合流，并解除不同会话间的命令等待。 |
| [侧栏活动](../../../apps/octarium-client/src/nsh/ui/shell/sidebar/summary.rs) 当前只对匹配当前观察的 workspace 聚合；[状态文档](../../../crates/store/src/persistence/state/client_state.rs) 有显示顺序字段 | 后台 workspace 要能显示活动，必须补成员摘要事实源，不能把当前窗口看不见当作空闲。项目内拖序是新增侧栏行为，不是 Dock 标签拖拽。 |
| [Files 树](../../../apps/octarium-client/src/ipc/files/tree.rs) 已推送，底层[监听](../../../crates/store/src/files/watch.rs)可共享；[Git](../../../apps/octarium-client/src/ipc/git.rs) 是可取消查询 | Files 只提供一种目录基线＋补丁流；Git 订阅轻量概览，大 diff 仍是独立查询。 |

## 2. 模块和数据流

```text
NSH：sidebar、pane、Files、Git
  │ 意图 → WorkspaceController / SessionHandle；读取 ← Store 的窄订阅
  ▼
ClientRuntime（每 client 进程一个组合根）
  ├─ ClientStore：本地文档、已提交内存值、按键通知、写入回执
  ├─ WorkspaceController：内容区整套布局的变更与恢复、每窗导航、项目内顺序、成员状态聚合
  ├─ SessionDirectory：SessionKey → 唯一 SessionLane（收 / 发独立调度）
  └─ SubscriptionManager：按消费者登记需求、复用订阅、恢复和释放
        │ typed RPC / observe；不规定 socket 数量
Daemon  ├─ Registry：project/workspace、成员关系、归档/准入
        ├─ Session runtime：任务、命令执行、结果证据与成员摘要源
        └─ ResourceHub：按验证后的资源身份共享生产者，按连接独立投递
```

### ClientStore：一个访问入口，不是一把全局锁

进程创建一次，注入各窗口、Settings 和控制器；测试可新建隔离实例。按数据目录持有唯一客户端写端，所有 UI 不直接读文件、写 JSON 或持有第二份可写的全局偏好。建议接口为 `read/select(key)`、`watch(selector)` 和类型化 `apply(patch) → ticket`；内部 reducer 才可提交带来源/代次的远端事实。Store 不代替 daemon 执行命令。

| 类别 | 键与所有权 | 更新与生命周期 |
| --- | --- | --- |
| 本地持久值 | 外观按 client；工作区布局按 `WorkspaceKey`；手动顺序按 `(BackendId, ProjectId)`；导航属逻辑窗口 | 本地先读、按字段合并；改动立即可见，`accepted` 不等于 `durable`。旧写回执不能清掉新修改；失败标脏并提供重试。切换触发布局 checkpoint，退出 flush 有期限。 |
| daemon 事实的内存副本 | registry、成员、`SessionSummary`、窗口化正文、Files/Git 基线 | 按完整资源键、观察代次和版本提交，不受焦点影响。不把 Running、权限、租约或订阅游标当作重启后的事实。缓存有总字节/条目预算；先逐出无引用的正文、diff/历史页，不能逐出未结操作。 |
| 窗口及操作私有状态 | 每 `WindowId` 的选择和导航代次；IME、滚动锚点、拖拽预览属视图；命令回执归原请求 | 不向其他窗口广播焦点，不在每个 token 落盘。草稿和需恢复的原单保留现有专用持久化、先后顺序和保管者；统一从 Store 访问，不强并为一个文件或延迟写队列。 |

新 Store 使用独立路径及单一 schema：`workspaceOrder[(backend, project)]`、`layout[WorkspaceKey]`、`navigation[WindowId]` 分开存，排序只写目标项目，新成员稳定追加。新路径缺失才按默认偏好与空布局初始化；新路径存在但损坏或版本不符时报错并保留原字节。不查找、解析或覆盖 `client-state-v4.json`，不从 daemon 导入旧 UI 偏好；因此原先的主题选择、布局与排序不会自动带入。此决定仅针对客户端展示状态，不删除 daemon 的 workspace、session、对话历史或用户草稿，也不以默认状态覆盖未结原单。一个数据目录只允许一个持锁写者，第二写者显式 Busy。

### WorkspaceController：一次意图，固定目标

- **新建**：`begin(project)` 只建本地草稿；显式创建或首次发送才联系 daemon。首次发送只走一条路径：按冻结意图预留 workspace 与首个 session，按原预留执行一次，分别报告“资源已创建”和“消息已送达”。结果不明只查询原单，不另建 workspace 或改走另一套首发流程。
- **切换 A→B**：提交 A 内容区的最后一次有效布局变更（包括 Dock 之外的区域）；递增该窗口 `navigationGeneration`；把 B 设为待开；申请 B 的观察及其可见面板需求。只在 backend、workspace、服务代次、请求均匹配时恢复 B 的缓存或持久布局。迟到的 A 事件若其原观察仍有效可更新 A 的缓存，但不能改 B 的焦点；已撤销的事件丢弃。解绑 A 的面板不等于关闭 A 的 session 或 PTY。
- **归档/恢复**：归档作用于整个 workspace、所有窗口和连接，不是一次导航，也不是要求用户先手动关 tab。所有属于它的 tab（含后台停放项）及运行资源都要释放，具体完成条件见下节。恢复沿用原 workspace ID、成员关系及会话历史，不自动重开 tab、启动 session 或重建 PTY。
- **拖序**：只有 By project 模式允许 `moveWithinProject(project, moved, before?, expectedOrderRev)`。拖动开始捕获身份；落点和提交时重新校验同 backend、同 project、双方仍可见、版本未变；跨项目、已归档或锚点过期直接拒绝并刷新，不调用 daemon 的移动/成员命令。落盘失败保持未保存提示。By status 仍按状态/活动自动排，不接受手动排序。
- **工作区状态**：以 daemon 发布的完整成员清单及每成员 `SessionSummary` 为输入，不以选中 tab 作为唯一活动源。摘要含运行/任务代、明确的权限/输入待办、最新可信结果、修订与覆盖状况；只发状态字段，不发正文。控制器索引 `SessionKey → WorkspaceKey`，按受影响的成员增减计数，只通知对应 workspace 行；正文新增但状态未变不应刷新侧栏。子代理按父会话汇入，普通 shell 不计任务。主状态按证据优先级排列：错误 > 需处理 > 运行中 > 未知/离线 > 已完成或空闲，同时保留运行数。离线的旧 Running 不是当前证据；只有完整覆盖且所有参与任务明确成功才显示已完成。切回、读过或没有打开 tab 都不等于完成。

**非前台状态从哪里来？** 本协议必备的只读成员摘要订阅按授权 backend 限定可见范围：基线包含被允许看到的 workspace/成员及其任务证据，此后发成员增删和状态变化，带同一订阅上的版本。摘要不隐式 acquire 每个工作区、不启动 provider、不授予命令权限。这条流是聚合的唯一输入。断线或覆盖不完整时明确显示未知；不得改用当前 pane 或正文流推断其他 workspace。详情与摘要的修订不在同一域，不能用到达时间互相覆盖。

### 内容区布局：WorkspaceController 管业务规则，ClientStore 管存取

一个 workspace 内容区对应一份 `WorkspaceLayout`，以 `WorkspaceKey` 为键。覆盖分屏树及比例、各区域的位置/顺序/显隐/首选尺寸、pane 内的 tab 顺序与选中项，以及内容区 Inspector 当前页、文件树展开项等需要恢复的内部展示状态。新增内容元素必须声明自己的稳定标识、可恢复字段和默认值；没有独立布局的元素随父容器布局，不逐控件保存像素坐标。窗口外壳、应用级导航和全局主题不写入此记录。实际键盘焦点、拖拽预览、响应式布局临时压缩的宽度也不是用户的持久选择。

- **变更。** UI 只向控制器发送布局意图，例如“把文件 tab 移入右侧 pane”。控制器按当前 workspace、布局修订、元素身份及目标区域校验，处理移动后源 pane 为空、选中项需要调整等规则，将所有受影响字段作为一次变更交给 Store。拖拽中只预览，落点生效才提交。共享同一布局的两个窗口不能用整份旧快照互相覆盖：遇到版本冲突，基于最新版重新校验意图，否则拒绝并刷新。
- **业务与存储分开。** 单纯排列、缩放不发 daemon RPC。若关闭或移动涉及未保存编辑、资源绑定或需要确认的业务操作，控制器协调对应 owner（如编辑器或 SessionLane）；只把已成立的布局结果交给 Store。被拒绝或结果未知时不把目标状态写成成功，存储重试也不重发业务操作。Store 负责按键缓存、通知和异步落盘，不解释“关 tab”的业务含义。
- **恢复。** 切回时从 Store 取最近已提交的内存布局；重启从持久记录读取。控制器按稳定身份恢复容器与布局，对不可用的资源显示占位或空区，不因短暂离线覆盖已存布局。快照只保存逻辑引用，不含正文、草稿、租约或运行句柄，也不授权启动进程。归档使旧布局写入代次失效，并清除可重开 tab 的引用；恢复 workspace 可保留分屏比例等纯布局偏好，但不会凭旧布局复活 session、PTY 或订阅。

### 归档：按 workspace 撤销所有运行资源

1. **先封住新的占用。** 发起端先保全未保存编辑和草稿（可存为本地恢复副本；失败则不提交）。daemon 校验权限和 registry 修订，持久记录归档操作 ID，将状态从 Active 改为 Archiving，阻止新的 acquire、订阅、命令和 PTY attach，并向观察该 workspace 的连接通知撤权。无权或目标过期时不动现有 tab。已打开的 tab、其他 client 的观察和运行中的 PTY 是清理对象，不是要求用户先处理的 Busy 条件。
2. **由真正的持有者释放，不靠遍历前台 tab。** daemon 按 workspace 与授权代次枚举所有连接的持有记录；client 按同一范围清理所有窗口、后台停放项及挂起的异步回调。资源分工如下：

   | 资源 | 归档动作 |
   | --- | --- |
   | Session | client 关闭 tab、停止 lane 和详情订阅；daemon 停止该 workspace 的运行任务，撤销交互授权并回收专属 runtime。按真实结果记录结束或中断，不把中断当成功；会话 ID 和历史保留。共享 provider 只释放该会话的持有，不杀其他会话的进程。 |
   | PTY | client 关闭终端 tab 和输入/输出句柄。daemon 撤销 attach 与 credit，关闭并回收该 workspace 专属的 PTY、子进程与文件描述符；仅 detach 客户端不算完成。 |
   | Files / Git | 关闭文件、预览、diff 等 tab，撤销订阅及可取消的读任务。watcher、仓库观察和共享计算按**持有记录**扣引用，每条只扣一次；其他 workspace 的合法持有继续工作，计数为零才停止并回收。归档不删除磁盘文件或 Git 工作树。 |
   | 仅 client 持有 | tab 视图、渲染缓冲、预览缓存、监听回调等直接本地释放，不逐项发 RPC、不等 daemon 回执。若远端发起归档，未保存文本先转交本地恢复存储；写失败保留可恢复缓冲并提示，不继续持有 daemon 资源。迟到的快照或 Dock 写回不能复活已关闭的 tab。 |

3. **完成与失败。** daemon 只有确认该 workspace 的运行时持有为零、专属进程已回收、共享资源已扣除其全部引用，才发布 Archived。提交过的文件写入等不能靠撤订推断已取消：先结清或把原单和结果查询交给持久保管者。清理失败或超时则保留 Archiving 与具体原因，按原操作继续；重复通知、断线清理及重启恢复均不得重复扣引用。客户端断线不阻塞 daemon 完成；重连先核对 registry，再清除失效 tab/缓存。离线客户端的 UI 不属于 daemon 成功回执的证明范围。

### SessionDirectory：每个会话独立异步收发

完整键复用现有 `SessionKey { workspace: WorkspaceKey { backend, workspace }, session }`。每个已观察成员有且只有一个逻辑 lane/句柄；只看摘要的休眠成员可惰性分配任务，不为每条历史记录起线程。需详情、正在处理交互或有在途命令即激活其专用异步收发任务；多 pane 引用同一 lane。切标签、切焦点不停止接收，最后一个详情需求解除后可降级为摘要；未结命令有独立持有者直到终态或明确移交。daemon 的 provider 生命周期不由订阅引用计数控制。

1. **收**：daemon 直接发布按 `SessionKey` 授权的详情流，不再发送 workspace 级正文包。共享 reader 按订阅 ID 将帧送至对应 lane；lane 独占该订阅的补丁应用与游标，只接受本代订阅及匹配 `baseRevision` 的补丁。目标版本可跳号，基线不符或队列溢出则只重取该 session 的基线。多个 pane 只读同一份已提交结果。lane 的重投影可以合并成最新已提交完整版本；不可丢原始补丁、命令回执或任务结果证据。
2. **发**：每个 lane 有自己的有界发送队列、同会话有序命令和回执等待者；共享 IPC reader 按请求 ID 分流。A 等回执不阻塞 A 的接收任务或 B 的发送。命令提交返回一个按请求 ID 唤醒的异步等待者；移除跨 session 串行等待的 `command_loop`，不在 UI 或共享 reader 上等待回执。长投影不占 I/O 槽；公平调度且按会话限额。队列满在接纳前返回 Busy；已发送后断线则标记结果未知，按命令契约查原单，不盲重放。
3. **通知与关闭**：lane 发布 keyed `SessionView` 与状态变化；pane 从详情取，工作区行只从成员摘要取。UI 在主线程消费且只更新相关 pane、tab 或行。撤权/重连/成员删除使旧 lane 观察代失效，迟到投影不得覆盖新基线。释放观察、关 tab、显式关闭 session、删除成员、取消命令是不同操作。同会话关闭等有序操作由 lane 协调，workspace 归档由 controller 与 daemon 准入协调，不经同一发送队列假造全局顺序。

## 3. 统一订阅：统一生命周期，不统一业务语义

client 调用 `observe(typedInterest) → handle`；handle 暴露 `baseline/changes/status`，释放即撤回该消费者的兴趣。相同权限和投影参数的 pane 可共用一个逻辑订阅。daemon 内部执行 `authorize → resolve source → attach subscriber`；订阅句柄绑定原连接及其代次。对外过程为 `open → baseline@cursor → updates → resync/closed`，复用现有 typed RPC、请求 ID 和订阅 ID，不新增通用消息总线。先登记接收槽再 Open；生产者在同一版本边界截取基线并保留其后事件，缓冲超限则重新取基线，不留“先快照、后监听”的缺口。

| 兴趣 | daemon 共享单元 | 交付／不交付 |
| --- | --- | --- |
| registry / session 摘要 | backend 内有权看的注册项、成员状态源 | 只给已授权且已订阅的连接发送其范围内的变更；不携带 session 正文、权限答复权或布局。 |
| session 详情 | 按 SessionKey 定位的 session runtime | 唯一入口是精确 session 详情订阅，每订阅独立基线、游标与窗口。历史页按需读，命令回执仅回原请求方。 |
| Files 树 | 同 backend 内、校验根及文件系统对象身份相同的 watcher | 生产者可共享；连接各有目录兴趣、过滤、基线、序号和队列。首次发所订目录基线，之后发目录项补丁，失步重新建基线；编辑器读写、新建、撤销仍走原 typed operation。 |
| Git 概览 | 同 backend 内、校验后的 repo **及 worktree** 身份；结果还按查询范围、参数与授权区分 | 仅有需求时观察 HEAD/refs、index、工作树相关变化并合并失效信号；初次或失效后 single-flight 重算符合参数的概览，发送新版本/提示。需覆盖 linked worktree 和仓库外 gitdir；无法建立可靠观察时报告该资源不可观察，不以轮询或显式刷新冒充订阅。提交列表分页、指定 commit 的文件和大 diff 按需可取消查询，不全员广播。 |
| PTY | 仅复用观察生命周期概念 | 保留独立二进制流、credit、租约、撤权和控制语义，不纳入 Files/Git 广播，不因切 workspace 关闭终端。 |

**生产者可共享，不代表订阅权可共享。** 相同路径字符串不是身份；每个订阅要独立验证 workspace grant、规范根/对象、能力与可见范围。Hub 维护 `SourceKey → producer + subscribers`；每个 subscriber 有 `(connectionGeneration, subscriptionId, interestGeneration)`、过滤器、游标、有界队列。断线、撤权或更换兴趣先阻止该订阅投递再释放引用；最后一个引用释放生产者（归档导致归零时不保活）。A 的慢 socket 不在 producer 锁内等待；积压、基线失效或序号缺口只令受影响订阅重同步，不能拖住 B。每连接/资源有订阅、内存、队列和并发预算；不足时明确 Busy/Resync，不无限缓存。

只对无副作用的观察允许重开；新物理连接重新认证、重新准入、打开新订阅取基线，旧租约和回执不能迁移。成员摘要、精确 session 详情、Files 目录流和 Git 概览流均属本代协议；缺少必备契约时拒绝建立业务连接。资源本身不存在、无权访问或 watcher 故障则报资源级错误。只保留 typed observe 的订阅入口，移除独立旧 Subscribe/Snapshot 帧、旧目录观察模式及 WatchOpen/Poll/Close 订阅路径；显式文件读写与 Git 内容查询仍是不同的业务操作。
