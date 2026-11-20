# Workspace、Session Tab 与 Files 改造

[活动计划](../README.md) · [设计](design.md) · [实施与门禁](implement.md) · [记录](records.md)

**状态：实施中；已落地部分 P0 命名／持久化、P4 workspace 重命名／tab 关闭与移动菜单、P5 Files 展示切片，G0–G6 均未关闭。**

当前落地后端命名元数据、严格旧版读取、name-only CAS 及 API／wire／daemon 命名链路，
以及本地 pre-workspace 草稿和冻结首次 Send 原件的存储端口。逻辑窗口 catalog／排他 lease 已接入真实启动路径：恢复首个已登记窗口，Busy 不跳过、不另建；本地后台 owner 持有 lease 至草稿 I/O 排空。锁 namespace 及其祖先保持稳定仍是明确的外部 owner 前提。
store 已具备原子 Placeholder 分配和受信文本的一次性命名 reducer；普通 Pi／Codex prompt 已接入精确原生接受 ACK 的进程内 producer，
不是 transport Delivered，也不接受 ACP 合成 ACK。ACK 到持久命名提交间的崩溃缺口尚未关闭，不能声称重启 exactly-once。
后端 provisioning 在同一持久事务中保留原意图、workspace、session 及命名／成员数据。
独立 daemon Execute 已接通 Pi 纯文本的新建启动链。精确原生 ACK 落盘后，Execute 和 Inspect
优先返回 v5 历史回执。遇到未确认的投递，查询保留原件并继续返回未知结果。

旧版独立草稿页曾提供原生编辑入口、保序附件与项目／代理／模型／思考级别选择。离线恢复和
发现失败仍保留项目选择。已确认设置的 Pi 纯文本草稿可发送首条消息，结果不明时可检查原发送。
原逻辑窗口 worker 按序保存草稿、冻结原件、预留资源、记录请求身份，再消费同一活请求。
客户端草稿 v6 在确认原生回执并持久写入目标会话凭据后归档原件，只清除未被后续编辑的正文。
收到结算结果后，原前台意图、目标工作区、原生会话身份和已恢复的 dock 一致时才自动选择会话。
其余首发类型和全成员状态汇总仍待实现。

Files 已接入排序、隐藏文件、
偏好恢复和单行横向滚动工具栏；另已落地独占新建普通文件的 store journal／活目录授权、
daemon typed route 和客户端一次性 Execute／只查询原件的 adapter。客户端
原件持久托管 store、后台 adapter coordinator 和运行时撤回边界已接通；
显式异步恢复已提供离线按 backend 发现和同 backend（允许新 epoch）查询原件，
不提供 Execute。公开 New file 已接通：先冻结被点击目录／文件的词法父目录，无选中项才用 root；陈旧选中项拒绝而不退回 root。
命名前捕获实际目录，Busy 保留原授权和原期限，确认不会重新选目录。窗口命名表单
与 Workspace Rename 共用 Modern 展示配方，保留 IME、撤回和跨导航原回执展示；
显式、单飞的原回执查询在隐藏时仍接收结果，持久回执、未落盘证据和查询错误分开保留。
匹配 Completed 后只对仍为当前 scope 的原父目录安排一次尽力只读刷新，不跟随后续选中项，也不重试。
titlebar 已挂载原始文件操作记录面板：显式本地 Refresh、同 backend 原件 Inspect，
已保留 backend 可在另一个 backend 在线或完全离线时切换，切换／重开不查询、不重放。
New file 已挂载；New folder 仍禁用并显示类型化双语原因，
Directory 目前明确返回持久 Unsupported，
Files 资源右键与 header 菜单已接通 Open 和复制词法绝对／相对路径；打开菜单不激活条目，捕获目标失效即拒绝。路径来自类型化 root，不从展示标签恢复，内存剪贴板测试不代表 OS 剪贴板验收。磁盘 Rename 和资源 Copy／Paste 仍禁用，未实现其文件系统效果。
Workspace 已接入捕获目标的侧栏重命名菜单、header 入口和共享 Modern dialog，
保留原请求及未知结果，不乐观改名。Tab 右键与 header 已共用捕获目标的关闭、
四向移动菜单；普通 Session 重命名 service 已改为匹配原生 ACK 后才成功，
但 Session 重命名界面与 Terminal 持久别名仍不可用，未声称整个 P4 完成。
侧栏独立显示 daemon 提供的可选 hostname，仅作展示，连接替换不改变原件托管身份。
实际范围与验证见 [记录](records.md)。

2026-11-15 的两轮设计确认覆盖 Q1–Q19；Q1 的初始推荐已被用户明确替换：
添加 project 只登记项目，新建 workspace 页面先保留客户端草稿，首次显式发送时
才创建 workspace 和首个 session。其余推荐均获确认。

## 核心结果

- **新建工作区**：项目下及全局的新建入口直接注册独立 workspace，并切换到该工作区。
  Dock 恢复后走普通新建会话流程，打开首个空白 Session Tab；不发送消息或提前启动 agent。
  全局入口优先使用当前工作区所属项目，没有当前项目时使用列表中的第一个项目。
- **首次发送**：在普通会话 composer 中操作；工作区与会话标签的创建不依赖首发回执。
- **名称**：project 重命名仅改变显示名。直接新建的 workspace 使用项目内未占用的初始名称，可重命名。
  后端历史 provisioning 的 Placeholder 命名规则不变。Session／Terminal tab 支持持久名称或别名。
- **状态与列表**：汇总所有关联用户 session，而不只看当前 tab；
  错误 → 待处理 → 运行中 → 未知／离线 → 已完成／空闲。主状态之外保留运行提示。
  支持按项目／按状态分组，显示项目与主机信息。
- **Files**：单行外露排序、方向、刷新、隐藏文件、新建文件、新建文件夹；增加资源右键菜单，
  支持打开、重命名、当前 workspace 内复制／粘贴、复制绝对／相对路径。
- **一致交互**：三处菜单统一图标＋文字，重命名使用 dialog；右键不是唯一入口。
  Split 保持移动现有 tab 的语义，不创建或复制 session。

## 本轮不包含

多主机连接管理、主机切换、跨 daemon 文件传输、Finder 文件剪贴板互通、剪切／删除、
额外 agent 产品、模型生成 workspace 标题、独立 worktree 创建、截图中的历史／搜索／计划／
导入会话、编辑器无缝路径与撤销历史迁移，以及普通 shell 命令驱动 workspace 自动命名。
已有附件能力按产品能力校验，不借此扩大附件导入范围。

截图参考的是新建入口、选择器与 composer 的交互结构；Octarium 的视觉仍遵循
[DESIGN](../../../DESIGN.md)、Modern 与 NSH，不整体照搬另一产品。

## 文档分工

| 文档 | 唯一职责 |
| --- | --- |
| [design.md](design.md) | 产品规则、数据归属、跨层边界、失败与兼容性设计 |
| [implement.md](implement.md) | 阶段依赖、阻断门禁、验证命令与交付验收 |
| [records.md](records.md) | 实际工作、执行证据及未验证项；不预填成功结果 |

交付按依赖图推进，允许多 subagent 时采用
[并发批次 B0–B6](implement.md#multi-subagent-batches)：先冻结契约，再将 Session 首发、
Terminal 适配器与 Files 服务分为三条写入隔离的并行线，随后并行处理各功能界面，
统一合流后进行独立评审与联合验收。默认最多三个实施 agent，主 agent 负责合流。
规划时工作树有未提交改动；本次执行已从干净、可复现的基线建立独立 worktree。
后续可写并发仍须取得经授权且可复现的共同基线；
不自动提交、暂存、回退或清理现有工作。本计划不等于启动执行授权。
各阶段不得把编译通过或静态菜单当作完整产品验收。

## 与活动工作协调

- [NSH 迁移 backlog](../11-06-nsh-ui-migration/ui-development-backlog.md)：本计划承接相关
  workspace 创建、sidebar、session tab、Files 菜单和重命名切片，不替代其余迁移任务。
- [ACP composer readiness](../11-02-acp-composer-readiness/README.md)：复用输入与能力规则，
  不为新建页面建立第二套发送协议。
- [滚动与内存](../11-14-scroll-memory/README.md)：保留 retained composer／terminal owner，
  状态与标题窄投影不得触发全量 transcript 重建。
- [TTY 输出](../11-14-tty-binary-stream/README.md)：复用 PTY 传输与生命周期，不将字节写入当作消息接收。
- [daemon 管理](../11-07-unified-daemon-management/design.md)与
  [QUIC](../11-10-quic-direct-remote/README.md)：本轮只增加展示元数据与身份扩展点，
  不实现远程管理，也不绕过既有连接权限。

每个切片开始前重新核对工作树与以上 owner。不覆盖、格式化或回退其他工作。
规划记录中的脏工作树描述是历史状态；此前文档的版本和测试计数不作为本次证据。
