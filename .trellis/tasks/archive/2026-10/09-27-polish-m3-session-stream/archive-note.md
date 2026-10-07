# Session Stream 验收归档说明

2026-10-06，用户要求“针对当前任务进行验收归档”。归档对象仅为 `polish-m3-session-stream`。验收结论为已交付范围通过、整体验收未完成；`meta.closure.acceptance_complete=false` 保留这一边界。Trellis 的 `completed` 状态表示本次任务归档，不表示所有原始验收条件通过。原始 PRD、设计、未完成清单和历史证据保留。

## 已交付及验证范围

当前交付包含 M3 信息体与单层 composer、工具 Input/Output 配对、Thinking 折叠与空内容适配、浮动 Jump latest、Pi 首条已接受用户文本标题、各类 dock 标签关闭、滚动工作减少、完整源文本保留与 Copy、即时语言切换及 Structured details 的展示省略。保留原始消息、资源生命周期与持久化边界。

| 证据 | 实际结果 | 结论范围 |
| --- | --- | --- |
| 普通构建与 17 项串行检查 | 224 个输入稳定；库测试 706 通过、3 失败、0 忽略；格式、check、严格 Clippy、架构及普通构建成功 | 保留原始 `passed:false`；`accepted:true` 仅适用于明确记录的依赖例外 |
| 直接 Cargo / GPUI 虚拟窗口复核 | 5 项生产 Copy 测试与 7 项语言测试通过；两个 Cargo exit0；完整选中和 Copy 均为 28,777 字节 | 无 Python 驱动、实际桌面窗口或系统剪贴板；覆盖生产组件与正常输入/action 路由 |
| 交付重建 | 73 个路径、72 个产品路径；基线归档和补丁重建全部 after hash，零遗漏 | 保留可审查交付；未创建产品源码提交 |
| 归档前保留检查 | 224 个产品输入、Cargo、受保护 Markdown 测试、HEAD、暂存内容及冻结二进制未变 | 本次不重复已完成的产品测试或构建 |

普通检查记录见 [交付说明](research/additional-delivery/post-command/README.md)及 [原始检查报告](research/additional-delivery/post-command/verification/report.json)。Rust 复核见 [报告](research/additional-delivery/post-command/verification/rust-virtual-acceptance/REPORT.md)与 [结果](research/additional-delivery/post-command/verification/rust-virtual-acceptance/results.json)。[覆盖表](research/rust-native-acceptance-map.md)属于有明确范围的源码检查，不是完整验收审计。

只读 reviewer `5d946345-0bb0-4b8` 完成 [独立复核](research/acceptance-archive/independent-review.md)：支持 `acceptance_complete=false` 的行政归档，完整产品验收为 REWORK，富 Markdown 保留 REWORK/BLOCKED_DECISION。复核未新增任何测试或 Git 操作。

## 保留的未完成验收

| 要求 | 当前证据与未完成部分 |
| --- | --- |
| R34 / AC30，完整富 Markdown 重复工作 | 完整 Skill 的 Base 回调仍为 1,640/5,000；已安装公开 API 未暴露通用 prepared-block seam。保持 REWORK/BLOCKED_DECISION，保留 registry Base 0.7.0；未授权升级、恢复 fork 或替换 renderer。 |
| R34 / AC30，长文本尾部范围选择 | 2,000 行、318,403 字节的 immediate/staged 两个影子用例均完成 0 项。绘制时范围投影在诊断界限内未返回，尚未执行到选区/Copy 断言。保持 INCOMPLETE，不记为通过或选区/Copy 错误。 |
| 原有 Markdown 行为 / R2 | 三项受保护测试仍失败：`append_retains_previously_committed_reference_targets`、`production_references_resolve_in_heading_list_and_incremental_updates`、`unsupported_html_images_and_math_remain_literal_and_copy_exactly`。原测试及 Cargo 字节保持不变。 |
| R33 / AC29 与 R35 / AC31 的锚点覆盖 | 已有真实输入后的竞态断言；部分初始非零位置由直接 offset 设置，尚未证明完全由手势建立的锚点竞态路径。 |
| R31 / AC27，完整 shell 标题链路 | 控制器事件、历史重开、SDK 语料及 panel 消费者已有证据；覆盖表未完成首条 prompt 接受、名称事件、显式改名/清空与已挂载 shell 消费者的整条链路验证。 |
| R32 / AC28 与 R36 / AC32 的覆盖边界 | 生命周期 owner、已挂载正常关闭和投影省略已有证据；已挂载失败控制以及 metadata 省略后的元素/Copy 路径仍有覆盖缺口。 |
| 较早 R1/R2 / AC1 范围 | 完整 assistant-turn grouping 与完整 Markdown 层级仍属原先记录的较广交付缺口。没有真实 duration 值时按 R3 省略，未编造数值。 |

这些条目保留在本归档及原始清单中。本次未创建新任务，也未将它们暗记为其他活动任务已完成。后续处理需读取本表及原始 PRD，并保留其行为和测试约束。

长尾报告、原始运行记录、Cargo 日志、命令和采样已复制到 [诊断归档](research/acceptance-archive/long-tail/REPORT.md)。这些历史 Rust TestPlatform 实验在最新测试方向之前使用了 Python supervisor，原始来源不变；新 Cargo 复核单独记录。原生桌面截图、AX/Quartz 与剪贴板记录保留历史范围，不改写为 Rust 验收。计算次数不证明实际帧率。

## 归档操作边界

使用 `task.py archive ... --no-commit --skip-branch-validation`。本任务在共享 `main` 上开发，没有独立 PR 分支；`branch=base_branch=main`、`pr_url=null`、`commit=null`，因此使用非 PR 归档标志。HEAD 缺少 Cargo/application foundation，本次保留工作区、暂存内容与可重建交付，不提交其他任务的基础代码。

归档前外部快照为 `/tmp/minipi-stream-archive-zpFm3oNT`，包含 968 个原任务文件、22 个 session-state 文件、workspace journal、其他活动任务元数据、路径修复基线、HEAD 与原始 index。三个指向该任务的会话记录均 `current_run=null`；归档 CLI 仅清除匹配任务指针，不停止会话进程。其他活动任务与父子关系保留。

当前 JSONL 保留原始自引用，由已安装的归档解析器 `_resolve_context_entry_path` 映射到归档副本；移动后通过 `task.py validate <archived-task-path>` 验证。两个说明中的证据路径和一个历史研究脚本的 helper 路径需修复。58 份 Markdown 的现有本地链接检查没有发现随目录移动新增的失效链接。保留历史命令、源码哈希和原始收据。Goal 模式保持关闭。

归档已完成，目录为 `.trellis/tasks/archive/2026-10/09-27-polish-m3-session-stream`。三个外部引用已按路径修复；上下文 27/29 条验证通过，现有超大文档警告保留。原 968 个文件除任务 closure/status/date 元数据外相同，224 个产品输入及 48 个打包 artifact 相同；其余 9 个活动任务和 19 个原会话记录未变。匹配的三个任务指针已清除，当前任务为空。journal session3 已记录。HEAD、原始 index 字节与暂存条目均未变，无代码或自动提交。详见 [归档保留检查](archive-verification.json)。
