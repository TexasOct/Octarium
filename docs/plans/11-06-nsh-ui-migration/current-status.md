# NSH 当前状态与下一步

状态：**当前**。更新：2026-11-13。
[总入口](README.md) · [开发清单](ui-development-backlog.md) · [阶段门禁](implement.md) · [集成记录](dispatch/reports/r-integration.md)

本页是进展导航，不是完整功能签收。2026-11-13 本次只整理文档，没有重跑构建、浏览器或原生验收。
下面区分已进入工作树的范围与各次实际验证；后续继续开发仍须对当前源码复核。

## 总体结论

NSH 已接管默认入口，Modern 迁移已进入 Wave 5 集成和验证阶段；**Wave 5 尚未完成，也未通过发布门禁**。
当前 framework API 按 lockfile 的 NSH `0.5.0` 和 [NSH README](../../../apps/octarium-client/src/nsh/README.md) 核对。
较早的 `0.4.0` 调查、固定双窗格和旧 host 接口保留在历史材料中，不作当前 API 依据。

## 已进入实现的范围

| 范围 | 当前工作范围 | 仍需核对的边界 |
| --- | --- | --- |
| 外壳与共享控件 | Modern tokens、主题、响应式投影、全局 Dialog／Toast、选择菜单和字体选择入口 | 当前五宽度原生对照、无障碍与完整设置页任务闭环 |
| 会话与 Composer | 广告驱动的 Agent／Model／Thinking、搜索、保留输入宿主、气泡／Copy／时间呈现 | 真实 OS IME、焦点／选择／撤销、readback 与跨窗格连续性 |
| Dock 与资源放置 | BSP、tab 拖拽分屏、窗格移动、按身份保留的会话／文件宿主 | 全方向、全部资源类型、窄窗和失败路径的同一候选原生证据 |
| 文件与终端 | Inspector 文件树、Markdown 专属预览、文件编辑与宿主保留、终端接线 | 普通源码高亮、实际 PTY、文件／终端独立显示和原生输入验收 |
| 关闭与恢复 | 默认二次确认、精确资源身份、原请求 Pending／Unknown、布局持久化路径 | 真实 session／PTY 关闭及控制资源继续可用；持久化失败恢复与窗口退出屏障 |

这是实现范围索引，不逐项宣布完成。细项保留在 [UI 开发清单](ui-development-backlog.md)，
行为权威仍是对应契约、owner README 和当前源码。

## 最近已确认的验证范围

| 证据 | 能说明什么 | 不能说明什么 |
| --- | --- | --- |
| 三类回归迁移：11 项新增回归，两个受影响 package 共 101 项测试通过；8 个回归文件在验证期间无漂移 | 当前接口上的 Composer 原生协议／binding／completion、stale mailbox、Subagents scope callback 回归已接入；定向格式、LSP 和 affected `--no-deps` 严格 lint 通过 | 不是所有依赖或整个 workspace 的严格 lint 通过，也不是 OS 原生验收 |
| 整个 workspace 的 fmt／check／clippy／真实 daemon wrapper 测试已尝试，但未全部通过 | 最近记录有模块迁移期间的缺失测试模块、旧 import 路径及依赖 lint 阻塞；检查期间存在范围外源码变化 | 不能宣布当前 main 整体验证通过；修复后须在稳定基线上重新执行根 README 命令 |
| 浏览器五宽度／双主题参考已采集；较早原生候选有 16 对绑定窗口的截图和一次实际 tab 向右分屏 | 有浏览器参考，以及特定候选、特定场景的原生交互证据 | 不是最新 main 的完整五宽度对照；较新的采集出现精确 PID 窗口不可用等失败，失败不改写成通过 |

最近的回归细节与限制见 [回归迁移记录](history/regression-ports-2026-11-13.md)。
历史测试数量不能相加成覆盖率；旧日志、临时构建和候选也不保证仍在本机存在。

## 下一步顺序

1. **稳定当前模块和验证基线**：按 [NSH README](../../../apps/octarium-client/src/nsh/README.md) 与 owner README
   核对实际路径，排除旧 import／缺失测试模块；执行根 [README](../../../README.md) 的完整验证并保留失败。
2. **完成资源任务闭环**：实际 session 关闭、PTY 退出与控制资源继续工作；Save／Discard／Keep Open、
   Pending／Unknown 不重放和关闭失败可恢复分别验证。
3. **完成最新候选的 Modern 原生对照**：1600／1200／1000／700／500、浅深主题，覆盖工作区、选择菜单、
   文件／终端、字体和外观。浏览器、应用渲染截图和真实窗口截图分别标明来源；不使用其他进程窗口兜底。
4. **补原生与持久化门禁**：IME／焦点／撤销／辅助技术、保留宿主、布局落盘回执、退出屏障和失败恢复；
   再按 [implement.md](implement.md) 分平台签收。

## 本轮范围决定

- Terminal A 的独立增量按用户要求暂缓，不在本轮继续合入。
- 审计后选择的三类回归已迁移到当前 owner；18 个临时 Git worktree 已按用户要求删除，未另建源码备份。
  旧报告中的 worktree 路径仅作历史定位，不再表示候选仍可直接使用。
- 当前目录整理不增加功能、不重启代理派发，不把旧报告中的暂停测试或批次授权当作当前指令。
