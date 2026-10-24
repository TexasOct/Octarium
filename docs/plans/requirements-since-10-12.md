# 10-12 起的需求整理

整理基准：2026-10-23 工作区内的需求与实施文档。本文只汇总**文档记录**，未审计源码完成度，未复跑原文测试，未执行原生交互或运行时复现。“已实现”“通过”均指原文声明及其证据边界，不是本次实测结论。

## 范围与阅读方式

- 按目录日期前缀 **>= 10-12，包含当日** 整理，不核验真实 Git 创建日期；原六项现为五项活动需求（一个父需求、一个 Git 子需求、三个独立需求）及一项按用户要求归档的预览子需求。不能合计为六个独立功能包。
- 动态语言资源是父需求引用的历史子交付，不计入上述六项记录；其归档正文缺失，不能仅凭引用补判验收。
- 无日期的桌面发行和已归档 Session UI 拆分只作相关补充，不能推定创建日期属于范围。
- [规划索引](README.md) 表格是迁移时状态，不作为当前事实；优先采用各项 PRD 较新的进度与实施/验证记录，冲突另列待确认。
- [文档入口](../README.md) 说明历史验收只覆盖原始版本。后续实施应按现行契约及源码另行核实；本页不替代该工作或授权执行需求。

## 五项活动需求与一项归档预览记录

| 需求与关系 | 目标 | 文档记录的状态与证据 | 未完成 / 待验收 |
| --- | --- | --- | --- |
| **10-12 文件语言高亮、效果预览与 Git 追踪（父需求）** | R1 语言/主题资源、R2 共享草稿预览、R3 Git 观察；跨交付整合 | [PRD](10-12-file-preview-git/prd.md) 与[实施计划](10-12-file-preview-git/implement.md) 已同步预览按用户要求归档及剩余验收；父任务保持活动、Git 仍为活动规划。语言资源已实现归档是历史声明，正文缺失 | AC1–AC17 全未勾选；语言归档不自动关闭父 AC1/2/7/12。最终 AC17 验证语言/主题更新、预览及 Git 刷新并用时内容、撤销、选择、工作区归属与过期任务拒绝 |
| **10-12 共享草稿的 Markdown 与 Mermaid 文件预览（R2 子需求，用户要求归档）** | 同页源码/预览，共用未保存草稿；离线表格、图片、相对链接、五类 Mermaid；模式恢复 | [归档 PRD](../../.archive/10-12-file-preview-rendering/prd.md)、[设计](../../.archive/10-12-file-preview-rendering/design.md) 与[交付记录](../../.archive/10-12-file-preview-rendering/implementation.md)：Markdown 基础切换、原生 Mermaid、Material 样式及 sans 字体修复已有交付；用户完成本轮渲染/样式测试后要求归档。前轮报告记录三包 203 项通过，字体轮 Files 48 项通过及实际 PNG 检查；本次仅持久化记录，未复跑产品测试 | P1–P5 均未勾选；本地图片、相对链接 host、逐文件模式持久化及 native 桌面验收仍开放。已有 current-error/过期结果拒绝和 PNG 测试不等于完整 P1–P5 或父 AC17 验收 |
| **10-12 Git 只读追踪与修改范围（R3 子需求）** | 分支/上游/提交图/worktree、修改清单与文件树、暂存/未暂存 diff、独立草稿标记；只读、不自动 fetch | [PRD](10-12-git-readonly-tracking/prd.md)、[设计](10-12-git-readonly-tracking/design.md)、[实施计划](10-12-git-readonly-tracking/implement.md) 给出待评审方案与步骤，无实现验收记录；不能据此断言当前源码完全未实现 | G1–G7 全未勾选；待真实仓库状态/基线/子目录范围、多 worktree、刷新及无写入证明、真实 UI、过期结果拒绝和父 AC17 贡献证据 |
| **10-15 可扩展信息正文与 Pi 协议适配（独立需求）** | Pi 独占具体协议解析；中立事实与展示分离；已有语义族新增类型无需改公共 renderer/reducer，保留行为 | [PRD](10-15-extensible-information-bodies/prd.md)、[实施计划](10-15-extensible-information-bodies/implement.md) 明确 planning；[规划验证](10-15-extensible-information-bodies/research/planning-validation.md) 仅证明规划文档检查，无产品实现或 Cargo/GPUI 验收 | AC1–AC8 全未勾选；先刷新实际 Pi 版本/producer fixtures、基线失败和共享文件归属，再做协议外泄迁移、11 entry / 11 custom 覆盖、live/history 一致性、真实生命周期动作、保留/性能/可访问性、架构反例及扩展说明 |
| **10-16 简化子代理详情并打开子 Stream（独立需求）** | inspector 仅留任务；“打开对话”、精确 child Dock 身份、直接消息流、独立 steer；关闭视图不停止 child | [PRD](10-16-subagent-stream-window/prd.md) 记录已授权实施；[验证记录](10-16-subagent-stream-window/research/verification.md) 声明已实现，check/限定 Clippy、3 项公开 Stream/保留测试、17 项 i18n 通过，但验收仍开放 | 原 workspace 单测目标有 397 个编译错误，实际 Open conversation 按钮测试未报告通过，close/steer 回归执行也被阻塞。待可执行验证基线、按钮/同名 child/关闭重开及命令隔离证明、原生桌面及真实 producer 集成；历史阻塞不能断言仍存在 |
| **10-17 主会话停滞、连续 aborted 与运行中消息可见性（独立缺陷）** | 失败可见；真实 settlement 后可重试；运行中发送准确反馈；精确一次投递及父/子/队列/supervisor 隔离 | [PRD](10-17-session-abort-message-visibility/prd.md) 标记 **P1 / open，根因未确认，修复未启动**；登记/证据/诊断四项勾选。[诊断](10-17-session-abort-message-visibility/research/diagnosis.md) 记录已返回工具批次、四个空 error、三对后续用户/error，区分保存痕迹与用户报告 | 剩余五项未勾选：完整症状含 Cancel 的复现、健康重试、Cancel 前队列可见且仅一次消费/恢复、空失败 live/重开可见、父恢复不影响 child 或混入外代事件。需补附件及请求/队列/runtime/UI 观测；错误文本不证明 AbortSignal 复用或用户取消 |

## 关系与既定依赖

[父 PRD](10-12-file-preview-git/prd.md) 的 Deliverable Map 明示以下映射与顺序；父子链接本身不产生调度依赖。

| 交付 | 父需求映射 | 原文明示的次序或边界 |
| --- | --- | --- |
| 动态语言/高亮主题（历史子任务，正文缺失） | R1 → AC1、AC2、AC7、AC12 | 第一项交付，父文档称已实现归档；需恢复证据核实范围 |
| 文件效果预览（按用户要求归档） | R2 → AC3、AC4、AC8、AC13、AC14 | 使用语言/主题边界（历史验收证据缺失）；归档不关闭剩余验收，共享 Markdown、侧栏及持久化集成仍需协调 |
| Git 只读追踪 | R3 → AC5、AC6、AC9、AC10、AC11、AC15、AC16 | Backend 查询/解析可独立推进；共享侧栏/Dock/偏好 UI 集成在语言与预览之后 |
| 父级整合 | R1–R3 → AC17 | 子项提供贡献证据，父项承担最终组合审查，单项通过不能替代 |

10-15、10-16、10-17 未被定义为该父项子需求，也没有三者之间的强制先后依赖。它们涉及会话展示、消息归属及运行时契约的相邻区域，执行时需协调共享文件和验证基线，不能凭日期或主题推断依赖。10-15 旧 Stream 所属路径需结合拆分记录刷新。

## 建议推进次序（整理建议，不是既定依赖或实施授权）

1. **先恢复证据与刷新状态**：定位语言资源归档、10-17 trace/verifier、10-16 原始日志，读取已持久化的预览交付记录，避免重复实现或误判验收。
2. **优先安排 10-17 隔离复现与修复评审**：文档列为 P1，影响主会话可用性和输入保留。先明确 Cancel 前后队列、正文、草稿状态；不把候选原因当结论，不自动重放已接受消息。
3. **收口 10-16 验收缺口**：核实历史测试目标阻塞是否仍适用，补按钮、close/steer、producer/native 证据，减少部分实现积压。无需推定依赖 10-17 修复。
4. **推进活动 Git 规划，保留预览剩余项与父 AC17**：预览已按用户要求归档，不再作为当前活动实施队列；本地图片/相对链接、模式持久化及 native 验收仍需后续安排。Git 查询/解析可独立准备，共享 UI 集成仍应核对已有预览边界与缺失证据，不能以归档替代验收。
5. **在会话展示/协议边界可协调时推进 10-15**：先做 S0 版本、fixtures、归属刷新，再分阶段迁移；跨层范围大且路径已有迁移风险，不宜与同文件的缺陷修复并发写入。它不是预览/Git 前置，可按人员与所有权独立排期。

## 缺失链接、记录冲突与状态待确认

- **语言归档缺失**：历史字面引用 `../archive/2026-10/10-12-file-language-resources/prd.md` 的正文未找到，项目 `.archive/` 也未找到同名文档。[归档索引](../../.archive/README.md) 未列该项。本次将父 PRD、父实施计划和归档预览 PRD 的失效链接改为历史缺证说明，不猜造新位置；“已实现并归档”仍仅为历史声明，实际位置、版本、验收范围待确认。
- **10-17 附件缺失**：PRD 的 `research/trace-evidence.json`，诊断中的 `cross-session-notice.json`、`verify-captured-trace.py` 均未在该目录找到；验证命令仍用 `.trellis/tasks/...` 旧路径。诊断叙述不足以复核原始收据，不能当作本次已运行或可立即执行的验证。
- **10-16 日志未随文档提供**：验证记录中的 `validation/*.log` 未见于现存需求目录，应索取位置及源码版本。397 编译错误只是那次验证的阻塞，不能算通过或替代当前复查。
- **父计划状态已同步**：本次将父计划过时的 preview planning 描述同步为部分实现后按用户要求归档；用户反馈、前轮测试收据与剩余项见归档交付记录。没有回填验收复选框；父 AC 仍全开放。
- **10-15 旧上下文**：规划含 Pi 1.1.0 调研、旧 workspace/Stream 归属、`.trellis` 路径及 `implement.jsonl` / `check.jsonl` 引用；后两文件未见于现存目录。规划验证已要求实施前刷新，历史文档检查不能证明当前协议兼容。
- **发行索引描述落后**：[规划索引](README.md) 仍称发行方案“提案，尚未实施”，下述设计顶部及实施记录已有 macOS/Linux 进展。本次仅加入口，保留其他索引文字，待对应所有者校准。

## 相关补充（不计入日期范围）

| 补充 | 文档记录与仍存边界 | 关系 |
| --- | --- | --- |
| 无日期 `desktop-distribution` | [设计顶部](desktop-distribution/design.md) 与[实施记录](desktop-distribution/implementation.md) 记载 macOS/Linux MiniPi-only 打包/runtime 集成、限定回归及 macOS app/DMG 通过；原生 GUI/provider、Linux 安装/GUI、凭据签名/公证等仍待验收。Windows 不属这轮实现，未公开发布 | 发行验收背景；不能凭历史“三平台”提案或无日期目录推定创建时间 |
| 已归档 `session-ui-split` | [归档实施记录](../../.archive/session-ui-split/implementation.md) 声明 stream crate 提取完成、按用户要求归档；保留三个既有测试失败及原生 IME/系统剪贴板限制，client/composer 独立 crate 待实际复用 | 提醒后续刷新 Stream 归属与测试路径；归档不是完整回归通过，也不建立新依赖 |

本次只检查新增链接可定位及补丁空白格式；历史实现、测试数字、缺陷复现与平台能力均未重新实测。
