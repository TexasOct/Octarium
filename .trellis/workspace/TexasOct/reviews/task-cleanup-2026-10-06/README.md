# 任务维护与验收记录

本轮继续维护现有九个任务，没有创建、启动或归档新任务，没有修改产品源码或执行新产品测试。Goal 模式保持关闭。源文件、任务和 runtime 记录的安全副本位于 `/tmp/minipi-task-cleanup-iYIHUC`。

## 任务验收

| 任务 | 结论 | 处理 |
| --- | --- | --- |
| [session-open-behavior](../../../../tasks/archive/2026-10/10-04-session-open-behavior/research/acceptance-review-2026-10-06.md) | REWORK | 复用当前具名分层回归；保留完整生产 shell/worker/滚轮路径及实装 SDK1.0.4 合同补证。纠正 master 分支和旧原生待办，重新标记完整验收条件。 |
| [markdown-rendering-goal](../../../../tasks/10-04-markdown-rendering-goal/research/acceptance-review-2026-10-06.md) | REWORK | 保留三个原始失败、缺失 brief/导出/baseline 的来源，以及跨任务债务。修复两个失效 context 条目，标注旧 Goal/0.6.4/local-port/native 指令为历史。 |
| [workspace-remote-refactor](../../../../tasks/10-04-workspace-remote-refactor/prd.md) 与六个子任务 | 保留 planning | 属于未实施的未来计划；上下游门槛和六个交付边界保留。F0-G 由父任务拥有，没有缺失的第七个子任务。补充 registry Base0.7.0 基线，禁止从旧示例恢复 vendor override。 |

两位独立 reviewer 分别为 `d5cda4f7-4f60-4cc` 和 `03512c16-9907-4b8`。他们只检查材料与代码，没有执行测试。当前检查点的 library706/3/0、all-target exit101、raw `passed:false` 原样保留；12 个 command/locale 通过记录不补足 opening 或 Markdown 的未验收要求。

实装 SDK 的版本是本轮本地文件检查结果。主会话 `command -v pi` 返回 `/Users/texas/.pi/agent/bin/pi`；该 wrapper 读取 `install/current-version` 的1.0.4，实际 SDK package.json 也为1.0.4。没有启动 Pi/helper 或发出 provider 请求；历史 SDK1.0.1 验收不是1.0.4合同通过的证据。

## 孤立指针清理

清理前19份 runtime session 记录中，16份指向缺失任务目录且 `current_run=null`。按任务 id/name 搜索 active/archive metadata，没有可恢复的匹配归档；附近同类规划不能替代原任务身份。原始 JSON 已逐字节保存到 `orphan-pointers/`，然后移除失效 runtime 指针。该操作不推断缺失任务已完成或已归档，不恢复旧任务，也不终止任何进程。

三条有效指针保留，分别指向 Markdown、session opening 和远程重构父任务。原九个任务身份、状态和父子关系保留；当前主会话任务仍为空。

## 文档与验证边界

当前 UI 方法为 Rust TestAppContext/VisualTestContext 所提供的 TestPlatform 窗口与内存剪贴板，使用普通初始化、stock Root、实际生产控件与模拟输入。历史 native/Python 收据保留。新版 Root 的插件托管合同已按已安装0.7源码修正；原手工 dialog-layer 指令失效。

上下文验证与产品验收分开记录。维护前 Markdown 两份 manifest 因缺失根 brief 各失败一处；替换为现存 PRD与验收记录，不宣称恢复了缺失 brief 的全文。远程计划中的命令仍是将来执行门槛，本轮没有运行它们。

最终保留检查见 [verification.json](verification.json)：原356个任务文件保留，17处批准的文档/metadata修改和两份新验收报告；16份孤立指针副本与三份有效状态按字节核对，224产品输入及48交付 artifact未变，HEAD/index/暂存条目未变。全部九项 context 验证通过，74条 implementation和75条 check记录可读取。没有代码提交或暂存操作。
