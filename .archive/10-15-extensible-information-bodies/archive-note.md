# 10-15 归档说明

用户在 Thinking 标题去重复与独立 compact Stream item 交付后要求“将相关任务进行归档”。据此将 `docs/plans/10-15-extensible-information-bodies/` 整目录移入本目录，并从活动实施队列移除。

**归档性质：按用户要求归档，不是整项验收通过。** `acceptance_complete=false`。
原 [PRD](prd.md) 的 **AC1–AC9 全部保持未勾选**，[实施计划](implement.md) 的原始已完成项及 S0–S5 未完成项不补勾。主文档开头增加当前归档状态，原始需求、阶段状态、研究、历史失败与证据限制保留。

## 已交付切片及记录

| 范围 | 交付事实与证据 |
| --- | --- |
| 设计与 Quiet preview | [确认决策](research/2026-10-26-decisions.md)、[Quiet 验证](research/quiet-preview-validation.md)。预览仍在 [docs/previews](../../docs/previews/README.md) 作为设计参考；旧 M3／对比预览不恢复，不将浏览器检查等同原生验收。 |
| 首批原生阅读与 coverage | [原生实施记录](native-implementation.md)：Pi-owned source correspondence、中立 coverage、结果优先、Original／Formatted／Wrap／精确 Copy、共享语法资源和更大的有界阅读区。 |
| 原生样式修整 | [样式与交互记录](research/native-style-refinement.md)：小号 Input／Source 入口、共享阅读工具栏、独立 Copy、原生焦点和 Wrap pressed 语义。 |
| committed entry 适配 | [统计](research/entry-appended-statistics.md)、[适配记录](research/entry-appended-adaptation.md)：复用 history decoder、保留新通知完整内容、explicit-null context metadata、source identity、游标安全归并与原生 Copy。 |
| Thinking 与 compact | [后续交付与验证](research/compaction-visual-design.md)：Thinking 不继承 group 聚合失败、不重复 action 标签；compact 使用 typed RPC，运行／真实结束在同一独立普通信息行更新，不再显示临时运行通知，保留摘要原文和 disclosure。 |
| 有限 compact 等待 | 同一交付记录保留 panel-local pending intent：忙时等待、安全空闲边界发 typed compact，可移除，不持久化；它不是 Backend 通用 command/skill queue，也不是 Pi 已接纳队列事实。 |

最新 compact 独立项要求明确替代早期“compact 仍属于 action-chain”的设计；其他组的摘要、统计、默认收起和无聚合 outcome 策略不因此改变。原文中的 Q8 不变是原阶段约束，不应据它撤销后续用户明确要求。

## 保留开放，不因归档关闭

1. **完整 source-owned 迁移和扩展契约**：其余 outcome／usage／title／echo、tool purpose／target／terminal／partial-output 等协议解释，完整矩阵与架构负控；不宣称已有额外 Agent driver。
2. **结构化语义适配**：validated diff／patch、diagnostics／locations、references／artifacts、完整资源打开路径与可靠 task/receipt identity；opaque Source inspection 不代表这些已实现。
3. **性能与完整原生验收**：大文档异步预算、stale enhancement、memory/performance、原生 OS clipboard／accessibility／IME／compositor／zoom、实际 app-selected producer 兼容和完整计划独立验收。
4. **通用 command/skill 排队**：[保留设计](research/queued-command-skill-design.md)。原始调用与 Pi 展开后的对应、库存／编辑／clear／replay／恢复、扩展副作用能力，以及手动压缩期间的 Backend 调度不因局部 pending compact 交付变成完成。
5. **source `durationMs` 专项收尾**：此前仅授权 source duration 适配，已有局部实现与定向证据，但没有完整专项交付结论。缺 `toolName` 的已配对结果、身份／cache 与错误字段等边界需继续核对；本轮不核实或关闭它们。不授权 timing 持久化、短时长格式化或 timestamp 推算。
6. **关联限制**：Pi start/end 没有 operation ID；缺少 source identity 或经过验证的 boundary 时，任意迟到事件不能保证唯一关联。不按相似摘要去重，不把运行项显示当作整轮结算或命令成功。

这些是已归档范围的遗留项，不另建一套重复活动计划。再次启动实施前应重新明确范围、检查当前源码／owner／producer，并从现有原始验收项恢复。

## 验证回执的边界

前一实施轮 [compact / Thinking 记录](research/compaction-visual-design.md) 保存：Backend **862 passed**；Sessions **551 passed / 28 ignored**；子会话 **90＋1＋4 passed**；domain **43**；i18n **21**；Pi **162 passed / 3 ignored＋53 integration**；共享消息 **60**。Workspace all-target check、全目标／全特性 Clippy `-D warnings` 与 fmt 当时通过。这些不是本次归档重新执行的结果，也不认证之后并行变化的工作树。

早期各切片的 PASS、失败和 blocked 状态保留各自范围，不以最后一次编译通过覆盖先前未执行的完整验收。构造 fixture／GPUI TestPlatform 不是实际 producer、系统剪贴板或 compositor 证据。

原始日志位于各记录注明的仓库外 `/tmp/octarium-*`，未搬入归档；不能保证临时文件长期可用。统计归档只含原有聚合 JSON、manifest 与脚本，不含新增原始 session 正文。原私有输入缺失时不得伪造重算 PASS；本轮不读取这些输入或重跑分析器。

## 归档操作与核查

- 归档时 HEAD：`24e42d5`；工作区已有 **238 个 tracked dirty paths**，尚有未跟踪内容。归档前不假设工作树干净，不把并行改动计入本轮交付。
- 原目录 **24 个文件完整保留**，另增本说明；Python 脚本和聚合 JSON／manifest 字节不变。没有恢复已删除的旧 preview 或缺失的历史附件。
- 更新 `.archive/README.md`、活动计划索引／current status、Pi／ui-message README 及 preview 的入站引用；修正归档内部因层级变化受影响的文档链接和可重跑统计命令路径。历史命令回执仍保留当时路径。
- 本轮只做文档／文件归档核查，不修改业务代码，不重跑 Cargo／Node／GUI／provider，不写 session 文件。
- 核查入口：`/tmp/octarium-information-archive/verify-archive.py` 与同目录临时 baseline；验证原文件保留、非 Markdown 内容不变、相关 Markdown 链接无新增失效，以及 scoped `git diff --check`。既有缺失的 Backend research 和 requirements 总览不恢复、不计为本轮新增失效。
- 归档核查通过：24 个原文件无缺失，新增文件仅 `archive-note.md`；脚本和 JSON／manifest 哈希不变，相关 Markdown 链接无新增失效，旧活动入口已移除，AC1–AC9 仍为 `[ ]`；scoped `git diff --check` 通过。只读复核确认索引与归档状态一致。
- 不 stage、不 commit、不 reset／stash／revert 并行工作。
