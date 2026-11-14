# Workspace、Session Tab 与 Files 改造

[活动计划](../README.md) · [设计](design.md) · [实施与门禁](implement.md) · [记录](records.md)

**状态：提案；产品规则已由用户确认，实施计划待评审，业务代码未实施。**

2026-11-15 的两轮设计确认覆盖 Q1–Q19；Q1 的初始推荐已被用户明确替换：
添加 project 只登记项目，新建 workspace 页面先保留客户端草稿，首次显式发送时
才创建 workspace 和首个 session。其余推荐均获确认。

## 核心结果

- **新建工作区**：项目下及全局的新建入口打开草稿 composer，可选择已有／新增项目、
  Session agent 或 Terminal agent；不提前创建 session 或启动进程。
- **首次发送**：校验后协调创建、启动与投递，保留原消息和操作身份；部分成功保留资源，
  结果不明先核对，不重复创建或重发。
- **名称**：project 重命名仅改变显示名。Workspace 初始使用占位名，从首条确认接收的
  合格用户文本提取一次名称；用户命名永久优先。Session／Terminal tab 支持持久名称或别名。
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
当前工作树有未提交改动，可写并发前必须先取得经授权且可复现的共同基线；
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

开始实施前重新核对工作树与以上 owner。已有大量未提交改动；本次仅新增本计划并登记索引，
不覆盖、格式化或回退其他工作。此前文档中的历史状态、版本和测试计数不作为本次证据。
